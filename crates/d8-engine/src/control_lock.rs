//! Serialize complete control transactions across cooperating processes. Locks
//! are on the HID inode, so a renamed device cannot share another device's lock.
use crate::{Report, Result};
use rustix::fs::{FlockOperation, flock};
use std::{
    fs::File,
    io,
    time::{Duration, Instant},
};

pub(crate) const QUIET: Duration = Duration::from_millis(20);
const REPLY_LEASE: Duration = Duration::from_secs(2);
#[derive(Default)]
pub(crate) struct ControlLock {
    held: bool,
    query: Option<([u8; 8], Instant)>,
    quiet_until: Option<Instant>,
}
impl ControlLock {
    pub fn ready(&mut self, file: &File, now: Instant) -> Result<bool> {
        self.tick(file, now)?;
        if self.held {
            return Ok(self.query.is_none() && self.quiet_until.is_none());
        }
        match flock(file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => {
                self.held = true;
                Ok(true)
            }
            Err(error) => {
                let error = io::Error::from(error);
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) {
                    Ok(false)
                } else {
                    Err(error.into())
                }
            }
        }
    }
    pub fn written(&mut self, report: &Report, now: Instant) {
        if report[0] == 0x74 {
            self.query = Some((report[8..16].try_into().unwrap(), now + REPLY_LEASE));
            self.quiet_until = None;
        } else {
            self.failed_or_setting(now);
        }
    }
    pub fn failed_or_setting(&mut self, now: Instant) {
        self.query = None;
        self.quiet_until = Some(now + QUIET);
    }
    pub fn observe(&mut self, report: &Report, now: Instant) {
        if let Some((key, _)) = self.query
            && report[0] == 0x75
            && report[1..4] == [0; 3]
            && report[4..8] == [0x40, 1, 0, 0]
            && report[8..16] == key
        {
            self.query = None;
            self.quiet_until = Some(now + QUIET);
        }
    }
    pub fn tick(&mut self, file: &File, now: Instant) -> Result<()> {
        if self.held
            && (self.query.is_some_and(|(_, until)| now >= until)
                || self.quiet_until.is_some_and(|until| now >= until))
        {
            self.release(file)?;
        }
        Ok(())
    }
    pub fn release(&mut self, file: &File) -> Result<()> {
        if self.held {
            flock(file, FlockOperation::Unlock).map_err(io::Error::from)?;
        }
        *self = Self::default();
        Ok(())
    }
    pub fn closing_delay(&self, now: Instant) -> Duration {
        if !self.held {
            return Duration::ZERO;
        }
        self.quiet_until
            .map_or(QUIET, |until| until.saturating_duration_since(now))
            .min(QUIET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Query};
    #[test]
    fn independent_handles_cannot_interleave_queries_replies_or_quiet_periods() {
        let path = std::env::temp_dir().join(format!(
            "d8-control-lock-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let a = File::create(&path).unwrap();
        let b = File::options().read(true).write(true).open(&path).unwrap();
        let mut first = ControlLock::default();
        let mut second = ControlLock::default();
        let now = Instant::now();
        assert!(first.ready(&a, now).unwrap());
        let query = Command::query(Query::MONITOR1).report();
        first.written(&query, now);
        assert!(!second.ready(&b, now).unwrap());
        let mut reply = [0; 320];
        reply[0] = 0x75;
        reply[4..8].copy_from_slice(&320u32.to_le_bytes());
        reply[8] = 4;
        reply[12] = 3;
        first.observe(&reply, now);
        assert!(!first.ready(&a, now).unwrap());
        reply[12] = 0;
        first.observe(&reply, now);
        first
            .tick(&a, now + QUIET - Duration::from_millis(1))
            .unwrap();
        assert!(!second.ready(&b, now + QUIET).unwrap());
        first.tick(&a, now + QUIET).unwrap();
        assert!(second.ready(&b, now + QUIET).unwrap());
        second.failed_or_setting(now + QUIET);
        assert!(!first.ready(&a, now + QUIET).unwrap());
        second.tick(&b, now + QUIET * 2).unwrap();
        assert!(first.ready(&a, now + QUIET * 2).unwrap());
        first.written(&query, now + QUIET * 2);
        first.tick(&a, now + QUIET * 2 + REPLY_LEASE).unwrap();
        assert!(second.ready(&b, now + QUIET * 2 + REPLY_LEASE).unwrap());
        second.release(&b).unwrap();
        drop(a);
        drop(b);
        std::fs::remove_file(path).unwrap();
    }
}
