# 资源缓存与 OBJ 模型

[资源接口](src/assets.rs)用稳定的资源键查找文件。场景中的每个实例另有自己的标识，多盏桥灯可以共用同一份源文件。下面的示例假定已有 `content/props/lamp.obj`。

```rust
use peach_client::{Material, Model, assets::{AssetStore, import_obj}};

let mut meshes = AssetStore::new("content", |bytes| {
    import_obj(std::str::from_utf8(bytes)?, [180, 160, 120], Material::Brass)
})?;
let lamp = meshes.load("props/lamp", "props/lamp.obj")?;
let west = Model::new("taoxi/lamp/west", (*lamp).clone());
```

在创建设备前把 `west` 加入 `Game::models()` 返回的集合。其他资源可以用不同的解码函数建立各自的缓存。加载和重载同步执行，适合在初始化或后台任务中调用。

- 键使用小写 ASCII 字母、数字、下划线、连字符、句点和正斜杠。路径相对内容根目录，用正斜杠分隔。拒绝父级跳转、越出根目录的符号链接和超过 64 MiB 的文件。
- `load` 命中缓存时共享已有数据。同一键绑定新文件前先调用 `invalidate`。只读查询用 `get`。
- 修改文件后显式调用 `reload("props/lamp")`。若解码失败，错误包含资源键、文件名和解码诊断，缓存保留旧版本。成功后已持有的 `Arc` 仍指向旧快照。游戏决定何时替换场景实例，重载本身不会改写 GPU 缓冲区。

OBJ 使用米制、Y 轴向上、正面逆时针。导出三角形或凸四边形，可用正索引和相对负索引。位置和法线各三个分量，纹理坐标两个分量。缺法线时生成面法线，缺 UV 时使用零。每个面内属性必须一致，单个网格至多输出四百万个顶点。导入时合并对象和组，统一使用传入的颜色及材质，忽略平滑组和外部 MTL。凹多边形和更大的面需预先三角化。
