#![forbid(unsafe_code)]

use peach_net::{DEFAULT_ADDR, Server};
use std::{env, io};

fn main() -> io::Result<()> {
    let addr = env::args().nth(1).unwrap_or_else(|| DEFAULT_ADDR.into());
    let server = Server::bind(addr)?;
    println!("PeachCore · 可信联调房间 {} · Ctrl+C 结束", server.addr());
    server.wait()
}
