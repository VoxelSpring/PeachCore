# 桃核 · PeachCore

桃核是可复用的 **Rust 引擎**，配套离线场景编辑器与原生预览工具。本项目不交付具体游戏；预览和示例场景用于验证引擎能力。当前工作集中在场景编辑、原生预览，以及两者共用的数据和渲染能力。

## 使用编辑器

打开 [tools/editor/index.html](tools/editor/index.html)，绘制方块、调整出生点、选择材质包，然后导出场景 JSON。编辑器可离线使用。

Windows 云构建包含编辑器文件和一个原生辅助程序 peach.exe。解压后打开 index.html，在同目录运行：

```powershell
.\peach.exe check demo.json
.\peach.exe preview demo.json
.\peach.exe preview demo.json --pack candy
.\peach.exe preview demo.json --resume
```

原生预览用于检查渲染、移动、碰撞、拆建和存档。它属于编辑器的验证流程。预览不会覆盖原场景，修改保存至相邻的 .saves 目录，可通过 save export 导回编辑器。

预览默认以 120 FPS 为渲染目标，Esc 设置中的「帧率」可切换 60/120 并自动保存。相机和材质动画在帧间插值，模拟保持 60 Hz；实际帧率取决于显示器刷新率与 GPU 耗时。

侧栏可添加静态模型、导入 OBJ 几何和编辑点光源，位置、颜色及碰撞设置随场景一起保存。拆建只重建受影响区块，原生预览按 F8 查看帧率、p95 帧间隔和区块上传统计；`peach.exe benchmark demo.json 120` 输出包含同步回读成本的离屏基准。带模型与灯光的例子见 `tools/editor/objects-demo.json`。

有限编辑文档最多 1,048,576 个方块、8192 个非空区块，范围为 4096×256×4096；大场景后台构建附近至多 96 个区块网格。引擎的 `VoxelRuntime` 另提供按需生成、加载、保存和卸载的分页世界，不设置百万方块总量上限，驻留量和待处理任务独立设预算。`peach.exe world-benchmark 新目录` 默认逐格验证 16,777,216 个真实方块的修改、重访和重开恢复；该验收测量 CPU 流送与存储，详见[体素接口](crates/peach-voxel/README.md)。

## 源码结构

| 目录 | 职责 |
| --- | --- |
| crates/peach-core | 时间、输入、相机、空间查询、角色运动、刚体与导航 |
| crates/peach-client | 窗口、渲染、资源、动画、字体与 UI |
| crates/peach-voxel | 方块、区块、批量修改、表面网格、流送与存储 |
| crates/peach-audio | 音效事件、WAV、混音与输出 |
| crates/peach-save | 有版本的原子存档、备份和迁移 |
| tools/editor | 离线编辑器，native 子目录为原生预览与校验 |
| PeachNet/（可选本地目录） | 独立网络库仓库，不属于 PeachCore Cargo 工作区；见[网络通信](docs/network.md) |
| assets/material-packs | 内置材质包源文件 |
| tools | 云端画面校验、打包和材质同步脚本 |

引擎库不依赖编辑器。旧内置游戏样例、联机演示、`crates/peach-net`、脚本语言绑定和项目模板已从 PeachCore 工作区及发布包移除，历史版本可从 Git 查询。网络能力由独立维护的 [PeachNet](https://github.com/VoxelSpring/PeachNet) 提供；本地可位于 `PeachCore/PeachNet/`，当前主工程尚未接入。其协议、接口与验证边界见[网络通信](docs/network.md)。

## 开发与验证

Rust 编译、测试、Clippy、Windows 发布和 Android ARM64 链接检查统一走[云端工作流](.github/workflows/engine.yml)，不在本地编译 Rust。本地可运行编辑器的 JavaScript 测试：

```powershell
node --test tools/editor/editor.test.cjs
```

[编辑器使用](tools/editor/README.md) · [引擎接口](docs/engine-api.md) · [架构](docs/architecture.md) · [网络通信](docs/network.md) · [材质包](docs/material-packs.md) · [验证](docs/validation.md) · [依赖与许可](docs/dependencies.md) · [Agent 入口](AGENTS.md)

项目适用 [LICENSE](LICENSE)，第三方组件及字体沿用各自许可。
