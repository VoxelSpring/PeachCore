# 引擎与编辑器验证

所有 Rust 构建、测试和 Clippy 走 .github/workflows/engine.yml。本地仅运行 JavaScript 测试、格式化和静态内容检查。

## 云端任务

| 任务 | 通过条件 |
| --- | --- |
| windows-tests | 五个引擎库与编辑器预览的单元/集成测试、编辑数据测试、导出数据交给真实引擎校验、DX12 画面回归 |
| windows-checks | Rust 格式、依赖边界、Clippy -D warnings |
| windows-release | 构建唯一的 peach.exe，打包离线编辑器、字体和材质，启动原生预览并完成首帧与退出检查，校验文件摘要 |
| android-arm64 | 使用同一编辑器场景链接引擎预览动态库，检查 AArch64、android_main 和 NativeActivity 导出 |

Android 任务不代表 APK、签名安装、触控或实机性能已验证。

## 应保留的回归

- 编辑器：导入失败保留旧文档，撤销重做，容量/坐标/出生点边界，材质切换不改方块，离线包镜像与源一致。
- 编辑器到引擎：Node 导出的实际 JSON 交给新构建的 peach.exe 检查，三套材质下方块和面数一致，坏协议被拒绝。
- 原生预览：放置、移除、碰撞、选取和网格版本一起变化；保存、验证、导出和重新载入保持方块及材质包。
- 画面：键鼠与触控视野投影一致，控件在安全区内，文字覆盖和 sRGB 色卡正常，放置产生更近深度、移除恢复。
- 材质：三套实际像素不同、世界深度不变、静态网格不重复上传，同 id 贴图修改生效，设备重建恢复，禁用材质恢复原帧。
- 引擎：固定步、空间边界、角色和刚体、动画、资源、区块存储与流送、音频和原子存档继续运行各自测试。
- 高刷新率：60/120 FPS 截止时间不累积绘制耗时；慢帧不补画；60/120/144 次画面采样每秒仍只推进 60 个 tick，相机与效果时间平滑递增，暂停不推进；验证 60/120 设置及旧设备设置兼容。离屏插值画面检查不等于硬件实测达到 120 FPS。

## 查结果与交付

```powershell
$revision = git rev-parse HEAD
gh run list --workflow engine.yml --commit $revision --limit 3
gh run view <run-id>
```

画面产物为 editor-reference-frames，包含 PNG、布局、统计、verification.json 和 timings.json。发布产物为 PeachCore-Editor-windows-x64，根目录仅有一个可执行文件、编辑器入口及素材。交付时检查构建提交、包内 SHA256SUMS.txt、可执行文件签名状态和外层压缩包摘要；未签名应明确说明。
