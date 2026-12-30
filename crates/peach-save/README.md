# peach-save · 游戏存档

在游戏自己的可写目录里保存小型完整快照。每个槽保存当前数据和上一次有效数据。游戏负责定义字节的含义，例如把玩家状态、库存和同一步的体素世界一起编码。这个库只处理二进制封装、版本、校验和落盘。

```rust
use peach_save::SaveStore;

fn example() -> std::io::Result<()> {
    let store = SaveStore::new("saves");
    let sequence = store.save("island_1", 1, &[3, 9])?;
    let snapshot = store.load("island_1")?;
    assert_eq!(snapshot.sequence, sequence);
    assert_eq!(snapshot.data, [3, 9]);
    assert!(!snapshot.recovered);
    Ok(())
}
```

- `slots()` 按名称列出主档和备用档，即使文件已损坏也可发现。槽名为 1 至 64 个 ASCII 字母、数字、短划线和下划线，统一转换为小写。每个槽的应用版本从 1 开始，单份数据最多 64 MiB。
- `load()` 检查长度、版本和校验值。主档丢失、截断或校验失败时尝试上一份，`recovered` 为真时应提示玩家实际恢复的序号。容器版本不受支持、无权限等错误直接返回。两个文件都不存在才可把 `NotFound` 视为新游戏。损坏且没有可恢复副本时拒绝覆盖。
- `load_as(slot, target, upgrade)` 每次把当前版本和数据传给回调，要求返回下一版字节。升级只在内存进行，回调失败不改原档。应用确认内容合法后再显式保存。拒绝降级读取和降级覆盖。

例如旧版背包只有两个格子，新版在末尾增加一个默认空格。

```rust
let next = store.load_as("island_1", 2, |version, data| {
    if version != 1 || data.len() != 2 {
        return Err(std::io::Error::other("无法识别旧背包"));
    }
    let mut inventory = data.to_vec();
    inventory.push(0);
    Ok(inventory)
})?;
store.save("island_1", next.version, &next.data)?;
```

## 文件和失败处理

格式 1 使用小端整数。依次存放 7 字节标识 `PEACHSV`、容器格式 `u8`、游戏版本 `u32`、序号 `u64`、数据长度 `u32`、游戏数据，以及覆盖前面所有字节的 CRC-32/ISO-HDLC `u32`。校验用于发现意外损坏，读取外部数据仍需检查应用字段。

写入时按槽持有系统文件锁，锁文件可保留。先把新快照写到同一目录的临时文件并刷盘，再把已验证的旧主档发布为 `.bak`，最后通过同目录重命名替换 `.sav`。主档损坏时保留已有的有效备用档。读档忽略所有暂存文件。Unix 额外同步目录，断电时的目录持久性取决于平台和文件系统。写入失败后保留内存状态并重新读档核对实际序号。

序号沿有效快照递增，恢复到旧副本后可能复用损坏档的序号。多个写入者会依次发布整份快照，应用仍需自行协调游戏状态以避免旧内容覆盖新内容。读写为同步操作，建议在后台持有不可变快照执行。目录应由游戏独占，适用于支持文件锁及同目录原子替换的本地文件系统。
