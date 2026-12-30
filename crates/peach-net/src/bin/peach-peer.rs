#![forbid(unsafe_code)]

use peach_net::{Cell, Client, DEFAULT_ADDR};
use std::{
    env,
    io::{self, BufRead},
};

fn cell(x: &str, y: &str, z: &str) -> io::Result<Cell> {
    let number = |n: &str| n.parse().map_err(|_| io::Error::other("坐标需要整数"));
    Ok([number(x)?, number(y)?, number(z)?])
}

fn show(client: &Client) -> io::Result<()> {
    println!("{}", serde_json::to_string(client.latest())?);
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let name = args
        .next()
        .ok_or_else(|| io::Error::other("peach-peer 玩家名 [地址:端口]"))?;
    let addr = args.next().unwrap_or_else(|| DEFAULT_ADDR.into());
    let mut client = Client::connect(&addr, &name)?;
    eprintln!("sync | step dx dy dz | edit x y z block | reconnect | quit");
    show(&client)?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            [] => continue,
            ["quit"] => break,
            ["reconnect"] => client = Client::connect(&addr, &name)?,
            ["sync"] => {
                client.sync()?;
            }
            ["step", x, y, z] => {
                client.step(cell(x, y, z)?)?;
            }
            ["edit", x, y, z, value] => {
                let block = value
                    .parse()
                    .map_err(|_| io::Error::other("方块编号范围为 0 到 65535"))?;
                client.edit(cell(x, y, z)?, block)?;
            }
            _ => {
                eprintln!("未知命令或参数错误");
                continue;
            }
        }
        show(&client)?;
    }
    Ok(())
}
