# 网络通信与 PeachNet

PeachCore 提供可复用引擎及编辑器，网络能力由独立 Rust 库 [PeachNet](https://github.com/VoxelSpring/PeachNet) 提供。预览、网络模拟和测试场景用于验证接口；具体应用的业务规则由接入方定义。

## 仓库与接入状态

| 项目 | 职责 | 当前状态 |
| --- | --- | --- |
| PeachCore | 时间、输入、空间、渲染、资源、体素、音频、存档与编辑器 | 主 Cargo 工作区由五个引擎库和编辑器原生工具组成 |
| PeachNet | 会话传输、输入预测与权威校正、历史场景查询、实体同步 | 独立 Git 仓库与云端工作流；PeachCore 主工程尚未依赖或调用 |

本地 PeachNet 可位于 `PeachCore/PeachNet/`。该目录保留自己的 `.git` 和远端 `VoxelSpring/PeachNet`，由 PeachCore 的本地 `.git/info/exclude` 忽略，不是 Git 子模块或主 Cargo 工作区成员。独立检出时也可放在其他目录。普通父仓库搜索不会覆盖被忽略的目录，查看网络实现须直接进入 PeachNet 仓库。

旧的 `crates/peach-net` 曾提供 TCP 房间与联机演示，已随 PeachCore 工作区收敛移除。它与当前独立 PeachNet 是两份实现。不能用旧目录的删除记录推断独立网络库不存在，也不能把独立库测试视为当前原生预览已具备联机能力。

## 当前传输方式

PeachNet 基于 Quinn、Tokio 和 Rustls，在一条经过 TLS 证书验证的 QUIC 连接上提供三类接口。调用方创建并保留端点，交给 `Session::open` 的连接须专用于 PeachNet；双方并发握手，核对协议版本与传输模式，KCP 模式还核对会话号。

| 数据 | 接口 | 交付语义 |
| --- | --- | --- |
| 状态快照 | `send_snapshot` / `recv_snapshot` | QUIC Datagram 尽力投递，载荷 1–1024 字节；每方向只保留最新步号，相同或更早的快照被丢弃 |
| 可靠事件 | `send_event` / `recv_event` | 默认每条事件独立 QUIC 单向流，载荷 1–1024 字节；不同事件流不保证交付顺序 |
| 区块等大数据 | `send_chunk` / `recv_chunk` | 独立 QUIC 双向流的发送半边，载荷 1 字节至 4 MiB；低优先级，每次调用单独限速 |

启用 `kcp` 特性后，双方可在建连时选择 `Mode::Kcp { conv }`，只将可靠事件通道切为 **KCP over QUIC Datagram**。它提供同通道有序重传，早期事件丢失会延后后续事件；快照与区块路径保持各自语义。QUIC 继续提供加密和拥塞控制。该模式是可选实验方案，不会自动切换，也不构成独立的裸 UDP 传输后端。

`send_event` 成功仅表示本端完成相应发送或入队步骤。需要确认业务已提交的操作，仍须由应用协议返回确认。并发区块调用还需由调用方分摊总带宽预算。

## 通用状态接口

| 接口 | 引擎用途 | 接入方负责 |
| --- | --- | --- |
| `Prediction` | 立即模拟本地输入，接受权威状态后重放未确认输入 | 提供确定性模拟函数与输入编码，单独处理音效和永久写入等副作用 |
| `Authority` | 维护权威状态、步号与累计确认；新连接使旧连接租约失效 | 认证连接身份、验证输入、安排固定步与持久化事务 |
| `History` | 按步保存并查询完整历史场景 | 决定历史内容、查询时间和回溯上限，执行具体空间查询 |
| `Replicator` / `Replica` | 按可见范围生成实体新增、替换和删除，确认后推进基线 | 提供候选实体、权限、消息预算与区域索引 |
| `CommandCursor` | 连续命令编号、重复识别与缺号检测 | 将命令编号和业务结果一起提交并保存，重连时恢复游标 |

这些接口以泛型状态或字节载荷工作，不要求内置特定角色、武器、材料或玩法。当前没有把 PeachNet 会话、预测或同步接口接入 PeachCore 的固定步和预览流程；后续接入应通过宿主与公开引擎接口衔接。

## 验证与源码入口

PeachNet 的接口说明、最小示例及源码链接见其 [README](https://github.com/VoxelSpring/PeachNet/blob/main/README.md)。主要入口为 `src/session.rs`、`quic.rs`、`kcp_lane.rs`、`prediction.rs`、`authority.rs`、`history.rs`、`replication.rs` 和 `ordering.rs`。

Rust 构建、测试和 Clippy 在各自仓库的云端工作流执行，本地不编译 Rust。PeachCore 使用 `.github/workflows/engine.yml`；PeachNet 使用自己的 `.github/workflows/network.yml`，包括 Windows/Linux 测试、默认与可选 KCP 模式、弱网及多连接模拟、Android ARM64 库检查。两者结果须按各自提交核对。

PeachNet 的 `arena`、`probe` 和建造测试是协议及一致性验证载荷。回环、固定种子弱网、短时多连接结果各有测量范围，不能当成公网、真实地图、长时间负载或移动设备实测结论。具体参数与报告字段以 PeachNet README 和同提交的云端产物为准。
