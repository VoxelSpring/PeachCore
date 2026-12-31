# peach-voxel · 体素存档与流送

格子坐标和区块坐标都使用 `IVec3`。每轴按 16 欧几里得整除，格子 `(-1,0,0)` 属于区块 `(-1,0,0)`。材质号为 `u16`，0 代表空气。游戏应在不同版本之间保留编号含义或迁移数据。

## 整体存档

小地图使用 `VoxelWorld`。提交一批编辑后调用 `world.to_bytes()`，将返回的字节连同游戏状态交给存档层。读取时用 `VoxelWorld::from_bytes(&data)?` 构建新世界，成功后再替换当前状态。加载时丢弃上个世界的待提交操作。

`PEACHVX1` 包含八字节标识、世界修订号（小端 u64）、按有符号坐标排序的非空区块和 FNV-1a 32 位校验值。每块包含三个小端 i32 坐标及 4096 个小端 u16 格子，X 变化最快。校验用于检测误写。读取结果保留原世界版本。

`world.chunk_keys()` 遍历非空区块，`world.mesh_chunk(key).faces` 可直接逐面交给客户端的 `Mesh::quad`。顶点使用区块内局部坐标，模型平移为区块坐标乘 16。相邻实心格共用的内部面会被剔除。地图边界变化时需一起更新相邻区块。

## 按需流送

大地图按目录管理，调用方选择驻留范围和调度策略。磁盘操作同步执行，每个目录只允许一个写入者。

```rust
use glam::IVec3;
use peach_voxel::VoxelStream;

fn edit(directory: &std::path::Path) -> std::io::Result<()> {
    let mut map = VoxelStream::open(directory)?;
    let key = IVec3::ZERO;
    map.load_with(key, |cell| u16::from(cell.y == 0))?;
    map.set(IVec3::ZERO, 0)?;
    let mesh = map.mesh_job(key).unwrap().build();
    if map.mesh_is_current(&mesh) {
        println!("{} faces", mesh.faces.len());
    }
    map.unload(key)?;
    map.flush()
}
```

- `load` 默认生成空气。`load_with` 只在磁盘页不存在时调用生成器，传入全局格子坐标。对同一世界使用同样的种子和生成规则。损坏的页会返回错误。
- `get` 返回 `None` 表示尚未驻留，只有 `Some(0)` 代表空气。未驻留格子不能编辑。
- `mesh_job` 获取区块及相邻六块的快照，`build` 可以放到后台线程。上传前用 `mesh_is_current` 复核，邻区的载入、修改、卸载也能使旧结果失效。
- `unload` 保存修改后才释放区块。写入失败时数据仍驻留，可在解决错误后重试。退出前必须显式调用 `flush` 并检查结果。每一页单独写入和替换，多页变更没有跨文件原子性。
- 页文件 `PEACHPG1` 带区块坐标和校验值。挖空后仍保存全空气页，重返该区时不会重新生成地形。未修改的生成区块卸载时直接丢弃。

## 后台分页世界

`VoxelRuntime` 将上述同步存储、生成与网格放在一个工作线程上，适合宿主每帧驱动。世界不维护一个需要整体载入的总方块列表，不设置百万方块总量限制。格子坐标覆盖有符号 i32；总量受坐标、磁盘和文件系统资源约束。远坐标渲染的浮点精度仍由宿主处理。

```rust
use glam::IVec3;
use peach_voxel::{RuntimeConfig, VoxelRuntime};

# fn open(directory: &std::path::Path) -> std::io::Result<()> {
let mut world = VoxelRuntime::open(directory, RuntimeConfig {
    max_resident: 128,
    max_pending: 64,
    max_meshes_per_poll: 2,
}, |cell| u16::from(cell.y == 0))?;
world.set_interest([IVec3::ZERO, IVec3::X])?;
// 在宿主循环中消费批次；首次打开目录也可能通过 errors 报错。
let batch = world.poll();
for error in batch.errors { eprintln!("{}", error.message); }
// batch.meshes 为新网格，batch.removed 为应释放的网格键。
// 退出时提交 shutdown，并继续 poll 到收到对应请求的 Shutdown。
# Ok(())
# }
```

| 接口 | 约定 |
| --- | --- |
| `set_interest(keys)` | 替换整个关注集合，去重并校验区块地址；超驻留预算时不改旧集合。快速移动合并为最新集合。集合包含空气页，不额外预取未计入预算的邻区。 |
| `poll()` | 不等待磁盘或网格，互斥锁暂时繁忙时返回上次统计。每次最多发布配置数量的网格及配套格子快照；进入新关注集合前的结果、过期编辑和边界邻区结果会被丢弃。 |
| `get(cell)` | 返回已发布快照；未加载为 `None`，已知空气为 `Some(0)`。编辑执行完成至新快照发布前仍可读到旧值。 |
| `cells_in_chunk` / `resident_keys` / `raycast` | 查询已发布的驻留快照。射线只命中已知方块，不代表未知页为空气；宿主应根据加载状态决定是否允许移动和交互。 |
| `try_edit(cell, block)` | 只接受已发布且仍受关注的页。返回请求号仅表示入队，通过 `RuntimeCompletion::Edited` 或对应 `RuntimeError` 确认执行；同一批快照发布可能晚于完成通知。 |
| `flush()` | 按序保存此前接受的修改，收到匹配 `Flushed` 才确认落盘。无需等全部地形网格构建完。 |
| `shutdown()` | 停止接受新命令并保存，收到匹配 `Shutdown` 后目录写锁已释放，可立即重开。失败会报告错误并重新允许提交，可修复后重试。 |
| `retry()` | 修复页面读写错误后，唤醒暂停的加载或淘汰任务。单纯轮询不反复读取坏页。 |
| `stats()` | 统计驻留数、未消费的命令/网格、加载/卸载/构建/丢弃次数和状态。`resident_peak`、`pending_commands_peak`、`pending_meshes_peak` 在变动处记录，包含两次轮询之间的峰值。 |

命令额度覆盖直到主线程消费完成或错误通知为止的全部请求，包括已完成但尚未消费的请求。满额返回 `WouldBlock`，调用者应消费后重试，不能丢弃未提交的编辑。默认最多 128 个驻留区块、64 个未消费命令、每次发布 2 个网格，配置范围分别为 1..4096、1..65536、1..驻留预算。格子缓冲、网格、主线程快照和分配器均占内存，区块数乘 8192 只描述一份格子缓冲，不能当成进程内存。

生成器只负责缺失页，必须在重访与重开时保持种子和规则一致；这些参数由宿主保存，不隐式写入页文件。目录开启、生成、读写和网格失败均应检查 `RuntimeBatch::errors`。`Drop` 仅请求尽力后台保存，不阻塞帧，也不保证成功，必须走显式关闭确认。页文件沿用 `PEACHPG1`，旧 `VoxelStream` 和整体存档格式保持兼容。

## 容量验收

云端 `peach world-benchmark 新目录` 默认实际生成 4096 个实心 16³ 区块，共 16,777,216 个方块。每个区块修改一格，卸载后反向重访，再关闭重开逐格复核，并确认已保存页面没有再次生成。全过程最多驻留 9 区块、16 个命令、每次交付 2 个网格；报告保存在 `world-verification.json`。这是 CPU 生成、存储与网格工作量，未测量同时渲染这些方块的帧率。

可选参数指定实际区块数，例如 `peach world-benchmark 新目录 262144` 对应 1,073,741,824 个实心方块，需要更多磁盘和运行时间。基准允许 1..262144 区块，不表示引擎总量上限或十亿方块已通过默认验收；常规云端验收使用 4096 区块。单个编辑器 `peach.scene/1` 仍保留独立的百万方块文档保护限额。
