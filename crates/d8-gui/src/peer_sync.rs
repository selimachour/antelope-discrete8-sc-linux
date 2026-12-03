//! Local edit notices only. Peers still read the device; no settings or claimed
//! device values are accepted from IPC, and idle instances send no USB queries.
use d8_engine::Mix;
use std::{
    fs::{self, DirBuilder},
    io,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub struct PeerSync {
    socket: UnixDatagram,
    path: PathBuf,
    directory: PathBuf,
    prefix: Vec<u8>,
}
impl PeerSync {
    pub fn new(device: &str) -> io::Result<Self> {
        let uid = fs::metadata("/proc/self")?.uid();
        if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
            let root = PathBuf::from(runtime);
            if let Ok(metadata) = fs::symlink_metadata(&root)
                && metadata.is_dir()
                && metadata.uid() == uid
                && metadata.mode() & 0o077 == 0
                && root.as_os_str().len() < 60
                && let Ok(peer) = Self::bind_in(&root.join("d8control-sync"), device, uid)
            {
                return Ok(peer);
            }
        }
        Self::bind_in(
            &std::env::temp_dir().join(format!("d8control-sync-{uid}")),
            device,
            uid,
        )
    }
    fn bind_in(directory: &Path, device: &str, uid: u32) -> io::Result<Self> {
        match DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let metadata = fs::symlink_metadata(directory)?;
        if !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "peer directory must be private and owned by this user",
            ));
        }
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = directory.join(format!("peer-{}-{nonce:x}.sock", std::process::id()));
        let socket = UnixDatagram::bind(&path)?;
        if let Err(error) = socket.set_nonblocking(true) {
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        Ok(Self {
            socket,
            path,
            directory: directory.into(),
            prefix: format!("D8MIX1\n{device}\n").into_bytes(),
        })
    }
    pub fn notify(&self, mix: Mix) {
        let mut message = self.prefix.clone();
        message.push(mix.id());
        let Ok(entries) = fs::read_dir(&self.directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path == self.path || !entry.file_name().to_string_lossy().starts_with("peer-") {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !metadata.file_type().is_socket() {
                continue;
            }
            if let Err(error) = self.socket.send_to(&message, &path)
                && matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                )
            {
                let _ = fs::remove_file(path);
            }
        }
    }
    pub fn changes(&self) -> [bool; 4] {
        let mut changed = [false; 4];
        for _ in 0..64 {
            let mut bytes = [0; 512];
            match self.socket.recv(&mut bytes) {
                Ok(length)
                    if length == self.prefix.len() + 1
                        && bytes[..self.prefix.len()] == self.prefix =>
                {
                    if let Ok(mix) = Mix::from_id(bytes[length - 1]) {
                        changed[mix.index()] = true;
                    }
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        changed
    }
}
impl Drop for PeerSync {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notices_are_device_scoped_coalesced_and_sockets_are_removed_on_close() {
        let uid = fs::metadata("/proc/self").unwrap().uid();
        let root = std::env::temp_dir().join(format!(
            "d8-peer-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let a = PeerSync::bind_in(&root, "device-a", uid).unwrap();
        let b = PeerSync::bind_in(&root, "device-a", uid).unwrap();
        let other = PeerSync::bind_in(&root, "device-b", uid).unwrap();
        for mix in Mix::ALL {
            a.notify(mix);
        }
        assert_eq!(b.changes(), [true; 4]);
        assert_eq!(other.changes(), [false; 4]);
        assert_eq!(a.changes(), [false; 4]);
        // Malformed datagrams cannot become a command or a read request.
        a.socket.send_to(b"garbage", &b.path).unwrap();
        assert_eq!(b.changes(), [false; 4]);
        let old = b.path.clone();
        drop(b);
        assert!(!old.exists());
        drop(a);
        drop(other);
        fs::remove_dir(root).unwrap();
    }
}
