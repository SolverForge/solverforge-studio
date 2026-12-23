//! Content-addressed artifact store: SHA-256 named files, written through a
//! temporary file and atomic rename so a crash leaves no partial blobs.

use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Clone)]
pub struct ArtifactStore {
    root: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum ArtifactError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

impl ArtifactStore {
    /// Archive readers must not create directories or clean a concurrent writer's files.
    pub(crate) fn read_only(root: PathBuf) -> Self {
        Self { root }
    }

    /// Workers share the live store. Only service startup can recover abandoned writes.
    pub(crate) fn worker(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn open(root: impl Into<PathBuf>) -> Result<Self, ArtifactError> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        // Recover orphaned writes from an interrupted put: nothing references
        // a .tmp file, so it can be removed safely at open.
        for entry in std::fs::read_dir(&root)? {
            let entry = entry?;
            if entry.path().extension().is_some_and(|e| e == "tmp") {
                std::fs::remove_file(entry.path())?;
            }
        }
        Ok(Self { root })
    }

    /// Store bytes; returns the hex SHA-256 that names them. Storing the same
    /// bytes twice is a no-op.
    pub fn put(&self, bytes: &[u8]) -> Result<String, ArtifactError> {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let sha = hex(&hasher.finalize());
        let final_path = self.path(&sha);
        if final_path.exists() {
            if self.get_verified(&sha)?.is_none() {
                return Err(std::io::Error::other("artifact digest mismatch").into());
            }
            return Ok(sha);
        }
        // Identical plans can finish together. Never share an in-progress file.
        let tmp = self
            .root
            .join(format!("{}.tmp", studio_project::RequestId::generate()));
        use std::io::Write;
        let mut file = std::fs::File::create_new(&tmp)?;
        let write = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = write.and_then(|()| std::fs::rename(&tmp, &final_path)) {
            let _ = std::fs::remove_file(&tmp);
            if self.get_verified(&sha)?.is_none() {
                return Err(error.into());
            }
        }
        #[cfg(unix)]
        std::fs::File::open(&self.root)?.sync_all()?;
        Ok(sha)
    }

    pub fn get(&self, sha: &str) -> Result<Option<Vec<u8>>, ArtifactError> {
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let path = self.path(sha);
        if !path.exists() {
            return Ok(None);
        }
        Ok(Some(std::fs::read(path)?))
    }

    /// Read and verify the digest of a stored artifact.
    pub fn get_verified(&self, sha: &str) -> Result<Option<Vec<u8>>, ArtifactError> {
        let bytes = self.get(sha)?;
        if let Some(bytes) = &bytes {
            let mut hasher = Sha256::new();
            hasher.update(bytes);
            if hex(&hasher.finalize()) != sha {
                return Ok(None);
            }
        }
        Ok(bytes)
    }

    fn path(&self, sha: &str) -> PathBuf {
        self.root.join(sha)
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_dedup() {
        let dir = std::env::temp_dir().join(format!("studio-artifacts-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let store = ArtifactStore::open(&dir).unwrap();
        let sha = store.put(b"payload").unwrap();
        assert_eq!(
            store.get_verified(&sha).unwrap().as_deref(),
            Some(&b"payload"[..])
        );
        assert_eq!(store.put(b"payload").unwrap(), sha);
        assert_eq!(store.get(&sha).unwrap().unwrap().len(), 7);
        assert_eq!(store.get_verified("deadbeef").unwrap(), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn workers_leave_live_writes_alone_and_publish_identical_plans() {
        let dir = std::env::temp_dir().join(format!(
            "studio-race-{}",
            studio_project::RequestId::generate()
        ));
        let store = ArtifactStore::open(&dir).unwrap();
        let pending = dir.join("active.tmp");
        std::fs::write(&pending, b"unfinished").unwrap();
        let start = std::sync::Barrier::new(8);
        let plan = vec![37; 65536];
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        let worker = ArtifactStore::worker(dir.clone());
                        start.wait();
                        worker.put(&plan).unwrap()
                    })
                })
                .collect();
            for worker in workers {
                let digest = worker.join().unwrap();
                assert_eq!(store.get_verified(&digest).unwrap().as_ref(), Some(&plan));
            }
        });
        assert_eq!(std::fs::read(pending).unwrap(), b"unfinished");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn orphaned_tmp_files_are_recovered() {
        let dir = std::env::temp_dir().join(format!("studio-artifacts-tmp-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("partial.tmp"), b"junk").unwrap();
        ArtifactStore::open(&dir).unwrap();
        assert!(!dir.join("partial.tmp").exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
