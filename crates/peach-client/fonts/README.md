# 桃核随包字体

客户端按下表顺序查找字形。两份字体均保留上游完整的可变字体文件，分别适用随附的 SIL OFL 1.1。打包时按 [SHA-256 清单](../../../tools/package_windows.py) 核对原件。

| 用途 | 文件和上游版本 | 版权与许可 |
| --- | --- | --- |
| 中日韩、拉丁字母和等宽数字 | [SourceHanSansSC-VF.ttf · Adobe 2.005R](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/Variable/TTF/SourceHanSansSC-VF.ttf) | [Adobe](OFL-SourceHanSans.txt) |
| 单色表情回退 | [NotoEmoji[wght].ttf · 3.002](https://github.com/google/fonts/blob/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji/NotoEmoji%5Bwght%5D.ttf)，本地文件名为 NotoEmoji.ttf | [Google](OFL-NotoEmoji.txt) |

Windows 编辑器预览包启用 `peach-client/shared-fonts`。请保留可执行文件旁的 `fonts` 目录，启动目录可任意选择。常规构建和 Android 直接嵌入相同的字体数据。正文使用字重 500，标题、按钮和剩余弹量使用 660。客户端按需栅格化，设备重建时从原字体重建图集。

思源黑体的简中完整版包含 44,853 个码位，覆盖 U+4E00 到 U+9FFF 全段。离屏回归中的 `text-coverage.png` 展示简繁、扩展汉字、日韩文字、拉丁字母和表情混排。布局报告保留原始文字，两个字体均缺失的字符在 `layout.missing_glyphs` 列出，画面用方框提示。逐字符排版仍有局限，彩色表情、复杂组合序列和双向文本还需要专门的排版支持。
