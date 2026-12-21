use crate::Failure;
use fs2::FileExt;
use monolex_model_core::{self as core, State};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const MAX_BYTES: u64 = 16 * 1024 * 1024;

pub fn input(path: &Path) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    if path == Path::new("-") {
        std::io::stdin()
            .lock()
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(Failure::io)?;
    } else {
        File::open(path)
            .map_err(Failure::io)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(Failure::io)?;
    }
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Failure::refused("input_limit", "input exceeds 16 MiB"));
    }
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<State, Failure> {
    core::decode_snapshot(bytes).map_err(Failure::model)
}

pub fn load(path: &Path) -> Result<State, Failure> {
    decode(&input(path)?)
}

pub struct LockedStore {
    path: PathBuf,
    _lock: File,
}

impl LockedStore {
    pub fn acquire(path: &Path) -> Result<Self, Failure> {
        if path == Path::new("-") {
            return Err(Failure::refused(
                "invalid_state_path",
                "--state must be a file path",
            ));
        }
        let name = path
            .file_name()
            .ok_or_else(|| Failure::refused("invalid_state_path", "state needs a file name"))?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent = parent.canonicalize().map_err(Failure::io)?;
        let path = parent.join(name);
        let mut lock_name = name.to_os_string();
        lock_name.push(".model.lock");
        let lock_path = parent.join(lock_name);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(Failure::io)?;
        FileExt::lock_exclusive(&lock).map_err(Failure::io)?;
        Ok(Self { path, _lock: lock })
    }

    pub fn load(&self) -> Result<State, Failure> {
        let migration = core::migrate_snapshot(&input(&self.path)?).map_err(Failure::model)?;
        Ok(migration.state)
    }

    pub fn publish(&self, state: &State, replace: bool) -> Result<(), Failure> {
        let mut bytes = serde_json::to_vec_pretty(state).map_err(Failure::json)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_BYTES {
            return Err(Failure::refused(
                "state_limit",
                "encoded state exceeds 16 MiB",
            ));
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| Failure::refused("invalid_state_path", "missing parent"))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(Failure::io)?;
        temporary.write_all(&bytes).map_err(Failure::io)?;
        temporary.as_file().sync_all().map_err(Failure::io)?;
        let published = if replace {
            temporary.persist(&self.path)
        } else {
            temporary.persist_noclobber(&self.path)
        };
        published.map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                Failure::refused("already_exists", "target appeared before publication")
            } else {
                Failure::indeterminate("publication_uncertain", e.error.to_string())
            }
        })?;
        #[cfg(unix)]
        File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|e| {
                Failure::indeterminate(
                    "durability_uncertain",
                    format!("state published; directory sync failed: {e}"),
                )
            })?;
        Ok(())
    }
}
