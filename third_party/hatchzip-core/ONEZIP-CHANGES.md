# OneZip 对 hatchzip-core 的修改

来源：`hatchzip-core` 0.1.13 的源码（Git 标签 v0.1.13 的 `crates/core`，<https://github.com/xevrion/hatchzip>），
许可 MIT OR Apache-2.0，与 OneZip 相同。

## Windows：批次提交时并行刷盘

原版在 Windows 上每写完一个文件就调用一次 `FlushFileBuffers`（`sync_all`），
刷盘一个接一个排队，每个约 3 ms。解压 3 万个小文件要两分半钟，其中大半在等刷盘。

改为：

- 文件写完、改成正式名字后只记下路径（`platform::defer_sync`），不立即刷盘；
- 批次提交（`platform::sync_batch`，在写日志之前调用）时，用 32 个线程并行刷完
  这一批的所有文件。

日志依旧只记录已经落盘的文件，断电、被杀后的续传与"边解边删"的安全性不变。
Linux 与 macOS 的行为没有改动。

涉及文件：`src/platform/windows.rs`、`src/platform/linux.rs`、
`src/platform/macos.rs`、`src/engine.rs`（搜索 `DEFER_FILE_SYNC`）。

## ZIP 密码：导出 `zip_password_bytes`

Windows 上 ZIP 密码也试系统 ANSI 代码页的改动（xevrion/hatchzip#170）已在上游 0.1.13 合并，
这里只剩一处差别：`zip_password_bytes` 是公开的（`archive` 模块导出），OneZip 压缩 zip 时
取它的最后一个（有 ANSI 时是 ANSI），与 7-Zip 的解密一致。

涉及文件：`src/archive/zip.rs`、`src/archive/mod.rs`。

## 升级上游时

以 crates.io 上原版的旧版本为基准，对 `src` 里的文件做三方合并（旧原版、这里的副本、新原版），
`Cargo.toml`、`Cargo.toml.orig`、`.cargo_vcs_info.json` 直接用新原版的。合并后和新原版比较，
差别应当只有上面两节。
