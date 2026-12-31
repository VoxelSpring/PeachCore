# PeachCore · Agent 开发入口

项目定位是可复用引擎及其编辑器，不交付具体游戏。原生预览、示例场景和基准用于验证引擎能力。先读 [README](README.md) 和[当前接口](docs/engine-api.md)，确认需求落在哪一部分。

网络通信还须读[网络文档](docs/network.md)：独立仓库 PeachNet 可位于本地 `PeachNet/`，拥有自己的 `.git`、远端和 `AGENTS.md`，由父仓库本地忽略。父仓库的 `rg`、`git ls-files` 和 Cargo 成员列表不覆盖该仓库；判断网络实现前必须直接检查该目录或独立远端。当前 PeachCore 工作区尚未依赖它，旧 `crates/peach-net` 被删除不代表独立 PeachNet 被删除。

## 工作约定

- 默认由当前 Agent 独立完成任务；用户明确允许时可使用多智能体。
- 仅 TypeScript 可本地编译。Rust 构建、测试、Clippy 和画面回归走[云端工作流](.github/workflows/engine.yml)。
- 代码改动检查后必须提交并推送，按提交确认云端结果。需要交付包时完成云构建、签名检查和文件校验。
- Android 只使用现有且完整名称为「MuMu安卓设备」的实例，不创建、复制或切换至后缀实例。
- 保持编辑器与引擎边界，不再加入独立游戏、联机演示、脚本绑定或游戏项目模板。

## 代码入口

| 工作 | 入口 | 验证 |
| --- | --- | --- |
| 编辑与导入导出 | tools/editor/scene.js、editor.js、packs.js | tools/editor/editor.test.cjs |
| 原生预览与保存 | tools/editor/native/src/preview.rs、scene.rs、main.rs | 同模块测试与云端编辑器导出联调 |
| 输入、运动与查询 | crates/peach-core/src | crates/peach-core/tests |
| 渲染、资源、动画、UI | crates/peach-client/src | 同模块测试、animation 测试与云端画面检查 |
| 方块、区块、存档、音频 | crates/peach-voxel、peach-save、peach-audio | 各 crate 的测试 |
| 网络通信 | 独立 PeachNet 仓库的 src；先读其 AGENTS.md | 独立 .github/workflows/network.yml |
| 发布与证据 | .github/workflows/engine.yml、tools/package_windows.py | tools/smoke_windows.ps1、tools/check_scenes.py |

编辑器只负责创作数据，native 预览通过公共引擎接口加载同一份数据。引擎库不得依赖编辑器。当前格式为 peach.scene/1 和 peach.material-pack/1；更改格式时保留旧文档兼容用例。新增功能必须有清晰的编辑器或引擎用途。
