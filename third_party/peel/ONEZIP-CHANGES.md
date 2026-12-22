# OneZip 对 Peel 的修改

来源：<https://github.com/agouin/peel> 的提交 `84d77451dd3d8712ef152e86f5ec3097a9dec0cb`（v0.8.2），
许可 MIT OR Apache-2.0，与 OneZip 相同。只拷了构建需要的部分（`src/`、`Cargo.toml`、
许可证、NOTICE、README）。

`src/` 是原版，没有改动；`Cargo.toml` 只去掉了两个示例程序的条目（示例没有拷进来）。

以前的两项本地改动已被上游合并，随 v0.8.2 发布，现在用的是上游写法：

- WinZip AE-2 加密条目不再比较 CRC（agouin/peel#34）。
- 7z 的文件名加密（加密的头）也能解（agouin/peel#35）。
