# 萌芽 · 首轮引擎实施与验收

[项目首页](../README.md) / [引擎设计书](design.md) / [架构](architecture.md) / [长期计划](validation.md)

当前优先交付 Windows x64 上的桃溪自由观察模式，保留 Android ARM64 动态库验证。世界编辑和射击先用无窗口测试验证规则，暂不把这些能力列为桃溪已开放的玩法。

## 体验 Windows 开发预览版

![桃溪在 Windows DX12 上的实渲画面](sprout-windows.png)

基线 [e967620 的云端记录](https://github.com/VoxelSpring/PeachCore/actions/runs/52767775046)包含 34 项通过的测试、窗口首帧、正常退出和三张离屏画面。上图为 1280×720 的桌面画面，运行器使用 DX12 软件渲染。触控预览也在 Windows 生成。Android 仅完成 ARM64 动态库与入口检查，尚无 APK 和设备实测结果。

1. 打开 [GitHub Actions](https://github.com/VoxelSpring/PeachCore/actions/workflows/engine.yml) 最近一次成功的主分支构建，下载 `PeachCore-Sprout-windows-x64`。产物保留 7 天，过期后有运行权限的维护者可用 **Run workflow** 重建。
2. 解压后在支持 DirectX 12 的 Windows x64 设备上运行 `sprout.exe`。预览版未签名，包内 `README.txt` 提供源码提交，`SHA256SUMS.txt` 用于核对文件完整性。
3. WASD 移动，Q 下降，E 上升。按住鼠标左键拖动转向，R 复位。Esc 或右上角按钮打开设置，拖动滑杆调整灵敏度，选择“返回”继续。

## 可复用边界

- `peach-core` 只依赖数学库。`Clock` 用同一单调时钟给动作排序，每秒执行 60 步，单次最多补 4 步。`Camera`、`Ray` 和 `Hit` 统一右手米制坐标，Y 向上。投影深度范围为 [0,1]，最近面 0.05 米，最远面 400 米。
- `peach-client` 通过 `Game` 读取相机和静态场景，按 `tick` 回调驱动模拟。宿主将键鼠或多指触控转为动作。窗口和离屏截图使用同一 WGSL 渲染通道、色彩转换与 HUD。设备暂停时清除捕获、按键与时间积累。
- `sprout` 负责桃溪场景与观察镜头，Windows 和 Android 共享同一份实例数据及相机。首版键鼠使用 WASD 平移、Q/E 升降、拖动转向、Esc 暂停和 R 复位。触控使用左摇杆、右拖动和暂停按钮。
- `peach-voxel` 为可选库。使用 16³ 区块和有符号全局格坐标，查询只读已提交数据。与普通几何共享 `Ray` 及以米计量的命中结果。静态样板的长方体实例和体素数据分别维护。
- `range-rules` 是独立的无窗口靶场规则样板。正常依赖仅允许数学与核心库。通过普通几何查询验证 60 步、10 发和遮挡。由组合测试装配体素和靶场，不让引擎核心反向依赖任一游戏。

## 模块验收清单

| 工作 | 代码范围 | 交付时必须证明 |
| --- | --- | --- |
| 镜头与射线 | `crates/peach-core` | 复核倾斜镜头投影失败的根因。验证中心、近远面、宽高比、边界射线和固定步回放，不放宽断言掩盖问题 |
| 输入与 UI | `crates/peach-client/src/host.rs`、`hud.rs` | 键鼠、触屏、菜单消费、双指释放、失焦复位、暂停恢复有自动测试。保留像素风中文设置与统一缩放 |
| 区块与选取 | `crates/peach-voxel` | 负坐标、跨块选取、零方向分量、射程、移除和版本冲突可复现，先支持有限稀疏地图 |
| 靶场规则 | `samples/range-rules` | 30 / 60 / 120 帧驱动同一秒输入，命中序列、遮挡与剩余弹量一致，独立构建不引入图形或体素 |
| 整合与验收 | 工作区、渲染器、桃溪、组合测试、构建流程 | Windows 导出宽屏、超宽屏和设置页实渲图。第 0 步命中 4 米处木墙，提交编辑后第 6 步命中 12 米处目标 |

## 云端构建和复查

向 `main` 推送或更新拉取请求时，[工作流](../.github/workflows/engine.yml)在 Windows Server 2025 执行。仅改 `docs/` 或 Markdown 时跳过。也可在 [Actions](https://github.com/VoxelSpring/PeachCore/actions/workflows/engine.yml) 手动运行，或使用 `gh workflow run engine.yml --ref main`。手动运行与推送分组独立，同一事件和引用的新运行会取消旧运行。

| 并行任务 | 通过条件 | 证据 |
| --- | --- | --- |
| `windows-tests` | 工作区测试、文档测试和 DX12 画面回归通过 | 测试日志和 `windows-reference-frames` 中的桌面、触控、设置页 PNG |
| `windows-checks` | 格式正确。分别检查核心与靶场的正常依赖树。Clippy 检查全部目标，警告视为错误 | 两棵依赖树和 Clippy 日志 |
| `windows-release` | 优化构建后从预览包目录启动，窗口提交首帧并正常关闭 | 适配器、首帧格式、窗口退出结果。非拉取请求构建上传 `PeachCore-Sprout-windows-x64` |
| `android-arm64` | Windows 上用 NDK 29.0.14206865、API 26 交叉链接 `libsprout.so`，用 NDK 的 `llvm-readelf` 核验 AArch64 和已定义的全局 `ANativeActivity_onCreate` 函数 | ELF 文件头和动态符号记录。目标名 `aarch64-linux-android` 指 Android ABI，未构建 Linux 客户端 |

四项任务互不等待，单项失败不取消其他任务。每台运行器按逻辑处理器数分配 Cargo 并发，禁用增量编译。缓存分任务保存 Cargo 注册表与已编译依赖，剔除项目自身的编译产物。工具链、系统架构和编译环境隔离缓存，Android 的链接器路径和 API 参数也参与计算。依赖清单与锁文件决定精确命中，发生变化时可回退到兼容的依赖缓存。仅主分支写缓存，允许失败任务保留已完成的依赖，拉取请求只读。

**检查加速效果**　对同一提交复跑。先看每个任务摘要中的 `Cargo jobs` 与 `exact dependency cache hit`，再看 Cargo 是否只重建本仓库的包。整次运行耗时从创建到结束计算，包含排队、工具链安装、缓存传输和产物上传。并行任务的耗时不可直接相加。

2026-12-30 对同一提交 `4311ae6` 进行了两次验证。下表中的单步耗时取自 Actions 日志。当时已启用窗口与截图检查，尚未加入预览包归档。运行器与网络负载会影响结果。

| 运行 | Windows 优化编译 | 工作区测试 | Clippy | Android 链接与检查 | 整次运行 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [首次构建](https://github.com/VoxelSpring/PeachCore/actions/runs/52764170519) | 90 秒 | 55 秒 | 45 秒 | 59 秒 | 143 秒 |
| [缓存复跑](https://github.com/VoxelSpring/PeachCore/actions/runs/52764731491) | 12 秒 | 11 秒 | 8 秒 | 17 秒 | 67 秒 |

**检查预览包**　两个归档保留 7 天。选择同一成功运行下载，解压 Windows 包，在包目录用 `Get-FileHash -Algorithm SHA256 .\sprout.exe` 对照 `SHA256SUMS.txt`。包中有完整源码地址、项目许可、依赖声明及 Rust 标准库声明。SHA-256 只校验完整性，开发预览版没有 Authenticode 签名。

**检查画面**　固定镜头渲染 1280×720 和 1600×720，公共区域每隔 4 像素采样，要求超过 98% 的样本各颜色通道差值不超过 3/255。额外检查准星四臂、暂停图标、触控摇杆与设置滑杆。[图像检查脚本](../tools/check_frames.py)先输出 PNG，便于排查差异。触控画面来自 Windows 的宽屏测试，Android 安装、挂起恢复、实机触控、性能与跨设备画面对照仍待验收。
