# 当前接口与编辑器上手

PeachCore 提供五个 Rust 引擎库，以及编辑器的原生校验和预览工具。所有命令均作用于编辑器数据；预览是引擎验证工具，不是具体游戏。独立网络库 PeachNet 的接口与接入状态见[网络通信](network.md)。

## 编辑器流程

打开 tools/editor/index.html，绘制场景并导出 JSON。Windows 发布包中编辑器入口位于根目录 index.html，场景夹带的材质包可离线携带。

```powershell
.\peach.exe check demo.json
.\peach.exe preview demo.json
.\peach.exe preview demo.json --resume
.\peach.exe save verify demo.json
.\peach.exe save export demo.json edited.json
```

预览中 WASD 移动，空格跳跃，鼠标左键拆除、右键放置，Q 切换方块材料，F 保存，R 返回出生点。Tab 释放鼠标并选择控件，Enter 激活。外观按钮切换材质包；Esc 打开设置。存档在场景相邻的同名 .saves 目录，原 JSON 不会被预览覆盖。

## 原生工具

| 命令 | 用途 |
| --- | --- |
| describe | 当前构建提交、数据格式和命令 |
| check scene.json 或 model.obj | 校验编辑器场景或 OBJ 网格 |
| preview scene.json | 使用引擎预览场景；支持 --resume 与 --pack |
| pack list / check / export | 查询、校验和导出材质包 |
| save verify / export | 检查预览存档、导出已保存场景 |
| capture directory | 生成编辑器预览与引擎画面回归数据 |
| benchmark scene.json [frames] | 1280×720 离屏基准，16 至 600 帧，默认 120 帧；含同步回读成本 |
| world-benchmark new-directory [chunks] | 新目录中验证后台生成、网格、修改、分页重访与重开；默认 4096 块区块，即 16,777,216 个真实方块 |

命令输出 JSON，失败时退出码为 2。peach.exe 保留原文件名便于使用，旧版 play 命令统一改为 preview。旧独立游戏、联机演示、脚本批次、回放样例和项目模板命令已移除；独立 PeachNet 网络库仍单独维护。

## Rust 引擎

宿主生命周期由 [Game trait](../crates/peach-client/src/lib.rs) 定义。`Game` 是现有公共接口名称，编辑器原生预览也实现此接口，不表示本项目交付一个游戏。实现 scenery、tick、camera 和 reset_view 后调用 peach_client::run，宿主负责窗口、输入、60 Hz 调度和渲染。models、dynamic、lights、widgets、material_pack、sounds 等方法按需提供。geometry_revision 用于几何拓扑更新，材质包和动态变换有独立更新路径。

渲染默认以 `FrameRate::Fps120` 调度，设置菜单可切换 `Fps60`，选择保存在设备设置中。宿主使用独立的渲染截止时间，相机与着色器时间在两次 tick 之间插值；移动、碰撞和声音仍由 60 Hz 的 tick 推进。暂停、失焦和最小化时停止连续重绘。显示器同步与 GPU 性能可能限制实际帧率。`Offscreen::frame_at` 可指定插值后的着色器时间做画面检查，原 `frame` 接口继续使用 `Game::time()`。

平台挂起时，宿主先调用 `Game::suspend()`，再释放显示资源并清空输入。该回调默认为空，应用可覆盖它，同步保存世界和界面状态；Android 后台进程可能直接被系统终止，不能只依赖析构函数保存。保存失败的反馈和重试由应用负责。

自定义 `Widget` 支持 `WidgetIcon::Cube` 三面图标、独立 `detail` 文本、`selected` 选中边框和 `muted` 弱化状态；弱化不会禁用点击或焦点。`Game::pointer_ui()` 返回 true 时由界面接管指针，宿主释放视角捕获，隐藏准星与世界触屏按钮，保留控件和键盘操作；关闭界面后的首次点击只恢复视角捕获。离屏检查时可用 `Hud::pointer_ui` 显示同一界面状态。详见 [UI 接口](../crates/peach-client/UI.md)。

`MeshPart::new(String, Mesh)` 创建有稳定键的独立网格片段，通过 `Game::mesh_parts()` 提供给渲染器。同键新片段只替换自身的顶点和索引缓冲，列表移除会释放对应缓冲，平移或显隐只更新实例数据。片段内容通过只读接口访问，克隆共享网格数据；此路径不需要递增 `geometry_revision`。旧 `Model` 接口及其拓扑更新规则继续保留。`RenderStats` 增加 `part_uploads`、`part_bytes`、`part_count`。

预览按 F8 在窗口标题中显示每秒统计的呈现调用帧率、p95 帧间隔、驻留片段数和累计上传量。该统计包含窗口调度和同步等待，不代表显示器扫描输出或独立 GPU 耗时。`benchmark` 输出适配器名称、墙钟 p50/p95、可用时的 GPU 时间、实际拆建次数、区块重建耗时和上传量；它使用离屏同步回读，不能直接当作窗口帧率。

| 模块 | 接口入口 | 说明 |
| --- | --- | --- |
| 时间、输入、空间 | [peach-core](../crates/peach-core/src/lib.rs) | Clock、Tick、Action、Input、Camera、Ray、Hit |
| 角色、刚体、寻路 | [character](../crates/peach-core/src/character.rs)、[physics](../crates/peach-core/src/physics.rs)、[navigation](../crates/peach-core/src/navigation.rs) | 通用运动和查询，独立于场景编辑器 |
| 渲染、模型、控件 | [peach-client](../crates/peach-client/src/lib.rs) | Mesh、Model、Cuboid、PointLight、Offscreen、RenderStats |
| 资源与动画 | [资源](../crates/peach-client/ASSETS.md)、[动画](../crates/peach-client/ANIMATION.md)、[UI](../crates/peach-client/UI.md) | OBJ、缓存重载、CPU 蒙皮和自定义控件 |
| 体素 | [peach-voxel](../crates/peach-voxel/README.md) | 格子、区块、编辑、网格、流送和存储 |
| 音频 | [peach-audio](../crates/peach-audio/README.md) | 音效、WAV、混音和输出 |
| 存档 | [peach-save](../crates/peach-save/README.md) | 版本、原子写入、备份和迁移 |

当前支持范围和结构见[架构](architecture.md)，贴图协议见[材质包](material-packs.md)。Rust 只在云端编译与验证。

## 区块绘制与缓冲复用

`MeshPart` 按本地网格包围盒和平移，在相机不透明深度、近阴影、远阴影、颜色四个通道各自进行保守视锥测试。镜头外的投影体仍按阴影视锥判断；相机转动无需修改网格版本。含 Petal 材质的片段因着色器位移保留绘制，避免以静态包围盒错误剔除。此筛选仅适用于 MeshPart，现有 Model 和 Cuboid 路径保持原有绘制方式。

同键网格更新时，顶点和索引缓冲容量足够便直接重写；只有不足的缓冲才扩容，缩小后保留容量，绘制使用新索引数量。平移和显隐只更新实例缓冲，移除片段释放其缓冲。容量按二次幂增长并受设备限制约束；缩小后可能继续保留此前的峰值容量。

`RenderStats::part_buffer_allocations` 累计片段顶点、索引和实例缓冲的新建次数；`part_buffer_reuses` 累计复用现有顶点或索引缓冲的写入次数。`part_draws` 和 `part_culled` 为最近一帧四个通道的绘制与剔除数量，顺序为不透明深度、近阴影、远阴影、颜色；缓存或跳过的阴影通道为零，隐藏片段不计入。帧报告与 benchmark JSON 同步提供这些字段。计数减少不等于已测出硬件帧率提升。

## 世界容量与流送

网格片段可设置 `MeshPart::texture_axis`，使用 `TextureAxis::Y`（默认）、`X` 或 `Z` 指定材质包的纵向投影轴。顶、底贴图与侧面纹理共同转向，照明仍使用原世界法线；此属性不改变网格、包围盒、碰撞或旧式程序材质的 UV。改变方向只写实例缓冲，无需重传网格。不同方向的区域由宿主分为独立片段，默认片段和 Model 的投影保持兼容。

完整方向使用 `MeshPart::texture_orientation = Some(TextureOrientation::new(face, quarter_turns)?)`。`TextureFace` 的 Up/Down/Right/Left/Forward/Back 对应 +Y/-Y/+X/-X/+Z/-Z，绕该轴的 0..3 个四分之一圈共 24 种无镜像旋转。设置后覆盖 `texture_axis`，设回 `None` 恢复旧三轴规则。`index`/`from_index` 提供稳定的 0..23 编码，`axes` 返回局部 XYZ 在世界中的正交基。变更方向只更新实例，不旋转几何、光照法线或碰撞；非立方体形状的旋转由宿主同步其网格与碰撞。云端用非对称三面贴图与 CPU 旋转的逐纹素网格，从两个相反视角核对全部 24 种旋转及设备重建。

`peach.scene/1` 是有限的创作文档：最多 1,048,576 个方块、8192 个非空 16³ 区块、64 MiB JSON，XZ 各为 1..4096，Y 为 0..255。旧文档兼容。编辑器按可见范围和绘制预算显示，大场景的原生预览后台构建网格，附近最多保留 96 个区块片段；完整有限文档仍在内存中。

引擎分页世界使用 `peach_voxel::VoxelRuntime`，世界总量不受上述文档限额约束。格子坐标为有符号 i32，`RuntimeConfig` 分别控制驻留区块、未消费的命令和每次发布的网格数。默认 128/64/2。`set_interest` 替换关注区块集合，`try_edit`、`flush`、`shutdown` 返回请求号；通过 `poll` 接收结果、错误、网格与卸载列表。未知页查询返回 `None`，已驻留空气为 `Some(0)`。生成、I/O 和网格在工作线程执行。

队列满时返回 `WouldBlock`；消费完成通知后重试。磁盘加载或卸载失败后，修复问题并调用 `retry`；保存失败可重试 `flush` 或 `shutdown`。只在收到匹配请求号的 `Shutdown` 后认定保存完成；此时目录写锁已释放。`RuntimeStats` 提供驻留和队列的真实历史峰值。详细约定见[体素库](../crates/peach-voxel/README.md)。

`world-benchmark` 的可选区块数为 1..262144；262144 个实心区块对应 1,073,741,824 个方块，此参数是基准的工作量保护限制。默认云端验收工作量为 4096 区块，1,677 万方块，驻留预算仅 9 区块。它不验证十亿方块的实际完成时间，也不表示同时渲染全部地形。总量仍受坐标、磁盘、文件系统与运行时间限制；远坐标的渲染精度须由宿主另行处理。
