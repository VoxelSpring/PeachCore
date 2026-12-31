# 编辑器与引擎架构

PeachCore 是引擎与编辑器工程，不是具体游戏。编辑器创建场景并调用引擎预览；引擎提供可独立复用的 Rust 库。预览中的移动、碰撞和拆建用于验证公共接口，不定义上层应用的玩法。

## 依赖关系

```mermaid
flowchart TD
    Editor[离线编辑器 tools/editor] --> Scene[场景 JSON 与材质包]
    Scene --> Native[编辑器原生工具 peach-editor]
    Native --> Client[peach-client]
    Native --> Core[peach-core]
    Native --> Voxel[peach-voxel]
    Native --> Save[peach-save]
    Client --> Core
    Client --> Audio[peach-audio]
    Voxel --> Core
```

工作区由五个引擎库和一个编辑器辅助包组成。公开的 Rust 库保持 crates 目录原位置，避免无必要的导入路径变化。编辑器界面和 native 预览放在同一个 tools/editor 目录。原生工具输出 peach.exe，Android 构建输出 libpeach_editor.so 用于验证引擎接入，不是已交付的 Android 编辑器应用。

## 独立网络库

[PeachNet](https://github.com/VoxelSpring/PeachNet) 提供会话传输、输入预测与权威校正、历史场景查询和实体差量同步。它是引擎可选用的通用网络库，具有独立 Git 仓库、Cargo 清单和云端工作流；本地可嵌套于 `PeachCore/PeachNet/`，由父仓库本地忽略，不属于上述 Cargo 依赖图，也不是 Git 子模块。

当前 PeachCore 工作区尚未依赖或调用 PeachNet。旧内置 `crates/peach-net` 与联机演示的移除，只涉及旧工作区内容。接入时由宿主把网络输入、权威状态与引擎固定步衔接，业务规则通过上层接口提供。网络接口与传输语义见[网络通信](network.md)。

## 编辑与预览

scene.js 的 Level 维护编辑历史、方块和出生点。导出 peach.scene/1，字段中可包含自包含的材质包。native/src/scene.rs 解析并检查同一协议，生成 VoxelWorld 和可见面网格。preview.rs 负责编辑器预览状态，通过 peach-client::Game 提供相机、几何、控件与声音。

预览中的输入进入 peach-core 的 60 Hz 固定步。宿主负责窗口、暂停、焦点和触控，世界修改在预览模块检查范围及身体重叠后发布。方块修改更新碰撞和可见网格；材质包切换只更新贴图。原场景文件保持作者版本，运行时修改通过 peach-save 存至独立目录，再由 save export 导出新场景。

体素预览按 16³ 区块维护网格。拆建只重建当前区块及边界相邻的非空区块；碰撞步直接查询角色附近的格子。超过 96 个非空区块或 16384 方块后启用后台网格任务，最多两项在途任务、96 个附近网格，过期编辑结果按区块修订号丢弃。每个区块通过公共 `MeshPart` 接口独立上传，其他区块及静态场景缓冲继续复用。静态模型同样使用独立片段。编辑数据里的模型和点光源由 native 校验后分别转换为公共网格、可选包围盒碰撞及 PointLight，引擎库不读取编辑器协议。

有限编辑文档与分页世界分开：文档最多 1048576 方块、8192 个非空区块和 64 MiB，完整常驻；`VoxelRuntime` 无总方块计数上限，按最新关注集合在单个工作线程上驱动 `VoxelStream` 的生成、读写、淘汰和网格。主线程仅发布有预算的区块快照与网格，不执行磁盘操作；关注集合替换不会积累旧加载队列。编辑使本区及相邻区的旧结果失效。命令的提交、执行、快照发布和落盘确认是不同阶段，调用者通过请求号检查完成与错误。分页写入按区块原子替换，跨页不是事务。

窗口宿主独立调度 60/120 FPS 渲染，默认 120 FPS。帧开始时间对齐固定的截止时间，慢帧跳过过期截止时间，不补画旧帧。相机和材质效果时间共用模拟插值系数。呈现优先使用 Mailbox，不支持时使用 FIFO；最终显示速度受屏幕和 GPU 限制。暂停与后台窗口只在事件发生时重绘。设备设置升级至 peach.settings/2 并继续读取旧 /1 记录。

## 引擎职责

| 库 | 当前能力 |
| --- | --- |
| peach-core | Clock、Input、Camera、Ray、角色胶囊、刚体、触发器、网格寻路 |
| peach-client | 宿主生命周期（Game trait）、窗口、Cuboid/Model/Mesh、动态物体、光源、离屏捕获、字体和控件、OBJ 资源、CPU 骨骼动画、材质包 |
| peach-voxel | 稀疏区块、格子与射线、版本化编辑、表面网格、流送和区块存储 |
| peach-audio | Cue、WAV 读取、声部混音、空间音量与平台输出 |
| peach-save | 版本化数据槽、原子写入、备份恢复和迁移 |

这些是源码已有接口，完成度以具体测试为准。未通过实际场景验证的组合不视为成熟系统。编辑器的地图尺寸和材料数量是当前文档协议的限制，不是所有引擎库的通用上限。

## 维护边界

引擎依赖不指向 tools/editor，核心、体素、存档与音频不引入窗口或 GPU。校验和预览共用真实加载路径，离屏截图共用真实绘制路径。构建与发布只产生编辑器及其原生工具，不再附带独立游戏、多人房间、脚本 SDK 或项目生成器。

当前操作及格式见[引擎接口](engine-api.md)、[编辑器说明](../tools/editor/README.md)和[材质包](material-packs.md)。
