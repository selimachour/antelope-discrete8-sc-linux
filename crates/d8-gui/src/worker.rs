use crate::{meter::MeterFeed, peer_sync::PeerSync};
use d8_engine::{
    Command, CommandKind, DeviceSnapshot, Engine, HidTransport, Incoming, Mix, MixerState,
    OutputState, PreampState, Query, Result, RoutingLayout, SimulatedTransport, Transport,
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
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
    Observing {
        label: String,
    },
    Connected {
        label: String,
        snapshot: Box<DeviceSnapshot>,
    },
    Refreshed(Box<DeviceSnapshot>),
    Status {
        settings: d8_engine::DeviceSettings,
        sample_rate: Option<d8_engine::SampleRate>,
        preamps: [PreampState; 8],
        outputs: [OutputState; 4],
    },
    Mixer {
        mix: Mix,
        states: [MixerState; 32],
        requested: Instant,
    },
    SyncWarning(String),
    Disconnected,
    Sent(Command),
    Failed(String),
}
const WRITE_SPACING: Duration = Duration::from_millis(20);
const MIX_POLL_INTERVAL: Duration = Duration::from_millis(80);
const MIX_POLL_TIMEOUT: Duration = Duration::from_secs(1);
const MIX_SETTLE_DELAY: Duration = Duration::from_millis(1100);

struct MixerPoll {
    next: usize,
    due: Instant,
    pending: Option<(Mix, Instant)>,
    dirty: [bool; 4],
    paused: bool,
    settle: [Option<Instant>; 4],
}
impl MixerPoll {
    fn new(now: Instant) -> Self {
        Self {
            next: 0,
            due: now + MIX_POLL_INTERVAL,
            pending: None,
            dirty: [false; 4],
            paused: false,
            settle: [None; 4],
        }
    }
    fn reset(&mut self, now: Instant) {
        *self = Self::new(now);
    }
    fn request(&mut self, mix: Mix, now: Instant) {
        if self.paused {
            return;
        }
        if !self.dirty.iter().any(|dirty| *dirty) {
            self.due = self.due.max(now + MIX_POLL_INTERVAL);
        }
        self.dirty[mix.index()] = true;
        self.settle[mix.index()] = Some(now + MIX_SETTLE_DELAY);
    }
    fn pause(&mut self) {
        self.pending = None;
        self.dirty = [false; 4];
        self.settle = [None; 4];
        self.paused = true;
    }
    fn begin(&mut self, now: Instant) -> Option<(Mix, Command)> {
        for mix in Mix::ALL {
            if self.settle[mix.index()].is_some_and(|due| now >= due) {
                self.settle[mix.index()] = None;
                self.dirty[mix.index()] = true;
            }
        }
        if self.paused || self.pending.is_some() || now < self.due {
            return None;
        }
        let index = (0..4)
            .map(|offset| (self.next + offset) % 4)
            .find(|index| self.dirty[Mix::ALL[*index].index()])?;
        let mix = Mix::ALL[index];
        self.next = (index + 1) % 4;
        self.dirty[mix.index()] = false;
        self.pending = Some((mix, now));
        self.due = now + MIX_POLL_INTERVAL;
        Some((mix, Command::query(Query::mixer(mix))))
    }
    fn accept(&mut self, mix: Mix) -> Option<Instant> {
        let (expected, requested) = self.pending?;
        if mix != expected {
            return None;
        }
        self.pending = None;
        Some(requested)
    }
    fn timeout(&self, now: Instant) -> Option<Mix> {
        self.pending
            .filter(|(_, sent)| now.saturating_duration_since(*sent) >= MIX_POLL_TIMEOUT)
            .map(|(mix, _)| mix)
    }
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

// Tap every actual incoming report, including reports consumed during startup/refresh.
// Counting here cannot lose peaks when the renderer only paints at 30 fps.
struct MeteredTransport {
    inner: Box<dyn Transport>,
    feed: MeterFeed,
    live: bool,
}
impl Transport for MeteredTransport {
    fn ready_to_write(&mut self) -> Result<bool> {
        self.inner.ready_to_write()
    }
    fn write_report(&mut self, report: &d8_engine::Report) -> Result<()> {
        self.inner.write_report(report)
    }
    fn read_report(&mut self) -> Result<Option<d8_engine::Report>> {
        let report = self.inner.read_report()?;
        if self.live
            && let Some(report) = report.as_ref()
        {
            self.feed.publish_report(report, Instant::now());
        }
        Ok(report)
    }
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
        let mut talkback_held = false;
        let mut preview = false;
        let mut target = String::new();
        let mut last_status = None;
        let mut last_emit = Instant::now();
        let mut last_meter_repaint = Instant::now();
        let mut poll = MixerPoll::new(Instant::now());
        let mut queued_writes = VecDeque::new();
        let mut peers: Option<PeerSync> = None;
        let mut next_usb_write = Instant::now();
        'session: loop {
            let request = match receive_requests.recv_timeout(Duration::from_millis(5)) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            // Preserve request order while spacing user writes against background
            // queries. Waiting never blocks the continuous USB read loop.
            let request = match request {
                Some(Request::Send(command)) => {
                    queued_writes.push_back(command);
                    None
                }
                other => other,
            }
            .or_else(|| {
                (Instant::now() >= next_usb_write)
                    .then(|| queued_writes.pop_front())
                    .flatten()
                    .map(Request::Send)
            });
            let event = match request {
                Some(Request::Connect {
                    preview: selected,
                    device,
                    layout,
                }) => {
                    release_talkback(&mut engine, &mut talkback_held);
                    engine = None;
                    peers = None;
                    queued_writes.clear();
                    poll = MixerPoll::new(Instant::now());
                    worker_meters.clear();
                    worker_meters.begin_routing_sync();
                    last_status = None;
                    preview = selected;
                    let opened = open(preview, device, layout);
                    Some(
                        match opened.and_then(|(transport, label)| {
                            target = label;
                            let transport: Box<dyn Transport> = Box::new(MeteredTransport {
                                inner: transport,
                                feed: worker_meters.clone(),
                                live: !preview,
                            });
                            let mut connected = Engine::new(transport);
                            let snapshot =
                                connected.synchronize(Duration::from_secs(5), |_, _, _| {})?;
                            engine = Some(connected);
                            Ok(snapshot)
                        }) {
                            Ok(snapshot) => {
                                worker_meters.set_routing(snapshot.routing);
                                poll.reset(Instant::now());
                                next_usb_write = Instant::now() + WRITE_SPACING;
                                // A synchronization snapshot may contain an old status
                                // report. Live meters wait for the next actual USB read.
                                if preview {
                                    worker_meters.publish(snapshot.meters, Instant::now());
                                } else {
                                    worker_meters.clear();
                                }
                                last_status = Some((
                                    snapshot.preamps,
                                    snapshot.outputs,
                                    snapshot.sample_rate,
                                    snapshot.settings,
                                ));
                                last_emit = Instant::now();
                                if !preview {
                                    match PeerSync::new(&target) {
                                        Ok(bus) => peers = Some(bus),
                                        Err(error) => {
                                            let _=events.send(Event::SyncWarning(format!("Local mixer sync unavailable: {error}. Manual Refresh still works.")));
                                        }
                                    }
                                }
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
                    worker_meters.begin_routing_sync();
                    queued_writes.clear();
                    poll = MixerPoll::new(Instant::now());
                    worker_meters.clear();
                    Some(
                        match engine
                            .as_mut()
                            .ok_or_else(|| {
                                d8_engine::Error::Device("Connect a session first".into())
                            })
                            .and_then(|engine| {
                                engine.synchronize(Duration::from_secs(5), |_, _, _| {})
                            }) {
                            Ok(snapshot) => {
                                worker_meters.set_routing(snapshot.routing);
                                poll.reset(Instant::now());
                                next_usb_write = Instant::now() + WRITE_SPACING;
                                // A synchronization snapshot may contain an old status
                                // report. Live meters wait for the next actual USB read.
                                if preview {
                                    worker_meters.publish(snapshot.meters, Instant::now());
                                } else {
                                    worker_meters.clear();
                                }
                                last_status = Some((
                                    snapshot.preamps,
                                    snapshot.outputs,
                                    snapshot.sample_rate,
                                    snapshot.settings,
                                ));
                                Event::Refreshed(Box::new(snapshot))
                            }
                            Err(error) => {
                                worker_meters.clear();
                                release_talkback(&mut engine, &mut talkback_held);
                                engine = None;
                                Event::Failed(error.to_string())
                            }
                        },
                    )
                }
                Some(Request::Disconnect) => {
                    release_talkback(&mut engine, &mut talkback_held);
                    engine = None;
                    peers = None;
                    queued_writes.clear();
                    poll = MixerPoll::new(Instant::now());
                    worker_meters.clear();
                    last_status = None;
                    Some(Event::Disconnected)
                }
                Some(Request::Send(command)) => {
                    let result = match engine
                        .as_mut()
                        .ok_or_else(|| d8_engine::Error::Device("Connect a session first".into()))
                        .and_then(|engine| engine.try_send_observed(command, |_, _| {}))
                    {
                        Ok(false) => {
                            queued_writes.push_front(command);
                            None
                        }
                        Ok(true) => {
                            if let CommandKind::Device(d8_engine::DeviceSetting::TalkbackButton(
                                on,
                            )) = command.kind()
                            {
                                talkback_held = on;
                            }
                            if let CommandKind::Mixer { mix, .. } = command.kind() {
                                poll.request(mix, Instant::now());
                                if let Some(peers) = &peers {
                                    peers.notify(mix);
                                }
                            }
                            Some(Event::Sent(command))
                        }
                        Err(error) => {
                            if matches!(
                                command.kind(),
                                CommandKind::Device(d8_engine::DeviceSetting::TalkbackButton(true))
                            ) {
                                talkback_held = true;
                            }
                            release_talkback(&mut engine, &mut talkback_held);
                            worker_meters.clear();
                            engine = None;
                            Some(Event::Failed(error.to_string()))
                        }
                    };
                    next_usb_write = Instant::now() + WRITE_SPACING;
                    result
                }
                None => None,
            };
            if let Some(event) = event {
                if matches!(event, Event::Failed(_)) {
                    queued_writes.clear();
                    peers = None;
                }
                if events.send(event).is_err() {
                    break;
                }
                repaint();
            }
            if let Some(peers) = &peers {
                let changes = peers.changes();
                for mix in Mix::ALL {
                    if changes[mix.index()] {
                        poll.request(mix, Instant::now());
                    }
                }
            }
            // Bounded drain keeps requests/disconnect responsive even in a busy stream.
            if let Some(active) = engine.as_mut() {
                let mut failure = None;
                for _ in 0..64 {
                    match active.receive() {
                        Ok(Some(Incoming::Status {
                            preamps: values,
                            settings,
                            outputs,
                            sample_rate,
                            ..
                        })) => {
                            if !preview && last_meter_repaint.elapsed() >= Duration::from_millis(33)
                            {
                                last_meter_repaint = Instant::now();
                                repaint();
                            }
                            let changed =
                                last_status != Some((values, outputs, sample_rate, settings));
                            if changed || last_emit.elapsed() >= Duration::from_millis(100) {
                                last_status = Some((values, outputs, sample_rate, settings));
                                last_emit = Instant::now();
                                if events
                                    .send(Event::Status {
                                        settings,
                                        sample_rate,
                                        preamps: values,
                                        outputs,
                                    })
                                    .is_err()
                                {
                                    break 'session;
                                }
                                if changed {
                                    repaint();
                                }
                            }
                        }
                        Ok(Some(Incoming::Mixer { mix, states })) => {
                            if let Some(requested) = poll.accept(mix) {
                                if events
                                    .send(Event::Mixer {
                                        mix,
                                        states,
                                        requested,
                                    })
                                    .is_err()
                                {
                                    break 'session;
                                }
                                repaint();
                            }
                        }
                        Ok(Some(_)) => {
                            // AFX bytes may change independently of the main status stream.
                            if !preview
                                && last_meter_repaint.elapsed() >= Duration::from_millis(33)
                                && worker_meters.raw_reading(0x83, Instant::now()).is_some()
                            {
                                last_meter_repaint = Instant::now();
                                repaint();
                            }
                        }
                        Ok(None) => break,
                        Err(error) => {
                            failure = Some(error.to_string());
                            break;
                        }
                    }
                }
                if failure.is_none() {
                    if let Some(mix) = poll.timeout(Instant::now()) {
                        poll.pause();
                        let _=events.send(Event::SyncWarning(format!("Mixer readback paused: timed out reading {mix}. Live status remains connected; Refresh retries readback.")));
                        repaint();
                    } else if queued_writes.is_empty()
                        && Instant::now() >= next_usb_write
                        && let Some((mix, command)) = poll.begin(Instant::now())
                    {
                        let result = active.try_send_observed(command, |_, _| {});
                        next_usb_write = Instant::now() + WRITE_SPACING;
                        if matches!(result, Ok(false)) {
                            poll.pending = None;
                            poll.dirty[mix.index()] = true;
                        } else if let Err(error) = result {
                            poll.pause();
                            let _=events.send(Event::SyncWarning(format!("Mixer readback paused: {error}. Live status remains connected; Refresh retries readback.")));
                            repaint();
                        }
                    }
                }
                if let Some(error) = failure {
                    queued_writes.clear();
                    worker_meters.clear();
                    release_talkback(&mut engine, &mut talkback_held);
                    engine = None;
                    peers = None;
                    if events.send(Event::Failed(error)).is_err() {
                        break;
                    }
                    repaint();
                }
            }
        }
        release_talkback(&mut engine, &mut talkback_held);
    });
    (requests, receive_events, meter_feed)
}

fn release_talkback(engine: &mut Option<Engine<Box<dyn Transport>>>, held: &mut bool) {
    if *held {
        if let Some(engine) = engine {
            let _ = engine
                .send(Command::device(d8_engine::DeviceSetting::TalkbackButton(false)).unwrap());
        }
        *held = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d8_engine::{Channel, Gain, Report};
    fn next(events: &Receiver<Event>) -> Event {
        events.recv_timeout(Duration::from_secs(2)).unwrap()
    }
    #[test]
    fn talkback_releases_on_disconnect_or_worker_exit_but_never_releases_a_physical_hold() {
        use std::sync::{Arc, Mutex};
        struct Record {
            device: SimulatedTransport,
            writes: Arc<Mutex<Vec<Report>>>,
        }
        impl Transport for Record {
            fn write_report(&mut self, r: &Report) -> Result<()> {
                self.writes.lock().unwrap().push(*r);
                self.device.write_report(r)
            }
            fn read_report(&mut self) -> Result<Option<Report>> {
                self.device.read_report()
            }
        }
        for (local_hold, disconnect) in [(true, true), (true, false), (false, false)] {
            let writes = Arc::new(Mutex::new(Vec::new()));
            let recorded = writes.clone();
            let mut state = SimulatedTransport::default().snapshot();
            state.settings.talkback = 8;
            let mut transport = Some(Record {
                device: SimulatedTransport::from_snapshot(state),
                writes: recorded,
            });
            let (requests, events, _) = start_with(
                || {},
                move |_, _, _| Ok((Box::new(transport.take().unwrap()), "record".into())),
            );
            requests
                .send(Request::Connect {
                    preview: false,
                    device: None,
                    layout: None,
                })
                .unwrap();
            assert!(matches!(next(&events), Event::Connected { .. }));
            if local_hold {
                requests
                    .send(Request::Send(
                        Command::device(d8_engine::DeviceSetting::TalkbackButton(true)).unwrap(),
                    ))
                    .unwrap();
                while !matches!(next(&events), Event::Sent(_)) {}
            }
            if disconnect {
                requests.send(Request::Disconnect).unwrap();
                while !matches!(next(&events), Event::Disconnected) {}
            }
            drop(requests);
            // Event-channel closure joins the worker's cleanup without a timing sleep.
            while events.recv_timeout(Duration::from_secs(2)).is_ok() {}
            let values = writes
                .lock()
                .unwrap()
                .iter()
                .filter(|r| r[16] == 0x1f)
                .map(|r| r[17])
                .collect::<Vec<_>>();
            assert_eq!(values, if local_hold { vec![1, 0] } else { vec![] });
        }
    }
    #[test]
    fn synchronization_counts_every_received_full_scale_reading_without_drawing() {
        let mut state = SimulatedTransport::default().snapshot();
        state.meters.inputs[31] = d8_engine::MeterLevel::from_raw(0);
        let feed = MeterFeed::default();
        let transport = MeteredTransport {
            inner: Box::new(SimulatedTransport::from_snapshot(state)),
            feed: feed.clone(),
            live: true,
        };
        let mut engine = Engine::new(transport);
        engine
            .synchronize(Duration::from_secs(1), |_, _, _| {})
            .unwrap();
        assert_eq!(feed.clips()[31], 14);
        assert_eq!(feed.clips().into_iter().sum::<u64>(), 14);
    }
    #[test]
    fn preview_connect_and_refresh_observe_edits_without_hardware() {
        let (requests, events, _meters) = start(|| {});
        requests
            .send(Request::Connect {
                preview: true,
                device: Some(PathBuf::from("/does/not/exist")),
                layout: None,
            })
            .unwrap();
        assert!(matches!(next(&events), Event::Connected { .. }));
        let command = Command::gain(Channel::new(2).unwrap(), Gain::new(-12).unwrap());
        requests.send(Request::Send(command)).unwrap();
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
            14,
            "meters send no USB requests/settings"
        );
        assert!(
            repaints.load(Ordering::SeqCst) <= 3,
            "a burst must not repaint per report"
        );
        let mut afx = report;
        afx[0] = 0x83;
        afx[16] = 18;
        afx[319] = 231;
        send_reports.send(afx).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while meters.raw_reading(0x83, Instant::now()).is_none() {
            assert!(
                Instant::now() < deadline,
                "AFX stream must reach the explorer"
            );
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            meters
                .raw_reading(0x83, Instant::now())
                .unwrap()
                .0
                .byte(319),
            Some(231)
        );
        requests.send(Request::Disconnect).unwrap();
        loop {
            if matches!(next(&events), Event::Disconnected) {
                break;
            }
        }
        assert!(meters.current(Instant::now()).is_none());
        assert!(meters.raw_reading(0x83, Instant::now()).is_none());
    }
    #[test]
    fn edit_reads_are_idle_until_notified_serial_and_reset_after_pause() {
        let now = Instant::now();
        let mut poll = MixerPoll::new(now);
        assert!(
            poll.begin(now + Duration::from_secs(30)).is_none(),
            "idle sessions never poll"
        );
        for (index, mix) in Mix::ALL.into_iter().enumerate() {
            let requested = now + Duration::from_secs(index as u64 * 2);
            poll.request(mix, requested);
            assert!(poll.begin(requested).is_none(), "debounce notifications");
            let sent = requested + MIX_POLL_INTERVAL;
            let (actual, command) = poll.begin(sent).unwrap();
            assert_eq!(actual, mix);
            assert_eq!(command, Command::query(Query::mixer(mix)));
            assert!(poll.begin(sent + MIX_POLL_INTERVAL).is_none());
            assert!(poll.accept(Mix::ALL[(index + 1) % 4]).is_none());
            assert_eq!(poll.timeout(sent + MIX_POLL_TIMEOUT), Some(mix));
            assert_eq!(poll.accept(mix), Some(sent));
            let settle = requested + MIX_SETTLE_DELAY;
            assert_eq!(
                poll.begin(settle).unwrap().0,
                mix,
                "one final read reconciles a delayed/concurrent write"
            );
            poll.accept(mix).unwrap();
            assert!(
                poll.begin(sent + Duration::from_secs(10)).is_none(),
                "no recurring idle query"
            );
        }
        poll.pause();
        poll.request(Mix::Monitor1, now + Duration::from_secs(20));
        assert!(poll.begin(now + Duration::from_secs(30)).is_none());
        poll.reset(now);
        assert!(poll.pending.is_none());
        assert!(poll.begin(now + Duration::from_secs(1)).is_none());
        poll.request(Mix::Monitor1, now);
        poll.request(Mix::Monitor1, now + Duration::from_millis(20));
        assert_eq!(
            poll.begin(now + MIX_POLL_INTERVAL).unwrap().0,
            Mix::Monitor1
        );
        // A newer edit while a read is pending gets another read, not lost.
        poll.request(Mix::Monitor1, now + MIX_POLL_INTERVAL);
        poll.accept(Mix::Monitor1).unwrap();
        assert!(poll.begin(now + MIX_POLL_INTERVAL * 2).is_some());
    }

    #[test]
    fn a_missing_edit_read_pauses_sync_without_disconnecting_other_controls() {
        struct MissingReply {
            device: SimulatedTransport,
            reads: usize,
        }
        impl Transport for MissingReply {
            fn write_report(&mut self, report: &Report) -> Result<()> {
                if report[0] == 0x74 {
                    self.reads += 1;
                    if self.reads > 14 {
                        return Ok(());
                    }
                }
                self.device.write_report(report)
            }
            fn read_report(&mut self) -> Result<Option<Report>> {
                self.device.read_report()
            }
        }
        let mut device = Some(MissingReply {
            device: SimulatedTransport::default(),
            reads: 0,
        });
        let (requests, events, _) = start_with(
            || {},
            move |_, _, _| {
                Ok((
                    Box::new(device.take().unwrap()),
                    "missing-reply test".into(),
                ))
            },
        );
        requests
            .send(Request::Connect {
                preview: true,
                device: None,
                layout: None,
            })
            .unwrap();
        assert!(matches!(next(&events), Event::Connected { .. }));
        requests
            .send(Request::Send(Command::mixer(
                Mix::Monitor1,
                d8_engine::MixerSlot::new(1).unwrap(),
                MixerState::new(-20, 0).unwrap(),
            )))
            .unwrap();
        loop {
            match next(&events) {
                Event::SyncWarning(message) => {
                    assert!(message.contains("paused"));
                    break;
                }
                Event::Failed(error) => panic!("read timeout disconnected the session: {error}"),
                _ => {}
            }
        }
        let gain = Command::gain(Channel::new(2).unwrap(), Gain::new(3).unwrap());
        requests.send(Request::Send(gain)).unwrap();
        assert!(matches!(next(&events),Event::Sent(command) if command==gain));
        assert!(
            matches!(next(&events),Event::Status {preamps,..} if preamps[1].gain.unwrap().db()==3)
        );
        requests.send(Request::Disconnect).unwrap();
        assert!(matches!(next(&events), Event::Disconnected));
    }

    #[cfg(unix)]
    #[test]
    fn two_instances_observe_all_mix_fields_without_refresh_or_follower_setting_writes() {
        use std::sync::{Arc, Mutex};
        type Traffic = Arc<Mutex<Vec<(usize, Instant, Report)>>>;
        struct SharedDevice {
            state: Arc<Mutex<DeviceSnapshot>>,
            incoming: VecDeque<Report>,
            traffic: Traffic,
            id: usize,
        }
        impl Transport for SharedDevice {
            fn write_report(&mut self, report: &Report) -> Result<()> {
                self.traffic
                    .lock()
                    .unwrap()
                    .push((self.id, Instant::now(), *report));
                let mut state = self.state.lock().unwrap();
                let mut simulator = SimulatedTransport::from_snapshot(*state);
                simulator.write_report(report)?;
                *state = simulator.snapshot();
                while let Some(reply) = simulator.read_report()? {
                    self.incoming.push_back(reply);
                }
                Ok(())
            }
            fn read_report(&mut self) -> Result<Option<Report>> {
                Ok(self.incoming.pop_front())
            }
        }
        let state = Arc::new(Mutex::new(SimulatedTransport::default().snapshot()));
        let traffic: Traffic = Arc::default();
        let mut sessions = Vec::new();
        for id in 0..2 {
            let mut transport = Some(SharedDevice {
                state: state.clone(),
                incoming: VecDeque::new(),
                traffic: traffic.clone(),
                id,
            });
            let session = start_with(
                || {},
                move |_, _, _| {
                    Ok((
                        Box::new(transport.take().unwrap()),
                        "shared fake device".into(),
                    ))
                },
            );
            session
                .0
                .send(Request::Connect {
                    preview: false,
                    device: None,
                    layout: None,
                })
                .unwrap();
            assert!(matches!(next(&session.1), Event::Connected { .. }));
            sessions.push(session);
        }
        thread::sleep(Duration::from_millis(130));
        assert_eq!(
            traffic.lock().unwrap().len(),
            28,
            "two idle sessions send only their fourteen startup queries"
        );
        let change = Instant::now();
        let expected = Mix::ALL.map(|mix| {
            MixerState::new(-20 - i16::from(mix.id()), i16::from(mix.id()) * 10 - 15)
                .unwrap()
                .with_mute(true)
                .with_solo(true)
        });
        for (mix, expected) in Mix::ALL.into_iter().zip(expected) {
            for slot in [1, 32] {
                sessions[0]
                    .0
                    .send(Request::Send(Command::mixer(
                        mix,
                        d8_engine::MixerSlot::new(slot).unwrap(),
                        expected,
                    )))
                    .unwrap();
            }
        }
        let mut seen = [false; 4];
        let deadline = Instant::now() + Duration::from_secs(2);
        while !seen.into_iter().all(|seen| seen) {
            assert!(
                Instant::now() < deadline,
                "follower did not synchronize every mix"
            );
            if let Event::Mixer {
                mix,
                states,
                requested,
            } = next(&sessions[1].1)
            {
                let target = expected[Mix::ALL
                    .iter()
                    .position(|candidate| *candidate == mix)
                    .unwrap()];
                if requested >= change && states[0] == target && states[31] == target {
                    seen[mix.index()] = true;
                    assert!(
                        states[1..31]
                            .iter()
                            .all(|state| *state == MixerState::new(-90, 0).unwrap())
                    );
                }
            }
        }
        // Let the bounded post-edit settling reads finish, then prove idle silence.
        thread::sleep(Duration::from_millis(1400));
        let settled_count = traffic.lock().unwrap().len();
        thread::sleep(Duration::from_millis(200));
        assert_eq!(
            traffic.lock().unwrap().len(),
            settled_count,
            "settled sessions do not keep polling"
        );
        {
            let traffic = traffic.lock().unwrap();
            assert_eq!(
                traffic
                    .iter()
                    .filter(|(_, _, report)| report[0] == 0x70)
                    .count(),
                8
            );
            assert!(
                traffic
                    .iter()
                    .filter(|(id, _, _)| *id == 1)
                    .all(|(_, _, report)| report[0] == 0x74),
                "following changes must not replay settings"
            );
            for id in 0..2 {
                let writes: Vec<_> = traffic
                    .iter()
                    .filter(|(owner, _, _)| *owner == id)
                    .collect();
                for pair in writes.windows(2) {
                    assert!(pair[1].1.duration_since(pair[0].1) >= WRITE_SPACING);
                }
                assert!(
                    writes
                        .iter()
                        .skip(14)
                        .filter(|(_, _, report)| report[0] == 0x74)
                        .all(|(_, _, report)| report[8] == 4),
                    "background reads never refresh routing"
                );
            }
        }
        for (requests, events, _) in sessions {
            requests.send(Request::Disconnect).unwrap();
            loop {
                if matches!(next(&events), Event::Disconnected) {
                    break;
                }
            }
        }
    }
    #[test]
    fn no_session_rejects_commands_without_a_transport() {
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
