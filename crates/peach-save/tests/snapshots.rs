use std::{
    env, fs,
    io::{self, ErrorKind},
    path::PathBuf,
    process,
    sync::atomic::{AtomicU64, Ordering},
    thread,
};

use peach_save::SaveStore;

struct Fixture {
    root: PathBuf,
    store: SaveStore,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = env::temp_dir().join(format!("peach-save-test-{}-{id}", process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    return Self {
                        store: SaveStore::new(&root),
                        root,
                    };
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("failed to create temporary directory: {e}"),
            }
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn slots_are_portable_and_isolated() -> io::Result<()> {
    let f = Fixture::new();
    let store = &f.store;
    assert_eq!(store.load("empty").unwrap_err().kind(), ErrorKind::NotFound);
    for name in ["", ".", "../outside", "x/y", "a:b", &"x".repeat(65)] {
        assert_eq!(
            store.save(name, 1, &[]).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    assert!(store.save("zero", 0, &[]).is_err());
    assert_eq!(store.save("Island-01", 1, &[0, 255, 128])?, 1);
    assert_eq!(store.save("auto_save", 7, &[])?, 1);
    assert_eq!(store.slots()?, ["auto_save", "island-01"]);
    assert_eq!(store.load("island-01")?.data, [0, 255, 128]);
    assert_eq!(store.load("AUTO_SAVE")?.version, 7);
    Ok(())
}

#[test]
fn migration_is_ordered_and_only_published_on_explicit_save() -> io::Result<()> {
    let f = Fixture::new();
    let store = &f.store;
    store.save("a", 1, &[9])?;
    let upgraded = store.load_as("a", 3, |v, bytes| {
        let mut next = bytes.to_owned();
        next.push(v as u8);
        Ok(next)
    })?;
    assert_eq!(upgraded.version, 3);
    assert_eq!(upgraded.data, [9, 1, 2]);
    assert!(
        store
            .load_as("a", 2, |_, _| Err(io::Error::other("failed")))
            .is_err()
    );
    assert_eq!(store.load("a")?.version, 1);
    store.save("a", upgraded.version, &upgraded.data)?;
    assert!(store.load_as("a", 2, |_, _| unreachable!()).is_err());
    assert!(store.save("a", 1, &[]).is_err());
    assert_eq!(store.load("a")?.data, [9, 1, 2]);
    Ok(())
}

#[test]
fn detects_damage_and_keeps_the_last_good_backup() -> io::Result<()> {
    let f = Fixture::new();
    let store = &f.store;
    let path = f.root.join("slot-a.sav");
    store.save("a", 1, b"past")?;
    store.save("a", 1, b"present")?;
    let valid = fs::read(&path)?;
    for offset in [0, 8, 12, 20, 24, valid.len() - 1] {
        let mut damaged = valid.clone();
        damaged[offset] ^= 0x40;
        fs::write(&path, damaged)?;
        let restored = store.load("a")?;
        assert!(restored.recovered);
        assert_eq!(restored.sequence, 1);
        assert_eq!(restored.data, b"past");
    }
    fs::remove_file(&path)?;
    assert_eq!(store.slots()?, ["a"]);
    assert!(store.load("a")?.recovered);
    fs::write(&path, b"partial")?;
    assert_eq!(store.save("a", 1, b"repaired")?, 2);
    assert!(!store.load("a")?.recovered);
    fs::write(&path, b"bad")?;
    assert_eq!(store.load("a")?.data, b"past");
    fs::write(path.with_extension("bak"), b"bad")?;
    assert!(store.load("a").is_err());
    assert!(store.save("a", 1, b"new game").is_err());
    assert_eq!(fs::read(path)?, b"bad");
    Ok(())
}

#[test]
fn incompatible_container_never_falls_back_or_gets_overwritten() -> io::Result<()> {
    let f = Fixture::new();
    f.store.save("a", 1, b"old")?;
    f.store.save("a", 2, b"new")?;
    let path = f.root.join("slot-a.sav");
    let mut future = fs::read(&path)?;
    future[7] = 2;
    fs::write(&path, &future)?;
    assert_eq!(
        f.store.load("a").unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert!(f.store.save("a", 1, &[]).is_err());
    assert_eq!(fs::read(&path)?, future);
    Ok(())
}

#[test]
fn interrupted_and_failed_writes_keep_the_committed_snapshot() -> io::Result<()> {
    let f = Fixture::new();
    f.store.save("a", 1, b"committed")?;
    fs::write(f.root.join("slot-a.tmp"), b"incomplete")?;
    assert_eq!(f.store.load("a")?.data, b"committed");
    let blocked = f.root.join("slot-a.bak");
    fs::create_dir(&blocked)?;
    assert!(f.store.save("a", 1, b"uncommitted").is_err());
    assert_eq!(f.store.load("a")?.data, b"committed");
    fs::remove_dir(blocked)?;
    assert_eq!(f.store.save("a", 1, b"retry")?, 2);
    assert_eq!(f.store.load("a")?.data, b"retry");
    Ok(())
}

#[test]
fn concurrent_writers_cannot_publish_the_same_sequence() -> io::Result<()> {
    let f = Fixture::new();
    let writers: Vec<_> = (0..4)
        .map(|i| {
            let store = f.store.clone();
            thread::spawn(move || store.save("slot", 1, &[i]))
        })
        .collect();
    let mut sequences = Vec::new();
    for writer in writers {
        sequences.push(writer.join().unwrap()?);
    }
    sequences.sort_unstable();
    assert_eq!(sequences, [1, 2, 3, 4]);
    assert_eq!(f.store.load("slot")?.sequence, 4);
    Ok(())
}
