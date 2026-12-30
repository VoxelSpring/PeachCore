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
