# OneZip 对 hatchzip-core 的修改

来源：`hatchzip-core` 0.2.1 的源码（Git 标签 v0.2.1，提交 60280c9，`crates/core`，
<https://github.com/xevrion/hatchzip>），许可 MIT OR Apache-2.0，与 OneZip 相同。
`Cargo.toml`、`Cargo.toml.orig`、`.cargo_vcs_info.json`、`build.rs`、
`src`、`tests`、`examples` 取自在该标签上运行 `cargo package -p hatchzip-core --no-verify` 得到的包，
内容与上游提交一致。`LICENSE-*` 沿用旧版附带的文件。

## ZIP 密码：导出 `zip_password_bytes`

Windows 上 ZIP 密码也试系统 ANSI 代码页的改动（xevrion/hatchzip#170）已在上游 0.1.13 合并，
这里只剩一处差别：`zip_password_bytes` 是公开的（`archive` 模块导出），OneZip 压缩 zip 时
取它的最后一个（有 ANSI 时是 ANSI），与 7-Zip 的解密一致。

涉及文件：`src/archive/zip.rs`、`src/archive/mod.rs`。

## 没有带进来的上游补丁

HatchZip 自己构建时还改了四个依赖（仓库的 `vendor/`：lzma-rust2、ruzstd、unrar-ng-sys、tar），
这里用的是 crates.io 上的原版，和上游说明的 `cargo install` 构建一样，`build.rs` 会自动关掉对应的代码：

- 整个文件只有一块的 `.tar.xz` 不能边解边删（和 0.2.0 一样，拒绝且不改动原包），保留原包可以解；
- tar 的扩展头里带换行的值仍会被拒绝；
- 固实 RAR 5 不能在两个文件之间保存解码状态。

## 已去掉的改动

- Windows 批次提交时并行刷盘（`DEFER_FILE_SYNC`）：上游 xevrion/hatchzip#304 已合并并随 0.2.0 发布
  （32 个一批一起刷，被占用的文件会等待重试），不再需要本地改动。

## 升级上游时

以旧原版为基准，对 `src` 里的文件做三方合并（旧原版、这里的副本、新原版），
`Cargo.toml`、`Cargo.toml.orig`、`.cargo_vcs_info.json`、`build.rs` 直接用新原版的。合并后和新原版比较，
差别应当只有上面"ZIP 密码"一节。
