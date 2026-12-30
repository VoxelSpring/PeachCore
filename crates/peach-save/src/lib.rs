//! Versioned game snapshots with a previous-generation fallback.
#![forbid(unsafe_code)]

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Error, ErrorKind},
    path::{Path, PathBuf},
};

mod format;

/// Maximum size of one uncompressed game payload, excluding the envelope.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Save {
    /// Application-defined data version. The envelope has its own version.
    pub version: u32,
    /// Consecutive within the valid snapshot history of this slot.
    pub sequence: u64,
    pub data: Vec<u8>,
    /// True if the latest file was missing or damaged and we used its backup.
    pub recovered: bool,
}

#[derive(Debug, Clone)]
pub struct SaveStore {
    root: PathBuf,
}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn validate(version: u32, data: &[u8]) -> io::Result<()> {
    if version == 0 || data.len() > MAX_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "invalid save version or size",
        ));
    }
    Ok(())
}

impl SaveStore {
    /// Use a game-owned directory. Created lazily on first save.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn path(&self, slot: &str) -> io::Result<PathBuf> {
        if !valid_name(slot) {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid save slot name",
            ));
        }
        Ok(self
            .root
            .join(format!("slot-{}.sav", slot.to_ascii_lowercase())))
    }

    /// Sorted slot names, including damaged saves so they remain discoverable.
    pub fn slots(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut names = BTreeSet::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(name) = name.to_str().and_then(|n| n.strip_prefix("slot-"))
                && let Some(slot) = name
                    .strip_suffix(".sav")
                    .or_else(|| name.strip_suffix(".bak"))
                && valid_name(slot)
                && !slot.bytes().any(|b| b.is_ascii_uppercase())
                && entry.file_type()?.is_file()
            {
                names.insert(slot.to_owned());
            }
        }
        Ok(names.into_iter().collect())
    }

    /// Refuse to replace unsupported versions and never silently reset a corrupt slot.
    pub fn load(&self, slot: &str) -> io::Result<Save> {
        let path = self.path(slot)?;
        let primary = match format::read(&path) {
            Ok(save) => return Ok(save),
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::NotFound | ErrorKind::InvalidData | ErrorKind::UnexpectedEof
                ) =>
            {
                e
            }
            Err(e) => return Err(e),
        };
        match format::read(&path.with_extension("bak")) {
            Ok(save) => Ok(Save {
                recovered: true,
                ..save
            }),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(primary),
            Err(e) => Err(e),
        }
    }

    /// Upgrade one application version per callback. Never writes to disk.
    pub fn load_as(
        &self,
        slot: &str,
        target: u32,
        mut upgrade: impl FnMut(u32, &[u8]) -> io::Result<Vec<u8>>,
    ) -> io::Result<Save> {
        validate(target, &[])?;
        let mut save = self.load(slot)?;
        if save.version > target {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "save requires a newer game",
            ));
        }
        while save.version < target {
            save.data = upgrade(save.version, &save.data)?;
            save.version += 1;
            validate(save.version, &save.data)?;
        }
        Ok(save)
    }

    /// Serialize writers for this slot. Publish only complete, flushed files by rename.
    pub fn save(&self, slot: &str, version: u32, data: &[u8]) -> io::Result<u64> {
        let path = self.path(slot)?;
        validate(version, data)?;
        fs::create_dir_all(&self.root)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let previous = match self.load(slot) {
            Ok(save) if save.version > version => {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "refusing to downgrade save",
                ));
            }
            Ok(save) => Some(save),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let sequence = previous
            .as_ref()
            .map_or(0, |p| p.sequence)
            .checked_add(1)
            .ok_or_else(|| Error::other("save sequence exhausted"))?;
        let staged = path.with_extension("tmp");
        let backup = path.with_extension("prev");
        let publish = || {
            stage(&staged, version, sequence, data)?;
            if let Some(old) = previous.as_ref().filter(|s| !s.recovered) {
                stage(&backup, old.version, old.sequence, &old.data)?;
                fs::rename(&backup, path.with_extension("bak"))?;
                self.sync_directory()?;
            }
            fs::rename(&staged, &path)?;
            self.sync_directory()?;
            Ok(sequence)
        };
        let result = publish();
        if result.is_err() {
            let _ = fs::remove_file(staged);
            let _ = fs::remove_file(backup);
        }
        result
    }

    fn sync_directory(&self) -> io::Result<()> {
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        Ok(())
    }
}

/// Only a writer holding this slot's lock may discard an abandoned staging file.
fn stage(path: &Path, version: u32, sequence: u64, data: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    let mut file = File::create_new(path)?;
    format::write(&mut file, version, sequence, data)?;
    file.sync_all()
}
