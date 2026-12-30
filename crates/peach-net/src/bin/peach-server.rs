#![forbid(unsafe_code)]

use peach_net::{DEFAULT_ADDR, Server};
use std::{env, io};

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let mut directory = None;
    let mut addr = None;
    let usage = || io::Error::other("peach-server [地址:端口] [--save 目录]");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--save" if directory.is_none() => directory = Some(args.next().ok_or_else(usage)?),
            value if !value.starts_with('-') && addr.is_none() => addr = Some(arg),
            _ => return Err(usage()),
        }
    }
    let addr = addr.as_deref().unwrap_or(DEFAULT_ADDR);
    let server = match directory {
        Some(path) => Server::open(addr, path)?,
        None => Server::bind(addr)?,
    };
    println!("PeachCore · 可信联调房间 {} · Ctrl+C 结束", server.addr());
    server.wait()
}
