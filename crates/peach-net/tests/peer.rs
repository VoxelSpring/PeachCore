use peach_net::{Client, Report, Server, Status};
use std::{
    io::{self, Write},
    process::{Command, Stdio},
};

#[test]
fn peer_cli_accepts_piped_commands_and_prints_one_snapshot_per_reply() -> io::Result<()> {
    let server = Server::bind("127.0.0.1:0")?;
    let mut observer = Client::connect(server.addr(), "observer")?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_peach-peer"))
        .arg("builder")
        .arg(server.addr().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"step 1 0 0\nedit 2 0 0 7\nreconnect\nsync\nquit\n")?;
    let result = child.wait_with_output()?;
    assert!(result.status.success());
    let reports = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(serde_json::from_str::<Report>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(reports.len(), 5);
    assert_eq!(reports[2].status, Status::Applied);
    assert_eq!(reports[3].sequence, 2);
    assert_eq!(reports[3].snapshot.block([2, 0, 0]), 7);
    assert_eq!(&reports[4].snapshot, observer.sync()?);
    Ok(())
}
