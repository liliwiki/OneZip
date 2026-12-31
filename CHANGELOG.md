# Changelog

All notable changes to this project are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and releases use [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Security

- Updated 7-Zip's 7z.dll from 26.06 to 26.07, whose release notes say it fixes "some bugs and vulnerabilities". Its source adds checks to the parsers for SquashFS, WIM, UDF, APFS and other formats OneZip opens with it.

### Changed

- When an ISO has both Rock Ridge and Joliet names, 7z.dll 26.07 may list it by its Rock Ridge names. Finish a paused extraction of such an ISO that keeps the archive before updating, or start it again.

## [0.3.5] - 2026-12-31

### Changed

- Updated the Peel engine from 0.8.0 to 0.8.2. It includes OneZip's two fixes, for WinZip AE-2 encrypted zip entries and for 7z archives with encrypted file names (agouin/peel#34, agouin/peel#35), so OneZip no longer patches Peel's source.
- Building from source now needs Rust 1.95.

### Fixed

- Updated the HatchZip engine from 0.2.0 to 0.2.1. When extracting while deleting, some archives lost files without any error, because the archive was removed together with content that was never extracted:
  - tar files joined end to end: only the first one was extracted. Now refused, nothing modified; keeping the archive extracts the first one.
  - a zip whose index holds more entries than its end record says: the extra entries were lost. Now refused, nothing modified.
  - a 7z whose header says it is empty while the file holds data: the file was removed. Now refused as damaged, nothing modified.
  - a tar where a link or folder is given a size: the entries after it were skipped. They are now extracted.
  - a split archive whose later part is moved or unplugged during extraction: the missing bytes could be written as zeros. Extraction now stops before the archive is cut.
  - resuming after files were changed during the pause: the changed files were deleted. It now stops and names them.

## [0.3.4] - 2026-12-19

### Security

- An archive whose name is only dots before its extension no longer extracts outside its own new folder. The folder is named after the archive, so `...zip` gave `..`, the folder above, and `..zip` gave `.`, the folder the archive is in. Such archives now get a folder named `...zip-extracted`. A colon in a file name taken from a download link is replaced, so it can't point to another drive.

## [0.3.3] - 2026-12-16

### Added

- Drag to select in the browse window, with the same rules as File Explorer's details view (taken from Wine's list view control and the Files app): each row starts after a small gap on the left and ends at the last column. Dragging from empty space (the gap before the rows, the space right of the last column, or below the last item) draws a selection box over the rows it touches; Ctrl+box toggles them, Shift+box adds them, and dragging past the top or bottom edge scrolls the list. Pressing anywhere on a row selects it, and dragging a row drags the selected items out to File Explorer.
- Extract archives hidden inside other files ("图种", archives disguised as videos on cloud drives), without renaming them. Like 7-Zip, the extract items in the right-click menu now show on every file, not just archive names; OneZip looks for an archive when one is clicked and says so if there is none. A zip is found behind anything from the directory at its end; a 7z or RAR is found right after a JPEG, PNG, GIF, MP4/MOV, BMP or RIFF (WebP, AVI, WAV) file. One layer is extracted at a time: when what comes out still hides an archive, OneZip says so and leaves it to be right-clicked. "Extract then delete" and "extract while deleting" stay on archive names only.
- "Extract together as volumes" in the Windows 11 right-click menu when two or more files are selected: they are joined end to end in file name order (numbers compared by value) and extracted as one archive, for parts split by hand with names that aren't `.001` / `.part1`. The files are kept. `onezipc x first --join second third` does the same.

### Changed

- The browse window's list looks like File Explorer's details view: the same columns and widths (Name, Date modified, Type, Size), a plain header with separators and a sort arrow, 24px rows with a 4px gap, the system's file icons and type names, dates in the system's short date and time format, sizes in KB like Explorer, Explorer's hover and selection colors in light and dark mode, "This folder is empty." in an empty folder, and a status bar like "61 items | 2 items selected 69 bytes".
- Updated the HatchZip engine from 0.1.13 to 0.2.0. It fixes cases that could give wrong files or lose data: a tar holding a sparse file stored with PAX headers was extracted as its condensed data (now refused), and when extracting while deleting, a file named like the next part of a `.7z.001` or `.zip.001` set but past the archive's end was taken as a part and deleted (now refused, nothing modified), a zip whose index does not account for its bytes could be removed with nothing extracted (now refused in place), and a run whose archive was moved away before it finished was cleaned up as complete. It also reads each extracted file back before cutting the archive, and flushes files on Windows 32 at a time (xevrion/hatchzip#304), so OneZip's patched copy no longer carries its own parallel flush; only the public `zip_password_bytes` remains.

### Fixed

- A zip hidden behind a video and named `.zip` opens in the browse window and when keeping the archive, where 7z.dll used to say it doesn't recognize the file.
- When nested unpacking goes on into an inner archive, the finished task points at what came out of the innermost one, not at the deleted middle archive.

## [0.3.2] - 2026-12-05

### Added

- Update notices follow the interface language: the release notes of a new version are shown in Chinese or English to match OneZip's language. The release body is the English notes (`docs/release-notes/v<version>-en.md`) with a "简体中文 →" link; OneZip in Chinese downloads `v<version>-zh-CN.md` from the repository and falls back to the release body if it can't. When the GitHub API can't be reached, the notes are also downloaded from the repository. The release title is the tag.

### Changed

- Updated the HatchZip engine from 0.1.12 to 0.1.13. Its ZIP password change (xevrion/hatchzip#170), which OneZip carried in its patched copy, is now upstream; the patched copy only keeps the parallel flush on Windows and the public `zip_password_bytes`.

### Fixed

- A zip inside a folder whose name looks like a tar archive (such as `backup.tar.old\photos.zip`) is no longer taken for tar when extracting while deleting; the zip signature decides, and `photos.tar.zip` opens as a zip.
- An interrupted extraction resumes when the archive is opened through a path in another letter case.
- Sizes just under a unit boundary show as 1.0 MB, not 1000.0 KB, in the progress and browse windows.
- Characters with many strokes, such as 缩, were drawn a pixel or two shorter than their neighbours in every window: femtovg, which Slint draws with, ran Microsoft YaHei's TrueType hinting and squashed them. A modified copy in `third_party/femtovg` draws glyphs without hinting. All windows and the installer use Microsoft YaHei UI, so Chinese punctuation and Latin letters match the Chinese text.

## [0.3.1] - 2026-12-01

### Changed

- Updated the HatchZip engine from 0.1.10 to 0.1.12.

### Fixed

- After a wrong password, the password prompt opens again for small archives too. Before, the task could stay at "Password required" until the password was entered from the task list.
- Closing the password prompt with the title bar's X no longer keeps it from opening for the next encrypted archive.
- Some zip files encrypted with a non-ASCII password no longer report a wrong password for the right one.
- Settings pages no longer need horizontal scrolling: long text wraps to the window's width. In a small window the navigation shrinks to icons, and the window can be made smaller than before.
- Windows that don't fit on the screen (low resolution or high display scaling) open at a size that fits, inside the work area.
- The confirmation before "Extract while deleting the archive" no longer says extracted parts are removed right away: they are removed in batches, and with plenty of free space possibly only at the end.
- In the confirmation before "Extract while deleting the archive", the heading sits right next to the warning icon instead of leaving a wide gap.

### Security

- Progress files planted next to an archive are no longer followed when a destination folder is given ("Extract to…" or `-o`) unless this computer recorded starting that extraction. Before, a planted file could make OneZip truncate the archive and overwrite files in that folder ([GHSA-4cc7-h3c8-3xm8](https://github.com/xevrion/hatchzip/security/advisories/GHSA-4cc7-h3c8-3xm8)).

## [0.3.0] - 2026-11-26

### Added

- English interface. The main window, settings, dialogs, context menu, file association names, installer, command line, and error messages are all translated. By default OneZip follows the Windows display language: Chinese (Simplified or Traditional) shows Chinese, every other language shows English. Settings → General → Language picks Follow Windows, 简体中文, or English, and the change applies at once.

## [0.2.0] - 2026-11-26

### Added

- Archive browser window, in the style of 7-Zip's file manager: open an archive with "Open archive…" in the main window or by double-clicking it, go through its folders, open a file with its default program, extract the selected items or everything, and drag items straight into Explorer. Archives with encrypted file names ask for the password first.
- File associations: Settings → File associations lets you choose which archive and disk image types open in OneZip when double-clicked. OneZip registers itself under "Default apps", remembers each type's previous handler and restores it when the association is removed or OneZip is uninstalled. Windows asks the user to confirm the new default; the page lists the types it hasn't confirmed yet and opens the Windows settings page.
- Saved passwords: the password prompt has "Remember this password". Saved passwords are encrypted with Windows DPAPI for the current user and tried automatically before OneZip asks. Settings → Passwords adds, deletes, and shows them; showing them requires Windows Hello or the Windows sign-in password. Uninstalling can delete them together with the settings.
- "Ask every time" for files that already exist: before extracting, one window lists the files with the same names and offers to keep both (rename the new ones), replace all, or skip all.

### Changed

- Compression to 7z and zip goes through 7-Zip's 7z.dll, with the same encoder and multi-threading as 7-Zip.
### Fixed

- Smart extraction while downloading wrapped an archive's single top-level folder in an extra folder named after the archive (for example `Downloads\pack\data\` instead of `Downloads\data\`). OneZip can't see an archive's contents before downloading it, so it now extracts into that new folder and, when only one item came out, moves it up into the save folder. In-place smart extraction of local tar.zst, tar.lz4, .zst, and .lz4 archives had the same problem and is fixed the same way.

## [0.1.0] - 2026-11-26

First release.

### Added

- One engine over HatchZip (local in-place extraction) and Peel (extract while downloading), with smart placement, nested archive unpacking, listing, testing, and resume after interruption.
- RAR extraction through HatchZip's UnRAR support: RAR5 and RAR4, volumes, passwords, and encrypted file names.
- Extraction of iso, udf, wim, esd, cab, arj, lzh, dmg, vhd, vhdx, vmdk, vdi, qcow2, msi, chm, cpio, rpm, deb, xar, squashfs, hfs, apfs, and more through 7-Zip's 7z.dll (26.06).
- In-place extraction for iso (ISO9660, Joliet, UDF), wim/esd, cab, arj, and lzh: OneZip reads each format's layout, checks it against 7z.dll, and frees the archive's space batch by batch with resume after interruption. The context menu offers it only for formats that support it.
- Extract while downloading for every supported format: the 7z.dll formats download into a sparse file in parallel, extract as the data arrives, and release it as they go; zip, 7z, and rar from a URL accept passwords.
- Compression to 7z, zip, tar.zst, tar.xz, and tar.gz, with AES-256 for 7z and zip. Multi-threaded 7z and tar.xz report real progress and stop promptly when cancelled.
- Checksums: CRC-32, CRC-64, MD5, SHA-1, SHA-256, and SHA-512 for files and folders.
- `OneZip.exe` window with a task queue, pause and resume, password prompts, and compression options.
- Progress windows for context menu operations, in the style of 7-Zip; they close when the work is done.
- Windows 11 first-level context menu through a sparse package and `IExplorerCommand`, with the classic menu on Windows 10.
- `onezipc.exe` command line.
- `OneZip-<version>-Setup.exe` installer that installs by itself, without PowerShell scripts: per user, choice of install folder, no administrator rights except for protected folders and for trusting the sparse package certificate once on Windows 11. The install folder holds only the program, `uninstall.exe`, and `licenses\`; the list of installed files is kept in the registry, so an upgrade removes files the old version left behind and uninstalling removes only what was installed. Uninstalling asks for confirmation and whether to delete the settings too.
- "Extract, then delete the archive": deletes the archive, every volume of a split archive, only after the whole extraction succeeded, to the Recycle Bin by default. The in-place mode is now called "extract while deleting the archive" and explains its risk in a confirmation window before it starts.
- Settings window with General, Extract, Compress, Context menu, Updates, and About pages, including light and dark themes and per-item control of the context menu.
- Automatic and manual update checks against GitHub releases; "Update now" verifies the installer's SHA-256, installs over the current version, and reopens OneZip.
- Error log in `%LOCALAPPDATA%\OneZip\onezip.log`, and "Report a problem", which opens a prefilled GitHub issue.
- `packaging/release.ps1`, which checks, packages, and uploads a release from the maintainer's machine.
- Context menu regression tests driven by UI Automation.

### Changed

- Modified copy of hatchzip-core: on Windows, extracted files are flushed to disk in parallel per batch. Extracting 30,000 small files went from about 150 s to 26 s.
- Extraction that keeps the archive hands zip, 7z, and rar to 7z.dll, as fast as 7-Zip.
- Zip passwords with non-ASCII characters are encoded in the system code page, as 7-Zip does, so 7-Zip opens OneZip's encrypted zips; extraction accepts both that and UTF-8.
- The GitHub workflow only runs clippy and the tests; releases are built and uploaded locally so the sparse package keeps the same signing certificate.
- Modified copy of Peel 0.8.0: WinZip AE-2 encrypted zip entries no longer fail the CRC check, and 7z archives with encrypted file names decrypt their header.
- Modified copy of lzma-rust2 0.23: the multi-threaded encoders report progress and honour cancellation.

[Unreleased]: https://github.com/liliwiki/OneZip/compare/v0.3.5...HEAD
[0.3.5]: https://github.com/liliwiki/OneZip/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/liliwiki/OneZip/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/liliwiki/OneZip/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/liliwiki/OneZip/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/liliwiki/OneZip/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/liliwiki/OneZip/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/liliwiki/OneZip/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/liliwiki/OneZip/releases/tag/v0.1.0
