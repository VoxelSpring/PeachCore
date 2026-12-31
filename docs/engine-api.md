# 桃核开发接口和上手指南

从 Windows 云构建的 `PeachCore-Sprout-windows-x64` 预览包开始。解压后在该目录运行以下 PowerShell 命令。运行 `.\peach.exe describe` 可查看构建提交和可用命令。版本仍在演进，创建独立项目时工具会固定引擎提交。项目许可见 [LICENSE](../LICENSE)。

## 从编辑器到可玩的地图

现在可在编辑器选择桃溪原色、水墨山色或糖果积木材质包，也可导入自定义包。导出的关卡及游戏存档包含完整贴图。命令行可用 `peach play editor/demo.json --pack candy`，或以 `peach pack export classic my-pack.json` 为起点制作新包。格式和 Rust 接入见[材质包指南](material-packs.md)。

![离线关卡编辑器与桃溪渡口示例](../tools/editor/preview.png)

双击 `editor/index.html`，选一格，切换材质，再导出 JSON。编辑器默认打开与 `editor/demo.json` 相同的桃溪渡口。以下命令使用随包样例，也可以换成导出的路径。

~~~powershell
.\peach.exe check editor/demo.json
.\peach.exe play editor/demo.json
~~~

点进游戏窗口，用 WASD 移动、空格跳跃。左键拆除，右键在最近方块的相邻面或地面放置。Q 切换材料，R 回到出生点，F 保存。按 Tab 释放鼠标以操作控件。关闭窗口不会自动保存。世界快照写入地图同级的 `demo.json.saves` 目录，记录场景和出生点。继续游戏从出生点开始。水面方块同样参与碰撞。

~~~powershell
.\peach.exe save verify editor/demo.json
.\peach.exe play editor/demo.json --resume
.\peach.exe save export editor/demo.json edited.json
~~~

将新文件 `edited.json` 导回编辑器即可继续修改。导出目标必须是新文件。使用 `--resume` 时加载上次存档，省略时重新载入原始地图。单机读档会尝试上一份完整备份，`save verify` 的 `recovered` 表示是否发生回退。

## 创建项目和接入脚本

~~~powershell
.\peach.exe new fps MyRange
.\peach.exe new sandbox MyWorld
~~~

两个目录都可以独立构建和测试。FPS 项目中编辑 `content/hall.rs` 和 `rules/src/training.rs`。沙盒项目中编辑 `content/demo.json`、`src/scene.rs` 和 `src/sandbox.rs`。云端工作流会从同一提交生成两份项目并运行各自的测试。使用未嵌入提交号的开发工具时，可以追加 `--engine-dir <桃核源码根目录>`。

[TypeScript、Lua 和 C# 示例](../bindings/README.md)通过 `peach bridge` 的逐行 JSON 接口在独立进程操作体素世界，支持载入场景、方块读写、寻路和射线查询。一个进程中的请求共享世界，进程结束后释放。窗口内的逐步模拟仍由 Rust [Game](../crates/peach-client/src/lib.rs) 驱动。

## 多人建造

在三个终端分别运行 `.\peach-server.exe --save room.saves`、`.\peach.exe join alice`、`.\peach.exe join bob`。玩家共用一座独立的格子世界，每个客户端显示自己所在的水平切片。WASD 移动，Q/E 切层，按 F 操作高亮格。服务端负责移动、库存、方块和操作序号，开启持久化后先保存再确认。同名重进可继续上次的进度。详见[联机操作与限制](../crates/peach-net/README.md)。

该协议适用于可信本机和内网，默认仅监听本机。未提供公网身份认证或多人 FPS 命中裁决。多人房间与单机编辑器地图各自独立。

## 公开 Rust 接口

| 模块 | 从哪里开始 | 当前范围 |
| --- | --- | --- |
| [角色与物理](../crates/peach-core/tests/physics.rs) | `Character`、`PhysicsWorld`、`Body` | 胶囊角色和小规模轴对齐箱体。支持重力、冲量、摩擦、反弹和感应区，箱体不旋转 |
| [导航](../crates/peach-core/tests/navigation.rs) | `NavGrid::path`、`character_path` | 水平四向加权 A*，可检查胶囊能否通过狭窄间隙 |
| [资源](../crates/peach-client/ASSETS.md) | `AssetStore<T>`、`import_obj` | 显式加载、共享缓存和重载，单材质 OBJ 三角形与凸四边形。可用 `peach check model.obj` 校验 |
| [动画](../crates/peach-client/ANIMATION.md) | `Skeleton`、`Clip`、`Pose`、`Skin` | 关节平移旋转、混合、CPU 蒙皮和顶点区更新。创建模型用 `Model::new`。静态几何或索引发生变化时更新 `Game::geometry_revision`，会重新上传场景 |
| [交互](../crates/peach-client/UI.md) | `Widget`、`Game::widgets`、`Game::ui_event` | 文字、按钮、滑块，支持锚点、焦点、触控和布局报告。构造 `Overlay` 时建议使用 `..Overlay::default()` |
| [音频](../crates/peach-audio/README.md) | `Clip`、`Mixer`、`Output` | PCM WAV、循环、总线、空间衰减和混音。实时输出目前限 Windows |
| [体素](../crates/peach-voxel/README.md) | `VoxelWorld`、`VoxelStream` | 全量快照、按需装卸区块、接缝剔除和过期网格拒收。区块流送需调用方选择驻留范围并刷盘 |
| [游戏存档](../crates/peach-save/README.md) | `SaveStore` | 版本、校验、原子替换、备份和迁移。单份载荷上限 64 MiB |
| [网络](../crates/peach-net/README.md) | `Server`、`Client`、`Snapshot` | TCP 请求和全量快照，最多保留 32 个玩家名。可运行独立服务器、图形客户端和 `peach-peer` 命令行客户端 |

## 验证依据

[云端工作流](../.github/workflows/engine.yml)执行 Rust 测试、Clippy、独立模板、脚本联调、窗口启动和 Android ARM64 动态库入口检查。在 `windows-reference-frames` 产物中对照 `sandbox-before`、`sandbox-placed` 和 `sandbox-removed` 的颜色与深度图。编辑后应有更多像素靠近相机，拆除后深度图应恢复。触控布局来自 Windows 离屏渲染，Android 设备运行效果尚待验证。
