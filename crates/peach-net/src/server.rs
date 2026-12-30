use crate::{
    invalid,
    room::{Room, Storage},
};
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Starts a single nonblocking room loop. Dropping the handle stops and joins it.
pub struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    task: Option<JoinHandle<io::Result<()>>>,
}

impl Server {
    pub fn bind(addr: impl ToSocketAddrs) -> io::Result<Self> {
        Self::start(TcpListener::bind(addr)?, Room::default(), None)
    }

    /// Exclusively open a persistent room. No changed state is returned to
    /// any peer until its snapshot has been published by the save store.
    pub fn open(addr: impl ToSocketAddrs, directory: impl AsRef<Path>) -> io::Result<Self> {
        let listener = TcpListener::bind(addr)?;
        let (storage, room) = Storage::open(directory.as_ref())?;
        Self::start(listener, room, Some(storage))
    }

    fn start(listener: TcpListener, mut room: Room, storage: Option<Storage>) -> io::Result<Self> {
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let task = thread::Builder::new()
            .name("peach-room".into())
            .spawn(move || {
                let mut peers = Vec::new();
                let mut id = 0;
                while !stopping.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            if peers.len() < 64 && socket.set_nonblocking(true).is_ok() {
                                id += 1;
                                peers.push(Peer::new(socket, id));
                            }
                        }
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::WouldBlock
                                    | io::ErrorKind::Interrupted
                                    | io::ErrorKind::ConnectionReset
                                    | io::ErrorKind::ConnectionAborted
                            ) => {}
                        Err(e) => return Err(e),
                    }
                    // Service each peer at most once per turn. A slow receiver,
                    // invalid frame, or half-written request affects only its peer.
                    for i in (0..peers.len()).rev() {
                        let peer = &mut peers[i];
                        if peer.sent == peer.outgoing.len() {
                            match peer.receive(&mut room) {
                                Ok(Some((reply, changed))) => {
                                    // Propagate storage failures out of the room loop. Even
                                    // if a rename occurred before the error, no peer can
                                    // observe or overwrite that state until a fresh open.
                                    if changed && let Some(disk) = &storage {
                                        disk.save(&room)?;
                                    }
                                    peer.prepare(&reply)?;
                                }
                                Ok(None) => continue,
                                Err(e) if temporary(&e) => continue,
                                Err(_) => {
                                    peers.swap_remove(i);
                                    continue;
                                }
                            }
                        }
                        if let Err(e) = peer.send()
                            && !temporary(&e)
                        {
                            peers.swap_remove(i);
                        }
                    }
                    thread::park_timeout(Duration::from_millis(2));
                }
                Ok(())
            })?;
        Ok(Self {
            addr,
            stop,
            task: Some(task),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Wait for a standalone server to exit and surface listener errors.
    pub fn wait(mut self) -> io::Result<()> {
        self.task
            .take()
            .expect("server running")
            .join()
            .map_err(|_| io::Error::other("room thread panicked"))?
    }
}

fn temporary(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            self.stop.store(true, Ordering::Relaxed);
            task.thread().unpark();
            let _ = task.join();
        }
    }
}

struct Peer {
    socket: TcpStream,
    id: u64,
    name: Option<String>,
    last_frame: Instant,
    incoming: [u8; 1024],
    received: usize,
    outgoing: Vec<u8>,
    sent: usize,
}

impl Peer {
    fn new(socket: TcpStream, id: u64) -> Self {
        Self {
            socket,
            id,
            name: None,
            last_frame: Instant::now(),
            incoming: [0; 1024],
            received: 0,
            outgoing: Vec::new(),
            sent: 0,
        }
    }

    fn receive(&mut self, room: &mut Room) -> io::Result<Option<(crate::Report, bool)>> {
        let timeout = if self.name.is_some() { 300 } else { 5 };
        if self.last_frame.elapsed() >= Duration::from_secs(timeout) {
            return Err(invalid("idle timeout"));
        }
        let n = self.socket.read(&mut self.incoming[self.received..])?;
        if n == 0 {
            return Err(invalid("request ended early"));
        }
        self.received += n;
        let data = &self.incoming[..self.received];
        if data.last() != Some(&b'\n') {
            if data.len() == self.incoming.len() {
                return Err(invalid("request too long"));
            }
            return Ok(None);
        }
        let request = serde_json::from_slice(data)?;
        self.received = 0;
        self.last_frame = Instant::now();
        room.handle(self.id, &mut self.name, request).map(Some)
    }

    fn prepare(&mut self, reply: &crate::Report) -> io::Result<()> {
        self.sent = 0;
        self.outgoing.clear();
        serde_json::to_writer(&mut self.outgoing, reply)?;
        self.outgoing.push(b'\n');
        Ok(())
    }

    fn send(&mut self) -> io::Result<()> {
        if self.last_frame.elapsed() >= Duration::from_secs(5) {
            return Err(invalid("response timeout"));
        }
        let n = self.socket.write(&self.outgoing[self.sent..])?;
        if n == 0 {
            return Err(invalid("peer closed"));
        }
        self.sent += n;
        Ok(())
    }
}
