//! A separate read-only path: no Engine synchronization, queries, polls or settings.
use crate::{
    meter::MeterFeed,
    worker::{Event, Request},
};
use d8_engine::{HidTransport, Incoming, Result, Transport};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

pub fn start(repaint: impl Fn() + Send + 'static) -> (Sender<Request>, Receiver<Event>, MeterFeed) {
    start_with(repaint, |path| {
        HidTransport::open(path.as_deref()).map(|h| Box::new(h) as Box<dyn Transport>)
    })
}
fn start_with(
    repaint: impl Fn() + Send + 'static,
    mut open: impl FnMut(Option<PathBuf>) -> Result<Box<dyn Transport>> + Send + 'static,
) -> (Sender<Request>, Receiver<Event>, MeterFeed) {
    let (requests, rx) = mpsc::channel();
    let (tx, events) = mpsc::channel();
    let feed = MeterFeed::default();
    let worker_feed = feed.clone();
    thread::spawn(move || {
        let mut device: Option<Box<dyn Transport>> = None;
        let mut last_paint = Instant::now();
        let mut last_status = None;
        let mut last_status_emit = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(2)) {
                Ok(Request::Connect {
                    device: path,
                    preview,
                    ..
                }) => {
                    if preview {
                        let _=tx.send(Event::Failed("Preview requires --dry-run; observer never substitutes synthetic device input".into()));
                        repaint();
                        continue;
                    }
                    device = None;
                    worker_feed.clear();
                    last_status = None;
                    // Routing is unknown in a passive session: avoid counting oscillator inputs.
                    worker_feed.begin_routing_sync();
                    match open(path) {
                        Ok(h) => {
                            device = Some(h);
                            let _ = tx.send(Event::Observing {
                                label: "Observe · shared HID input · no USB writes".into(),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Event::Failed(e.to_string()));
                        }
                    }
                    repaint();
                }
                Ok(Request::Disconnect) => {
                    device = None;
                    worker_feed.clear();
                    let _ = tx.send(Event::Disconnected);
                    repaint();
                }
                Ok(Request::Refresh) => {
                    worker_feed.clear();
                    if device.is_some() {
                        let _ = tx.send(Event::Observing {
                            label: "Observe · waiting for fresh input".into(),
                        });
                    } else {
                        let _ = tx.send(Event::Disconnected);
                    }
                    repaint();
                }
                Ok(Request::Send(_)) => {
                    let _ = tx.send(Event::SyncWarning("Observe mode rejects USB writes".into()));
                    repaint();
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let Some(active) = device.as_mut() else {
                continue;
            };
            let mut failure = None;
            for _ in 0..64 {
                match active.read_report() {
                    Ok(Some(report)) => {
                        let now = Instant::now();
                        worker_feed.publish_report(&report, now);
                        if let Ok(Incoming::Status {
                            preamps,
                            outputs,
                            settings,
                            sample_rate,
                            ..
                        }) = d8_engine::decode_report(&report)
                        {
                            let current = (preamps, outputs, settings, sample_rate);
                            if last_status != Some(current)
                                || last_status_emit.elapsed() >= Duration::from_millis(100)
                            {
                                last_status = Some(current);
                                last_status_emit = now;
                                if tx
                                    .send(Event::Status {
                                        preamps,
                                        outputs,
                                        settings,
                                        sample_rate,
                                    })
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                        if last_paint.elapsed() >= Duration::from_millis(33) {
                            last_paint = now;
                            repaint();
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = failure {
                device = None;
                worker_feed.clear();
                let _ = tx.send(Event::Failed(e.to_string()));
                repaint();
            }
        }
    });
    (requests, events, feed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use d8_engine::{Channel, Command, Gain, Report};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    #[test]
    fn passive_session_reads_status_but_connect_refresh_and_send_never_write() {
        struct Input {
            rx: Receiver<Report>,
            calls: Arc<AtomicUsize>,
        }
        impl Transport for Input {
            fn read_report(&mut self) -> Result<Option<Report>> {
                Ok(self.rx.try_recv().ok())
            }
            fn ready_to_write(&mut self) -> Result<bool> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(true)
            }
            fn write_report(&mut self, _: &Report) -> Result<()> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }
        let (send, rx) = mpsc::channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut input = Some(Input {
            rx,
            calls: calls.clone(),
        });
        let (requests, events, feed) =
            start_with(|| {}, move |_| Ok(Box::new(input.take().unwrap())));
        requests
            .send(Request::Connect {
                preview: false,
                device: None,
                layout: None,
            })
            .unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::Observing { .. }
        ));
        let mut report = [96; 320];
        report[..16].fill(0);
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        report[16] = 7;
        send.send(report).unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::Status { .. }
        ));
        assert_eq!(
            feed.raw_reading(0x73, Instant::now()).unwrap().0.byte(16),
            Some(7)
        );
        requests
            .send(Request::Send(Command::gain(
                Channel::new(1).unwrap(),
                Gain::new(20).unwrap(),
            )))
            .unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::SyncWarning(_)
        ));
        requests.send(Request::Refresh).unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::Observing { .. }
        ));
        requests.send(Request::Disconnect).unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::Disconnected
        ));
        assert!(feed.raw_reading(0x73, Instant::now()).is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
