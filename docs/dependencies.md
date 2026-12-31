# 依赖与许可

项目自有代码与原创材质适用 [LICENSE](../LICENSE)。第三方依赖及字体保留各自许可。实际版本以 Cargo.lock 为准，直接依赖以工作区和各 crate 的 Cargo.toml 为准。

| 组件 | 用途 |
| --- | --- |
| Rust 1.101、2024 edition | 固定工具链 |
| wgpu 31.0.1 | Windows DX12、Android Vulkan 渲染 |
| winit 0.30.13 | 窗口、输入和 Android NativeActivity |
| glam 0.34.4 | 向量与矩阵 |
| bytemuck | GPU 数据布局 |
| pollster | 初始化时等待图形设备 |
| serde、serde_json | 场景和材质包格式 |
| swash 0.2.11 | 字体度量、轮廓和栅格化 |
| windows-sys | Windows 音频输出 |
| 思源黑体与 Noto Emoji | 完整字体和单色表情，附各自 OFL 文件 |

Windows 打包脚本根据实际 Cargo 构建消息收集第三方声明，随包附 THIRD-PARTY.txt、RUST-LIBRARY.html 和字体许可。编辑器使用原生 HTML、CSS、JavaScript，无前端运行依赖和外部 CDN；Node 仅用于开发测试。

独立网络库 [PeachNet](https://github.com/VoxelSpring/PeachNet) 的 Quinn、Tokio、Rustls 与可选 KCP 依赖由其自身 Cargo.toml 和 Cargo.lock 管理。它尚未接入 PeachCore 工作区，不计入上表或当前编辑器发布包。协议与仓库关系见[网络通信](network.md)。

不再维护 TypeScript、Lua、C# 绑定依赖，也不再打包旧独立联机服务或游戏内容。字体原件来源、摘要和许可见 [fonts/README.md](../crates/peach-client/fonts/README.md)。
