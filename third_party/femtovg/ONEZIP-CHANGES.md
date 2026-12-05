# OneZip 对 femtovg 0.27.0 的修改

来源：crates.io 上的 `femtovg` 0.27.0（<https://github.com/femtovg/femtovg>），
许可 MIT 或 Apache-2.0（见 LICENSE-MIT、LICENSE-APACHE）。Slint 1.18 默认的
渲染器 i-slint-renderer-femtovg 用它画界面和文字。

## 画字时不做 TrueType 字形微调（hinting）

原版在 `src/text.rs` 的 `render_glyph_swash` 里用 swash 栅格化字形时打开了
`hint(true)`，会执行字体里的 TrueType 微调指令。微软雅黑的微调指令是给
Windows 的 ClearType 写的，swash 执行后，笔画密的字会被压矮：14px 时“缩”只有
10 像素高，旁边的“压”有 12 像素，同一行字看起来大小不一（“默认”“设置”等
同样）。字体轮廓里这两个字本来一样高。

改成 `hint(false)`，按字体轮廓原样缩放，同一字号的字一样大；代价是横竖笔画
不再对齐像素，小字略软一点。

涉及文件：`src/text.rs`（一行）。其余文件和 crates.io 上的原版相同。

## 升级

Slint 换用新版 femtovg 时：从 crates.io 下载对应版本，重新做这一处修改，
确认 `render_glyph_swash` 里没有其它地方打开微调，然后替换本目录。如果上游
已经可以关闭微调（或 Slint 提供了开关），就去掉根目录 `Cargo.toml` 里
`[patch.crates-io]` 的 femtovg 一行和本目录。
