# Peach Sans CN

桃溪和试射场共用这份简中可变字体。正文使用字重 500，标题、按钮和剩余弹量使用 660。客户端直接嵌入 TTF。字体文件独立适用 [SIL OFL 1.1](OFL.txt)，Windows 包随附原始版权和许可文本。

## 来源与复现

原始文件来自 Adobe [思源黑体 2.005R](https://github.com/adobe-fonts/source-han-sans/tree/2.005R) 的 [SourceHanSansCN-VF.ttf](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/Variable/TTF/Subset/SourceHanSansCN-VF.ttf)。[LICENSE.txt](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/LICENSE.txt) 在此保留为 OFL.txt。派生字体已改名，保留字重轴、GB 2312 字符集、ASCII 和附加标点，移除纵排和复杂排版表。

在仓库根目录使用 Python 3.14 和 fonttools 4.69.1 运行以下命令。脚本先检查原始文件的 SHA-256。平时构建直接读取仓库中的字体文件。

```powershell
python tools/subset_hud.py ./SourceHanSansCN-VF.ttf
```

当前子集含 7,643 个码位，SHA-256 为 `a3f9977b724216b162ceb351c6f1157e4ca32c9fa3b98ee6156a7ccc2fbe2e70`。添加文字后检查离屏帧的 `layout.missing_glyphs`。未收录的字符显示为方框，报告保留原字符。需要扩大字符集时修改 [裁剪脚本](../../../tools/subset_hud.py)，一并更新字体、校验值和覆盖测试。
