use peach_net::{Client, Command, Server, Status};
use peach_save::SaveStore;
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const LOCAL: &str = "127.0.0.1:0";

struct Directory(PathBuf);

impl Directory {
    fn new(case: &str) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("peach-net-{}-{case}-{nonce}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn restart_restores_positions_materials_revisions_and_consumed_sequences() -> io::Result<()> {
    let dir = Directory::new("resume")?;
    let server = Server::open(LOCAL, &dir.0)?;
    assert!(Server::open(LOCAL, &dir.0).is_err());
    let mut a = Client::connect(server.addr(), "甲")?;
    let mut b = Client::connect(server.addr(), "乙")?;
    a.step([-1, 0, 0])?;
    a.edit([0, 1, 0], 3)?;
    assert_eq!(b.edit([0, 1, 0], 0)?.status, Status::Conflict);
    b.edit([0, 1, 0], 0)?;
    let old = Command::Edit {
        version: 2,
        cell: [0, 1, 1],
        block: 4,
    };
    let expected = b.submit(3, old)?.snapshot.clone();
    assert_eq!(expected.version, 3);
    assert_eq!(expected.materials["甲"], 31);
    assert_eq!(a.step([0; 3])?.status, Status::Rejected);
    drop(server);

    let server = Server::open(LOCAL, &dir.0)?;
    let a = Client::connect(server.addr(), "甲")?;
    let mut b = Client::connect(server.addr(), "乙")?;
    assert_eq!(a.latest().sequence, 3);
    assert_eq!(a.latest().snapshot, expected);
    assert_eq!(b.submit(3, old)?.status, Status::Duplicate);
    assert_eq!(b.latest().snapshot, expected);
    let after = b.edit([0, 1, 1], 0)?;
    assert_eq!(after.snapshot.version, 4);
    assert_eq!(after.snapshot.materials["乙"], 33);
    Ok(())
}

#[test]
fn an_unpublishable_snapshot_never_gets_acknowledged() -> io::Result<()> {
    let dir = Directory::new("write")?;
    let server = Server::open(LOCAL, &dir.0)?;
    let mut player = Client::connect(server.addr(), "alice")?;
    let before = player.latest().snapshot.clone();
    // A directory at the staging path makes replacement fail even as admin.
    let staging = dir.0.join("slot-room.tmp");
    fs::create_dir(&staging)?;
    assert!(player.edit([1, 0, 0], 1).is_err());
    assert!(server.wait().is_err());
    fs::remove_dir(staging)?;
    let server = Server::open(LOCAL, &dir.0)?;
    let mut player = Client::connect(server.addr(), "alice")?;
    assert_eq!(player.latest().sequence, 0);
    assert_eq!(player.latest().snapshot, before);
    assert_eq!(player.edit([1, 0, 0], 1)?.status, Status::Applied);
    Ok(())
}

#[test]
fn a_backup_cannot_silently_roll_back_an_acknowledged_action() -> io::Result<()> {
    let dir = Directory::new("corrupt")?;
    let server = Server::open(LOCAL, &dir.0)?;
    Client::connect(server.addr(), "alice")?.step([0, 1, 0])?;
    drop(server);
    let primary = dir.0.join("slot-room.sav");
    fs::write(&primary, b"broken")?;
    assert!(SaveStore::new(&dir.0).load("room")?.recovered);
    assert!(Server::open(LOCAL, &dir.0).is_err());
    assert_eq!(fs::read(primary)?, b"broken");
    Ok(())
}

#[test]
fn reject_a_valid_envelope_with_counterfeit_inventory() -> io::Result<()> {
    let dir = Directory::new("inventory")?;
    let store = SaveStore::new(&dir.0);
    drop(Server::open(LOCAL, &dir.0)?);
    store.save("room", 1, br#"{"snapshot":{"version":0,"players":{"a":[0,0,0]},"materials":{"a":33},"blocks":[]},"slots":{"a":{"sequence":0}}}"#)?;
    assert!(Server::open(LOCAL, &dir.0).is_err());
    Ok(())
}
