# 可切换材质包

同一张方块地图可以使用不同的像素贴图。内置三套原创外观：`classic` 桃溪原色、`ink` 水墨山色、`candy` 糖果积木。每套包含青石、木材、青草、黄铜、水面和花瓣，每种材质分别定义顶面、侧面和底面。

## 直接使用

双击 [离线编辑器](../tools/editor/index.html)，在侧栏选择材质包。画布和材质色卡同步显示贴图，切换支持撤销和重做。导出的场景 JSON 包含完整材质包，可以交给其他人在原生预览中检查。

```powershell
peach pack list
peach preview tools/editor/demo.json --pack candy
peach pack export classic my-pack.json
peach pack check my-pack.json
peach preview tools/editor/demo.json --pack my-pack.json
```

原生预览中点击外观按钮切换三套内置风格及原始外观；键盘可用 Tab 选中该按钮后按 Enter。F 存档同时保存当前包。`--resume` 恢复保存的包，额外指定 `--pack` 可替换本次外观。`peach save export` 会将存档里的完整贴图一起导出。未包含材质包的旧场景继续使用原来的程序材质。

## 制作自定义包

从 `peach pack export classic my-pack.json` 开始，编辑颜色和像素索引，运行 `peach pack check my-pack.json`。也可以在编辑器里选择“导入材质包”，检查通过后才替换当前外观。“导出包”保存单独的包文件。

格式为 `peach.material-pack/1`，完全自包含，不引用磁盘贴图或外部网址：

| 字段 | 内容 |
| --- | --- |
| `schema` | 固定为 `peach.material-pack/1` |
| `id` | 1–48 个小写 ASCII 字母、数字或连字符 |
| `name` | 1–64 个字符，不含控制字符或纯空白 |
| `tile_size` | 固定为 16 |
| `materials` | 1–9 个材质定义，同一槽位只出现一次 |
| 材质的 `slot` | `matte`、`water`、`unlit`、`wood`、`stone`、`grass`、`petal`、`brass` 或 `target` |
| 材质的 `palette` | 1–16 个 sRGB 颜色，每个为 `[R,G,B]`，分量为 0–255 的整数 |
| 材质的 `top`、`side`、`bottom` | 各 16 行字符串，每行 16 个十六进制字符，指向调色板中的颜色 |

例如像素行 `0000111122223333` 表示四段颜色。完整示例在 [classic.json](../assets/material-packs/classic.json)。未知字段、重复槽位、越出调色板的索引和超过 256 KiB 的包文件都会被拒绝。场景的可选 `material_pack` 字段存放上述完整对象，缺省或 `null` 表示原始外观。

本版面向不透明像素基础色，尚不导入 PNG、法线贴图或 PBR 参数。原生预览中的水面动画、花瓣运动和光照继续由原有渲染规则控制。未在包中定义的材质保留原始效果。

## Rust 宿主接入

实现 `Game::material_pack() -> Option<&MaterialPack>` 即可启用。通过 `MaterialPack::read(path)` 读取自定义包，或用 `MaterialPack::builtin("ink")` 读取内置包。加载和校验失败时保留宿主当前的包，由调用者报告错误。

包中定义的槽位用贴图替换表面基础色；未定义槽位沿用几何体颜色。贴图每米重复一次，顶面取世界 X/−Z，X 侧面取 Z/−Y，Z 侧面取 X/−Y。正 Y 法线使用顶面，负 Y 使用底面，其余使用侧面。窗口和离屏渲染使用相同路径。

切换外观不改变方块编号、碰撞、射线、相机或网格版本。GPU 根据贴图内容更新纹理，修改同一 `id` 的像素也会重新上传。`RenderStats.material_uploads` 和 `material_bytes` 用于检查上传，设备重建会从 CPU 包数据恢复。

## 验证与维护

Rust 测试、Clippy、两平台构建和画面检查走 [云端工作流](../.github/workflows/engine.yml)。画面序列验证三包确实不同、深度不变、静态网格只上传一次、重复帧不重复上传贴图、同 id 的内容变更生效，以及设备重建和禁用包的恢复。编辑器测试覆盖导入导出、历史记录、失败保留和与 Rust 内置数据的一致性。

材质包源文件在 `assets/material-packs`。修改内置包后运行 `python tools/sync_material_packs.py` 更新离线编辑器镜像，再运行 `node --test tools/editor/editor.test.cjs`；云端也会检查镜像是否一致。三套内置贴图为本仓库原创，按项目 LICENSE 分发。
