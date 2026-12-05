//! Windows hardware sessions are read-only observers and publish no edit notices.
use d8_engine::Mix;
use std::io;
pub struct PeerSync;
impl PeerSync {
    pub fn new(_: &str) -> io::Result<Self> {
        Ok(Self)
    }
    pub fn notify(&self, _: Mix) {}
    pub fn changes(&self) -> [bool; 4] {
        [false; 4]
    }
}
