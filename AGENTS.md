# PeachCore · Agent 开发入口

桃核是一套用于 FPS 和开放世界沙盒的 Rust 引擎。项目以 AI Agent 主写代码为目标。先从[长期计划](docs/roadmap.md)了解两款游戏，再按任务查看[开发方法与实例](docs/agent-workflow.md)。

## 工作方式

- 当前 Agent 独立完成任务，不启动子智能体或委派工作。
- 仅 TypeScript 可在本地编译。Rust 构建、测试、Clippy 和画面回归走[云端工作流](.github/workflows/engine.yml)。
- 代码改动完成检查后提交并推送，按提交确认云端结果。需要安装包时继续完成云构建、签名校验和交付。
- Android 模拟器仅用已有且完整名称为「MuMu安卓设备」的实例，不创建、复制或切换到后缀实例。

## 现有代码从哪里读

| 改动 | 入口 | 对应验证 |
| --- | --- | --- |
| 时间、动作、相机与射线 | [时钟](crates/peach-core/src/clock.rs)、[空间查询](crates/peach-core/src/spatial.rs) | [回放](crates/peach-core/tests/replay.rs)、[空间边界](crates/peach-core/tests/spatial.rs) |
| 平台与输入 | [宿主](crates/peach-client/src/host.rs)、[HUD](crates/peach-client/src/hud.rs) | 同文件测试与[画面检查](tools/check_frames.py) |
| 场景和渲染 | [游戏接口](crates/peach-client/src/lib.rs)、[GPU](crates/peach-client/src/gpu.rs)、[着色器](crates/peach-client/src/scene.wgsl) | [离屏捕获](samples/sprout/examples/capture.rs)、[窗口首帧](tools/smoke_windows.ps1) |
| 桃溪与区块 | [桃溪](samples/sprout/src/lib.rs)、[场景](samples/sprout/src/landscape.rs)、[体素](crates/peach-voxel/src/lib.rs) | [格子与版本](crates/peach-voxel/src/tests.rs)、[混合场景](crates/peach-voxel/tests/mixed.rs) |
| FPS | [靶场规则](samples/range-rules/src/lib.rs) | [射击与弹药](samples/range-rules/tests/rules.rs) |

当前可用接口和用法见[开发指南](docs/engine-api.md)。[命令行](tools/peach/src/main.rs)支持创建 FPS 和沙盒项目、校验场景和模型、回放桥灯与靶场、试玩编辑器地图、操作存档、加入多人建造房间和运行脚本批次。判断哪些能力已经可用时，核对源码与对应提交的测试结果。早期规划和桃溪实施记录保留了当时的基线。
