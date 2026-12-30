use crate::{invalid, room::Room};
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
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
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let task = thread::Builder::new()
            .name("peach-room".into())
            .spawn(move || {
                let mut room = Room::default();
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
                    peers.retain_mut(|peer| match peer.poll(&mut room) {
                        Ok(()) => true,
                        Err(e) => matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ),
                    });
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

    fn poll(&mut self, room: &mut Room) -> io::Result<()> {
        let timeout = if self.name.is_some() { 300 } else { 5 };
        if self.last_frame.elapsed() >= Duration::from_secs(timeout) {
            return Err(invalid("idle timeout"));
        }
        if self.sent == self.outgoing.len() {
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
                return Ok(());
            }
            let request = serde_json::from_slice(data)?;
            let reply = room.handle(self.id, &mut self.name, request)?;
            self.received = 0;
            self.last_frame = Instant::now();
            self.sent = 0;
            self.outgoing.clear();
            serde_json::to_writer(&mut self.outgoing, &reply)?;
            self.outgoing.push(b'\n');
        }
        let n = self.socket.write(&self.outgoing[self.sent..])?;
        if n == 0 {
            return Err(invalid("peer closed"));
        }
        self.sent += n;
        Ok(())
    }
}
