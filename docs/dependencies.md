# 候选依赖与许可清单

[设计总览](../README.md)　/　03　依赖与许可

## 项目授权

PeachCore 自有内容适用[非商业使用与源码公开许可 1.0](../LICENSE)。**禁止商业使用。个人本地开发、团队开发和未发布游戏均须自开发开始持续公开完整源码。** 公开原版引擎的链接不能替代公开自己的游戏。仅玩游戏的用户无需另外建仓库。

例如，个人用原版 PeachCore 写一个只有自己玩的靶场，开始时就应建公开仓库，同步开发版本，保留引擎来源，公开客户端、配套服务器、构建配置等项目源码。实际密钥和玩家数据不进入仓库。免费发布但依靠广告获利的应用不在授权范围内。

[Apache-2.0 第 2 至 4 条](https://www.apache.org/licenses/LICENSE-2.0)允许以二进制形式分发，也没有这里的非商业限制。因此根许可采用独立文本，限定权利人可许可的必要专利范围。不得在清单或徽章中把 PeachCore 本身标为 Apache-2.0 或 MIT。将来 Cargo 包用 `license-file` 指向随包许可。如工具需要 SPDX 表达式，用项目自定义的 `LicenseRef-PeachCore-NC-1.0` 并附全文。正式发布引擎前建议让知识产权专业人士复核自定义条款，尤其是持续公开和专利边界。

## 依赖怎么选

下表包含候选库与工具。实际依赖由 [Cargo.toml](../Cargo.toml)、各包清单与 [Cargo.lock](../Cargo.lock) 确定。Windows 预览版从本次 Cargo 构建记录提取依赖版本、来源、许可文本和声明，随包附 Rust 标准库声明。个别只提供许可表达式的包按可选的 Apache-2.0 分支附全文。正式分发前仍需复核传递依赖。**项目自有条款不能覆盖第三方原有许可。**

| 阶段 | 直接库或工具 | 上游许可 | 选择理由与验证项 |
| --- | --- | --- | --- |
| 萌芽 | [wgpu 31.0.1](https://crates.io/crates/wgpu/31.0.1) | MIT 或 Apache-2.0 | 一套 WGSL 源。先测 DX12、Vulkan，按目标裁剪后端 |
| 萌芽 | [winit 0.30.13](https://crates.io/crates/winit/0.30.13) | Apache-2.0 | 统一窗口和事件。验证焦点、缩放、挂起、恢复及触摸 |
| 萌芽 | [android-activity 0.6.2](https://crates.io/crates/android-activity/0.6.2) | MIT 或 Apache-2.0 | 通过 winit 接入，确保只启用一种 Activity 且依赖树中版本唯一 |
| 萌芽 | [glam 0.34.4](https://crates.io/crates/glam/0.34.4) | MIT 或 Apache-2.0 | 向量、矩阵。不给存档写入平台内存布局 |
| 萌芽 | [bevy_ecs 0.20.1](https://crates.io/crates/bevy_ecs/0.20.1) | MIT 或 Apache-2.0 | 只用实体、组件与调度。先试关闭默认特性再开启 std，不引入整套 Bevy 渲染与应用循环 |
| 萌芽 | [cosmic-text 0.19.0](https://crates.io/crates/cosmic-text/0.19.0) | MIT 或 Apache-2.0 | 中文排版与字形缓存候选。验证 std、swash 与显式字体库，关闭系统字体扫描 |
| 萌芽 | [cargo-ndk 4.1.2](https://crates.io/crates/cargo-ndk/4.1.2) | Apache-2.0 或 MIT | 仅云端交叉构建工具，另行固定 NDK、JDK 与 Gradle 版本 |
| 靶场 | [gltf 1.4.1](https://crates.io/crates/gltf/1.4.1) | MIT 或 Apache-2.0 | 只在资产工具使用，先验证有限的静态 GLB 子集 |
| 靶场 | [parry3d 0.31.1](https://crates.io/crates/parry3d/0.31.1) | Apache-2.0 | 几何查询与形状扫掠。通过适配层转换数学类型，不让游戏依赖内部类型 |
| 桃溪 | [rayon 1.12.0](https://crates.io/crates/rayon/1.12.0) | MIT 或 Apache-2.0 | 区块生成和网格任务。限制并行度，避免与 ECS 竞争全部 CPU |
| 桃溪 | [lz4_flex 1.0.1](https://crates.io/crates/lz4_flex/1.0.1) | MIT | 仅在实测节省空间时启用。解压前校验长度上限，格式保留不压缩路径 |

**字体和素材单独追踪。** 中文基准字体候选为 [Noto Sans CJK SC](https://github.com/notofonts/noto-cjk/tree/main/Sans)，单独核对所选字体文件及其 [SIL OFL 1.1 文本](https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE)。发布时随包保留版权与许可，子集化前检查保留字体名。当前概念图为原创矢量图，未内嵌字体或游戏素材。

## 接入前的检查

1. 云端确认最低 Rust 版本、特性与目标组合。当前样本中 `bevy_ecs` 声明 Rust 1.95.0，不能只按 wgpu 的版本门槛选工具链。`winit` 的 `rwh_06` 与 wgpu 共用 0.6 系列窗口句柄，Android 首测 `android-native-activity`。版本关系满足只代表可以尝试。
2. 固定工具链与锁文件。分别解析桌面、Android、无窗口和资源工具的依赖树，包括构建脚本、原生库、随包运行库和可选特性。用 [cargo-deny](https://embarkstudios.github.io/cargo-deny/checks/licenses/index.html) 检查许可表达式。区分 OR 与 AND，未知、来源不清或与下游非商业限制冲突的项逐个审阅或替换。
3. 产物保留所选分支的许可文本、版权和适用的 NOTICE。对 Apache-2.0 的修改保留修改标识。生成第三方清单，列出名称、来源、版本、所选许可、是否修改、所属目标及在包内的位置。依赖升级复查差异。
4. 参考 [wgpu 平台矩阵](https://github.com/gfx-rs/wgpu#supported-platforms)、[Rust Android 目标](https://doc.rust-lang.org/rustc/platform-support/android.html)、[winit 生命周期](https://docs.rs/winit/0.30.13/winit/application/trait.ApplicationHandler.html)决定测试范围。上游支持某平台不能替代 PeachCore 的实际打包、驱动及真机验证。
