use crate::{
    log::{Entry, Outcome},
    meter::MeterFeed,
};
use d8_engine::{
    Command, DeviceSnapshot, Engine, HidTransport, Incoming, OutputState, PreampState, Report,
    Result, RoutingLayout, SimulatedTransport, Transport,
};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant, SystemTime},
};

pub enum Request {
    Connect {
        preview: bool,
        device: Option<PathBuf>,
        layout: Option<Box<RoutingLayout>>,
    },
    Disconnect,
    Refresh,
    Send(Command),
}
pub enum Event {
    Connected {
        label: String,
        snapshot: Box<DeviceSnapshot>,
    },
    Refreshed(Box<DeviceSnapshot>),
    Status {
        preamps: [PreampState; 8],
        outputs: [OutputState; 4],
    },
    Disconnected,
    Sent(Command),
    Report(Box<Entry>),
    Failed(String),
}
fn log(
    events: &Sender<Event>,
    command: Command,
    report: &Report,
    result: &Result<()>,
    preview: bool,
    target: &str,
    start: Instant,
) {
    let outcome = match result {
        Err(error) => Outcome::Failed(error.to_string()),
        Ok(()) if preview => Outcome::Preview,
        Ok(()) => Outcome::Written,
    };
    let _ = events.send(Event::Report(Box::new(Entry {
        command,
        report: *report,
        time: SystemTime::now(),
        elapsed: start.elapsed(),
        target: target.into(),
        outcome,
    })));
}

/// Owns the USB handle and drains incoming reports independently of GUI rendering.
pub fn start(repaint: impl Fn() + Send + 'static) -> (Sender<Request>, Receiver<Event>, MeterFeed) {
    start_with(repaint, |preview, device, layout| {
        if preview {
            let simulated = layout.map_or_else(SimulatedTransport::default, |layout| {
                SimulatedTransport::new(*layout)
            });
            Ok((
                Box::new(simulated),
                "Preview · synthetic state · no hardware access".into(),
            ))
        } else {
            HidTransport::open(device.as_deref()).map(|transport| {
                let label = format!("USB session · {}", transport.path().display());
                (Box::new(transport) as Box<dyn Transport>, label)
            })
        }
    })
}

fn start_with(
    repaint: impl Fn() + Send + 'static,
    mut open: impl FnMut(
        bool,
        Option<PathBuf>,
        Option<Box<RoutingLayout>>,
    ) -> Result<(Box<dyn Transport>, String)>
    + Send
    + 'static,
) -> (Sender<Request>, Receiver<Event>, MeterFeed) {
    let (requests, receive_requests) = mpsc::channel();
    let (events, receive_events) = mpsc::channel();
    let meter_feed = MeterFeed::default();
    let worker_meters = meter_feed.clone();
    thread::spawn(move || {
        let mut engine: Option<Engine<Box<dyn Transport>>> = None;
        let start = Instant::now();
        let mut preview = false;
        let mut target = String::new();
        let mut last_status = None;
        let mut last_emit = Instant::now();
        let mut last_meter_repaint = Instant::now();
        loop {
            let request = match receive_requests.recv_timeout(Duration::from_millis(5)) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let event = match request {
                Some(Request::Connect {
                    preview: selected,
                    device,
                    layout,
                }) => {
                    engine = None;
                    worker_meters.clear();
                    last_status = None;
                    preview = selected;
                    let opened = open(preview, device, layout);
                    Some(
                        match opened.and_then(|(transport, label)| {
                            target = label;
                            let mut connected = Engine::new(transport);
                            let snapshot = connected.synchronize(
                                Duration::from_secs(5),
                                |command, report, result| {
                                    log(&events, command, report, result, preview, &target, start);
                                    repaint();
                                },
                            )?;
                            engine = Some(connected);
                            Ok(snapshot)
                        }) {
                            Ok(snapshot) => {
                                // A synchronization snapshot may contain an old status
                                // report. Live meters wait for the next actual USB read.
                                if preview {
                                    worker_meters.publish(snapshot.meters, Instant::now());
                                }
                                last_status = Some((snapshot.preamps, snapshot.outputs));
                                last_emit = Instant::now();
                                Event::Connected {
                                    label: target.clone(),
                                    snapshot: Box::new(snapshot),
                                }
                            }
                            Err(error) => Event::Failed(error.to_string()),
                        },
                    )
                }
                Some(Request::Refresh) => {
                    worker_meters.clear();
                    Some(
                        match engine
                            .as_mut()
                            .ok_or_else(|| {
                                d8_engine::Error::Device("Connect a session first".into())
                            })
                            .and_then(|engine| {
                                engine.synchronize(
                                    Duration::from_secs(5),
                                    |command, report, result| {
                                        log(
                                            &events, command, report, result, preview, &target,
                                            start,
                                        );
                                        repaint();
                                    },
                                )
                            }) {
                            Ok(snapshot) => {
                                // A synchronization snapshot may contain an old status
                                // report. Live meters wait for the next actual USB read.
                                if preview {
                                    worker_meters.publish(snapshot.meters, Instant::now());
                                }
                                last_status = Some((snapshot.preamps, snapshot.outputs));
                                Event::Refreshed(Box::new(snapshot))
                            }
                            Err(error) => {
                                worker_meters.clear();
                                engine = None;
                                Event::Failed(error.to_string())
                            }
                        },
                    )
                }
                Some(Request::Disconnect) => {
                    engine = None;
                    worker_meters.clear();
                    last_status = None;
                    Some(Event::Disconnected)
                }
                Some(Request::Send(command)) => Some(
                    match engine
                        .as_mut()
                        .ok_or_else(|| d8_engine::Error::Device("Connect a session first".into()))
                        .and_then(|engine| {
                            engine.send_observed(command, |report, result| {
                                log(&events, command, report, result, preview, &target, start)
                            })
                        }) {
                        Ok(()) => Event::Sent(command),
                        Err(error) => {
                            worker_meters.clear();
                            engine = None;
                            Event::Failed(error.to_string())
                        }
                    },
                ),
                None => None,
            };
            if let Some(event) = event {
                if events.send(event).is_err() {
                    break;
                }
                repaint();
            }
            // Bounded drain keeps requests/disconnect responsive even in a busy stream.
            if let Some(active) = engine.as_mut() {
                let mut failure = None;
                for _ in 0..64 {
                    match active.receive() {
                        Ok(Some(Incoming::Status {
                            preamps: values,
                            outputs,
                            meters,
                        })) => {
                            worker_meters.publish(meters, Instant::now());
                            if last_meter_repaint.elapsed() >= Duration::from_millis(33) {
                                last_meter_repaint = Instant::now();
                                repaint();
                            }
                            if last_status != Some((values, outputs))
                                || last_emit.elapsed() >= Duration::from_millis(100)
                            {
                                last_status = Some((values, outputs));
                                last_emit = Instant::now();
                                if events
                                    .send(Event::Status {
                                        preamps: values,
                                        outputs,
                                    })
                                    .is_err()
                                {
                                    return;
                                }
                                repaint();
                            }
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(error) => {
                            failure = Some(error.to_string());
                            break;
                        }
                    }
                }
                if let Some(error) = failure {
                    worker_meters.clear();
                    engine = None;
                    if events.send(Event::Failed(error)).is_err() {
                        break;
                    }
                    repaint();
                }
            }
        }
    });
    (requests, receive_events, meter_feed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use d8_engine::{Channel, Gain};
    fn next(events: &Receiver<Event>) -> Event {
        events.recv_timeout(Duration::from_secs(2)).unwrap()
    }
    #[test]
    fn preview_connect_reads_nine_queries_before_enabling_and_refreshes_without_settings() {
        let (requests, events, _meters) = start(|| {});
        requests
            .send(Request::Connect {
                preview: true,
                device: Some(PathBuf::from("/does/not/exist")),
                layout: None,
            })
            .unwrap();
        for _ in 0..9 {
            let Event::Report(entry) = next(&events) else {
                panic!("startup query")
            };
            assert_eq!(entry.report[0], 0x74);
            assert_eq!(entry.outcome, Outcome::Preview);
        }
        assert!(matches!(next(&events), Event::Connected { .. }));
        let command = Command::gain(Channel::new(2).unwrap(), Gain::new(-12).unwrap());
        requests.send(Request::Send(command)).unwrap();
        let Event::Report(entry) = next(&events) else {
            panic!("write log")
        };
        assert_eq!(entry.report, command.report());
        assert!(matches!(next(&events),Event::Sent(sent) if sent==command));
        let Event::Status {
            preamps: values, ..
        } = next(&events)
        else {
            panic!("preamp readback")
        };
        assert_eq!(values[1].gain.unwrap().db(), -12);
        let phantom = Command::phantom(Channel::new(8).unwrap(), true);
        requests.send(Request::Send(phantom)).unwrap();
        let Event::Report(entry) = next(&events) else {
            panic!("48V write log")
        };
        assert_eq!(entry.report, phantom.report());
        assert_eq!(entry.outcome, Outcome::Preview);
        assert!(matches!(next(&events), Event::Sent(sent) if sent == phantom));
        let Event::Status {
            preamps: values, ..
        } = next(&events)
        else {
            panic!("48V readback")
        };
        assert!(values[7].phantom_power());
        assert!(values[..7].iter().all(|state| !state.phantom_power()));
        requests.send(Request::Refresh).unwrap();
        for _ in 0..9 {
            let Event::Report(entry) = next(&events) else {
                panic!("refresh query")
            };
            assert_eq!(entry.report[0], 0x74);
        }
        let Event::Refreshed(snapshot) = next(&events) else {
            panic!("snapshot")
        };
        assert_eq!(snapshot.preamps[1].gain.unwrap().db(), -12);
        assert!(snapshot.preamps[7].phantom_power());
        requests.send(Request::Disconnect).unwrap();
        assert!(matches!(next(&events), Event::Disconnected));
    }
    #[test]
    fn streaming_meter_updates_are_read_only_latest_only_and_clear_on_disconnect() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        struct Stream {
            device: SimulatedTransport,
            reports: Receiver<Report>,
            writes: Arc<AtomicUsize>,
        }
        impl Transport for Stream {
            fn write_report(&mut self, report: &Report) -> Result<()> {
                self.writes.fetch_add(1, Ordering::SeqCst);
                self.device.write_report(report)
            }
            fn read_report(&mut self) -> Result<Option<Report>> {
                Ok(self
                    .device
                    .read_report()?
                    .or_else(|| self.reports.try_recv().ok()))
            }
        }
        let (send_reports, reports) = mpsc::channel();
        let writes = Arc::new(AtomicUsize::new(0));
        let repaints = Arc::new(AtomicUsize::new(0));
        let notify = repaints.clone();
        let mut stream = Some(Stream {
            device: SimulatedTransport::default(),
            reports,
            writes: writes.clone(),
        });
        let (requests, events, meters) = start_with(
            move || {
                notify.fetch_add(1, Ordering::SeqCst);
            },
            move |_, _, _| Ok((Box::new(stream.take().unwrap()), "test stream".into())),
        );
        requests
            .send(Request::Connect {
                preview: false,
                device: None,
                layout: None,
            })
            .unwrap();
        for _ in 0..9 {
            assert!(matches!(next(&events), Event::Report(_)));
        }
        let Event::Connected { snapshot, .. } = next(&events) else {
            panic!("connected")
        };
        assert_eq!(snapshot.meters, d8_engine::MeterSnapshot::SILENT);
        assert!(
            meters.current(Instant::now()).is_none(),
            "live meters wait for fresh USB data after synchronization"
        );
        repaints.store(0, Ordering::SeqCst);
        // Preserve real status fields; vary only meter bytes at USB-report rate.
        let mut simulated = SimulatedTransport::default();
        simulated
            .write_report(&d8_engine::startup_commands()[0].report())
            .unwrap();
        let mut report = simulated.read_report().unwrap().unwrap();
        for raw in (6..70).rev() {
            report[208] = raw;
            report[239] = raw;
            report[204] = 16;
            report[205] = 96;
            send_reports.send(report).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            if let Some(latest) = meters.current(Instant::now())
                && latest.inputs[0].raw() == 6
            {
                assert_eq!(latest.inputs[31].raw(), 6);
                assert_eq!(latest.monitor1.map(|level| level.raw()), [16, 96]);
                break;
            }
            assert!(Instant::now() < deadline, "USB stream was not drained");
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            writes.load(Ordering::SeqCst),
            9,
            "meters send no USB requests/settings"
        );
        assert!(
            repaints.load(Ordering::SeqCst) <= 3,
            "a burst must not repaint per report"
        );
        requests.send(Request::Disconnect).unwrap();
        loop {
            if matches!(next(&events), Event::Disconnected) {
                break;
            }
        }
        assert!(meters.current(Instant::now()).is_none());
    }
    #[test]
    fn no_session_cannot_send_or_log_a_transport_attempt() {
        let (requests, events, _meters) = start(|| {});
        requests
            .send(Request::Send(Command::gain(
                Channel::new(1).unwrap(),
                Gain::new(0).unwrap(),
            )))
            .unwrap();
        assert!(matches!(next(&events), Event::Failed(_)));
    }
}
