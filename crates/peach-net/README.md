# 桃核多人建造联调

`peach-server` 启动一个不依赖窗口、GPU 或样例游戏的权威房间。默认只监听本机 `127.0.0.1:7341`。传入明确的局域网地址可在可信测试组内联调。TCP 使用明文，玩家名用作重连标识，同名的新连接会取代原连接。**不要把此端口暴露在公网。**

## 三个终端体验一次争用

在 Windows 预览包内打开三个 PowerShell 终端，依次启动以下程序。服务器用 Ctrl+C 结束，客户端输入 `quit` 退出。

| 终端 | 启动命令 |
| --- | --- |
| 服务器 | `.\peach-server.exe` |
| 甲 | `.\peach-peer.exe alice` |
| 乙 | `.\peach-peer.exe bob` |

两个客户端启动后，在各自终端按顺序执行下列命令。每次的标准输出都是一行 JSON。

| 步骤 | 命令 | 可核对的结果 |
| --- | --- | --- |
| 甲移动 | `step 1 0 0` | 甲的位置变为 `[1,0,0]`，方块版本仍为 0 |
| 甲放置 | `edit 2 0 0 7` | 版本变为 1，甲剩余 31 份材料 |
| 乙持旧版本放置 | `edit 2 0 0 9` | 返回 `conflict`，7 号方块保留，乙仍有 32 份材料 |
| 乙拆除 | `edit 2 0 0 0` | 版本变为 2，乙获得 1 份材料 |
| 甲重连 | `reconnect` | 甲的位置和已确认序号保持，读回最新世界 |
| 乙同步 | `sync` | 双方的 `snapshot` 一致 |

也可用 `peach-server 地址:端口` 和 `peach-peer 玩家名 地址:端口` 指定同一地址。客户端接受管道输入。

## Rust 接入

```rust
use peach_net::{Client, Command, Server, Status};

fn main() -> std::io::Result<()> {
    let room = Server::bind("127.0.0.1:0")?;
    let mut a = Client::connect(room.addr(), "alice")?;
    let mut b = Client::connect(room.addr(), "bob")?;
    let action = Command::Edit { version: 0, cell: [2, 0, 0], block: 7 };
    assert_eq!(a.submit(1, action)?.status, Status::Applied);
    assert_eq!(a.submit(1, action)?.status, Status::Duplicate);
    assert_eq!(b.sync()?.block([2, 0, 0]), 7);
    Ok(())
}
```

- `Client::step` 和 `edit` 按最近回复自动编号，`sync` 只拉取快照。同步调用会等待 TCP 回复，窗口游戏可放在单独的网络线程上。
- 收到拒绝或版本冲突时，检查返回的世界再决定下一次操作。遇到连接中断，按原名重连，使用 `submit` 重发同一个序号和原命令。重复序号返回 `duplicate`，跳号返回 `out_of_order`，两者都不产生新结算。已裁决的拒绝和冲突也会消耗一个序号。
- 可参照 [真实 TCP 测试](tests/room.rs) 接入房间。`Server::bind` 启动独立线程，释放句柄会关停房间。外部进程模式由 `peach-server` 持有该句柄。

## 范围和限制

每个房间最多保留 32 个玩家名，每人起始 32 份通用材料。玩家从原点出发，可以同格，每次沿一根轴移动一格，不能穿越方块。可编辑半径为 4 格，原点与玩家所在格受保护。非零编号只可放在空气格，零代表拆除已有方块。坐标每轴限制在 −512 到 512。玩家离线保留位置与材料，服务器进程退出后房间清空。

协议版本 1 使用逐行 JSON，每个连接一次发送一条命令并等待完整回复。每条请求含换行最多 1024 字节，回复包含该玩家确认序号和完整快照。登录超时 5 秒，已登录空闲超时 5 分钟。此版适用于小规模格子建造联调，尚无连续角色预测、FPS 伤害裁决、差量推送或持久房间。
