use peach_net::{Client, Command, Server, Status};
use std::{
    io::{self, Write},
    net::TcpStream,
};

#[test]
fn simultaneous_builders_converge_and_recover_lost_confirmation() -> io::Result<()> {
    let server = Server::bind("127.0.0.1:0")?;
    let mut a = Client::connect(server.addr(), "桃")?;
    let mut b = Client::connect(server.addr(), "溪")?;
    let cell = [2, 0, 0];
    assert_eq!(a.step([1, 0, 0])?.status, Status::Applied);
    assert_eq!(b.sync()?.players["桃"], [1, 0, 0]);
    let placement = Command::Edit {
        version: 0,
        cell,
        block: 7,
    };
    // Drop the acknowledgement before the caller records its outcome.
    a.submit(2, placement)?;
    drop(a);
    let mut a = Client::connect(server.addr(), "桃")?;
    assert_eq!(a.latest().sequence, 2);
    assert_eq!(a.submit(2, placement)?.status, Status::Duplicate);
    assert_eq!(a.latest().snapshot.materials["桃"], 31);
    assert_eq!(a.latest().snapshot.version, 1);
    assert_eq!(b.edit(cell, 9)?.status, Status::Conflict);
    assert_eq!(b.latest().snapshot.block(cell), 7);
    assert_eq!(b.latest().snapshot.materials["溪"], 32);

    // Both players have version 1. Exactly one can reclaim the same piece.
    let other = std::thread::spawn(move || {
        let status = b.edit(cell, 0)?.status;
        io::Result::Ok((b, status))
    });
    let first = a.edit(cell, 0)?.status;
    let (mut b, second) = other.join().unwrap()?;
    assert!(matches!(
        (first, second),
        (Status::Applied, Status::Conflict) | (Status::Conflict, Status::Applied)
    ));
    let view = a.sync()?;
    assert_eq!(view, b.sync()?);
    assert_eq!(view.version, 2);
    assert_eq!(view.block(cell), 0);
    assert_eq!(view.materials.values().sum::<u16>(), 64);
    Ok(())
}

#[test]
fn server_validates_actions_and_replaces_the_previous_connection() -> io::Result<()> {
    let server = Server::bind("127.0.0.1:0")?;
    let mut a = Client::connect(server.addr(), "A")?;
    let mut b = Client::connect(server.addr(), "B")?;
    assert_eq!(
        a.submit(2, Command::Step([1, 0, 0]))?.status,
        Status::OutOfOrder
    );
    assert_eq!(a.latest().sequence, 0);
    assert_eq!(a.step([i32::MIN; 3])?.status, Status::Rejected);
    assert_eq!(a.step([1, 1, 0])?.status, Status::Rejected);
    assert_eq!(a.edit([i32::MAX; 3], 1)?.status, Status::Rejected);
    assert_eq!(a.edit([5, 0, 0], 1)?.status, Status::Rejected);
    b.step([-1, 0, 0])?;
    assert_eq!(a.edit([-1, 0, 0], 1)?.status, Status::Rejected);
    assert_eq!(a.edit([1, 0, 0], 0)?.status, Status::Rejected);
    assert_eq!(a.edit([1, 0, 0], 1)?.status, Status::Applied);
    assert_eq!(a.step([1, 0, 0])?.status, Status::Rejected);
    let mut replacement = Client::connect(server.addr(), "A")?;
    assert!(a.step([0, 1, 0]).is_err());
    assert_eq!(replacement.sync()?.players["A"], [0; 3]);
    assert_eq!(replacement.latest().snapshot.version, 1);
    assert_eq!(replacement.step([0, 1, 0])?.sequence, 9);
    Ok(())
}

#[test]
fn stalled_and_invalid_streams_do_not_block_other_players() -> io::Result<()> {
    let server = Server::bind("127.0.0.1:0")?;
    let mut stalled = TcpStream::connect(server.addr())?;
    stalled.write_all(b"{")?;
    let mut invalid = TcpStream::connect(server.addr())?;
    invalid.write_all(&[b'x'; 1024])?;
    assert!(Client::connect(server.addr(), "  ").is_err());
    let mut player = Client::connect(server.addr(), "player")?;
    assert_eq!(player.sync()?.version, 0);
    drop(server);
    assert!(player.sync().is_err());
    Ok(())
}
