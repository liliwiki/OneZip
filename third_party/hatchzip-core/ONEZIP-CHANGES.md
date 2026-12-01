# OneZip 对 hatchzip-core 的修改

来源：`hatchzip-core` 0.1.12 的源码（Git 标签 v0.1.12 的 `crates/core`，<https://github.com/xevrion/hatchzip>），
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

## ZIP 密码：Windows 上也试系统的 ANSI 代码页

ZIP 格式从没规定密码用什么编码。7-Zip 17.00 起在 Windows 上用系统的 ANSI 代码页解密
（中文 Windows 上是 GBK），之前用 OEM 代码页；压缩时它拒绝非 ASCII 的密码。
所以用 GBK 字节加密的包，7-Zip 能按 `密码` 打开，而原版 HatchZip 只用 UTF-8 去试，
会报"密码不对"。

改动内容按 xevrion/hatchzip#170（分支 `fix/zip-password-ansi`，df0522e）的写法合入：

- `archive::zip_password_bytes` 给出密码可能的字节，先 UTF-8、再 ANSI 代码页
  （`platform::ansi_bytes`，不做近似替换；纯 ASCII、UTF-8 代码页或两者字节相同时只有 UTF-8）；
- `check_password` 在写出任何数据之前，用最小的加密条目定下是哪一种：条目头里的校验值
  排除错的；两个都能通过时（ZipCrypto 的校验只有一个字节，约 1/256），把这个条目各解一遍、
  不写出任何东西，用 CRC 决定。超过 64 MiB 的条目不这样做，先试 UTF-8；
- 之后解压时先用定下的编码，条目头拒绝时才试另一种。

与该 PR 的差别只有一处：`zip_password_bytes` 在这里是公开的（`archive` 模块导出），
OneZip 压缩 zip 时取它的最后一个（有 ANSI 时是 ANSI），与 7-Zip 的解密一致。

涉及文件：`src/archive/zip.rs`、`src/archive/mod.rs`、`src/engine.rs`、`src/platform/mod.rs`、
`src/platform/windows.rs`、`Cargo.toml`（windows-sys 加 `Win32_Globalization`）。

上游合并 #170 并发布后，去掉这一节对应的改动。
