//! A small authoritative co-building server and a synchronous TCP client.
//! Names identify players in a trusted test group only. There is no authentication.
#![forbid(unsafe_code)]

mod room;
mod server;

pub use server::Server;

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};

pub const DEFAULT_ADDR: &str = "127.0.0.1:7341";
const PROTOCOL: u16 = 1;
const MAX_RESPONSE: u64 = 65_536;
pub type Cell = [i32; 3];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Step(Cell),
    Edit {
        version: u64,
        cell: Cell,
        block: u16,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Request {
    Join { protocol: u16, name: String },
    Sync,
    Act { sequence: u64, command: Command },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Synced,
    Applied,
    Rejected,
    Duplicate,
    OutOfOrder,
    Conflict,
}

// JSON object keys cannot be [x,y,z]. Use an ordered list of pairs on the wire.
mod cells {
    use super::{BTreeMap, Cell, Deserialize};
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        blocks: &BTreeMap<Cell, u16>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(blocks)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<Cell, u16>, D::Error> {
        Ok(Vec::<(Cell, u16)>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}

/// The voxel version changes on edits only. Positions and inventory include
/// disconnected players whose slots remain reserved until the room closes.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u64,
    pub players: BTreeMap<String, Cell>,
    pub materials: BTreeMap<String, u16>,
    #[serde(with = "cells")]
    pub blocks: BTreeMap<Cell, u16>,
}

impl Snapshot {
    pub fn block(&self, cell: Cell) -> u16 {
        self.blocks.get(&cell).copied().unwrap_or_default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub status: Status,
    /// Highest contiguous command number consumed for this player.
    pub sequence: u64,
    pub snapshot: Snapshot,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// One request at a time. Reconnect with the same name after transport failure.
pub struct Client {
    stream: Option<BufReader<TcpStream>>,
    latest: Report,
}

fn exchange(stream: &mut BufReader<TcpStream>, request: Request) -> io::Result<Report> {
    let mut bytes = serde_json::to_vec(&request)?;
    bytes.push(b'\n');
    stream.get_mut().write_all(&bytes)?;
    bytes.clear();
    stream.take(MAX_RESPONSE).read_until(b'\n', &mut bytes)?;
    if bytes.last() != Some(&b'\n') {
        return Err(invalid("incomplete or oversized response"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

impl Client {
    pub fn connect(addr: impl ToSocketAddrs, name: &str) -> io::Result<Self> {
        let tcp = TcpStream::connect(addr)?;
        let timeout = Some(Duration::from_secs(5));
        tcp.set_read_timeout(timeout)?;
        tcp.set_write_timeout(timeout)?;
        tcp.set_nodelay(true)?;
        let mut stream = BufReader::new(tcp);
        let latest = exchange(
            &mut stream,
            Request::Join {
                protocol: PROTOCOL,
                name: name.to_owned(),
            },
        )?;
        Ok(Self {
            stream: Some(stream),
            latest,
        })
    }

    pub fn latest(&self) -> &Report {
        &self.latest
    }

    fn request(&mut self, request: Request) -> io::Result<&Report> {
        // Keep a timed-out transport closed. A late response must never be
        // mistaken for the acknowledgement of a subsequent command.
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| invalid("reconnect required"))?;
        self.latest = exchange(&mut stream, request)?;
        self.stream = Some(stream);
        Ok(&self.latest)
    }

    pub fn sync(&mut self) -> io::Result<&Snapshot> {
        Ok(&self.request(Request::Sync)?.snapshot)
    }

    /// Send an explicitly numbered command, e.g. retry after a lost response.
    pub fn submit(&mut self, sequence: u64, command: Command) -> io::Result<&Report> {
        self.request(Request::Act { sequence, command })
    }

    pub fn step(&mut self, delta: Cell) -> io::Result<&Report> {
        self.submit(self.latest.sequence + 1, Command::Step(delta))
    }

    /// Zero removes a block. A stale edit returns Conflict and a fresh snapshot.
    pub fn edit(&mut self, cell: Cell, block: u16) -> io::Result<&Report> {
        let version = self.latest.snapshot.version;
        self.submit(
            self.latest.sequence + 1,
            Command::Edit {
                version,
                cell,
                block,
            },
        )
    }
}
