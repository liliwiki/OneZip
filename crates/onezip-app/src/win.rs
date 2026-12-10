//! 和 Windows 窗口管理打交道的小工具。
//!
//! 右键菜单启动的 OneZip 不是前台进程，Windows 默认不让它把窗口放到最前面，
//! 结果窗口（例如"添加到压缩包"对话框）被压在资源管理器后面，看起来像"什么都没发生"。
//! 这里负责：把窗口提到最前、让对话框归属主窗口（始终在主窗口之上），
//! 以及把前台权限转交给已在运行的实例。

use std::time::Duration;

use slint::ComponentHandle;

#[cfg(windows)]
mod imp {
    use onezip_i18n::t;
    use std::ffi::c_void;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, BringWindowToTop, GWLP_HWNDPARENT,
        GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsZoomed,
        SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow,
        SetWindowLongPtrW, SetWindowPos, ShowWindow,
    };

    pub fn hwnd(window: &slint::Window) -> Option<HWND> {
        let handle = window.window_handle();
        let raw = handle.window_handle().ok()?.as_raw();
        match raw {
            RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut c_void)),
            _ => None,
        }
    }

    pub fn bring_to_front(window: &slint::Window) {
        let Some(h) = hwnd(window) else { return };
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            // 先暂时置顶再取消：即使拿不到键盘焦点，窗口也一定看得见。
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);

            // 借用当前前台线程的输入状态，SetForegroundWindow 才会生效。
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, None);
            let me = GetCurrentThreadId();
            let attached = fg_thread != 0
                && fg_thread != me
                && AttachThreadInput(me, fg_thread, true).as_bool();
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            if attached {
                let _ = AttachThreadInput(me, fg_thread, false);
            }
        }
    }

    /// 让 `child` 归属 `owner`：始终显示在 owner 之上，不单独占任务栏按钮。
    pub fn set_owner(child: &slint::Window, owner: &slint::Window) {
        let (Some(c), Some(o)) = (hwnd(child), hwnd(owner)) else {
            return;
        };
        unsafe {
            SetWindowLongPtrW(c, GWLP_HWNDPARENT, o.0 as isize);
        }
    }

    /// 把 `child` 放到 `owner` 正中（不改大小）。
    pub fn center_on(child: &slint::Window, owner: &slint::Window) {
        let (Some(c), Some(o)) = (hwnd(child), hwnd(owner)) else {
            return;
        };
        let mut cr = RECT::default();
        let mut or = RECT::default();
        unsafe {
            if GetWindowRect(c, &mut cr).is_err() || GetWindowRect(o, &mut or).is_err() {
                return;
            }
            let (cw, ch) = (cr.right - cr.left, cr.bottom - cr.top);
            let x = or.left + ((or.right - or.left) - cw) / 2;
            let y = or.top + ((or.bottom - or.top) - ch) / 2;
            let _ = SetWindowPos(c, None, x, y.max(0), 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        }
    }

    /// 窗口超出屏幕（去掉任务栏）时缩小并移进来：屏幕分辨率低或缩放大时，默认大小可能放不下。
    pub fn fit_to_screen(window: &slint::Window) {
        let Some(h) = hwnd(window) else { return };
        unsafe {
            if IsIconic(h).as_bool() || IsZoomed(h).as_bool() {
                return;
            }
            let mut r = RECT::default();
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetWindowRect(h, &mut r).is_err()
                || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
            {
                return;
            }
            let (x, y, w, h_) = super::fit((r.left, r.top, r.right, r.bottom), {
                let a = info.rcWork;
                (a.left, a.top, a.right, a.bottom)
            });
            if (x, y, w, h_) != (r.left, r.top, r.right - r.left, r.bottom - r.top) {
                let _ = SetWindowPos(h, None, x, y, w, h_, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    pub fn allow_any_foreground() {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
    }

    /// 用默认程序打开链接、文件夹或文件（浏览器、资源管理器）。
    pub fn shell_open(target: &str) {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, w};
        unsafe {
            ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL);
        }
    }

    /// 把文件移到回收站，不弹任何确认或进度框。
    pub fn recycle(paths: &[std::path::PathBuf]) -> std::io::Result<()> {
        use windows::Win32::UI::Shell::{
            FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
        };
        use windows::core::PCWSTR;
        if paths.is_empty() {
            return Ok(());
        }
        // 多个路径用 \0 隔开，最后再多一个 \0。
        let mut from: Vec<u16> = Vec::new();
        for p in paths {
            let abs = std::path::absolute(p)?;
            from.extend(abs.as_os_str().to_string_lossy().encode_utf16());
            from.push(0);
        }
        from.push(0);
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(from.as_ptr()),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
            ..Default::default()
        };
        let code = unsafe { SHFileOperationW(&mut op) };
        if code != 0 {
            return Err(std::io::Error::other(t!("移到回收站失败（错误 {}）", format!("{:#x}", code))));
        }
        if op.fAnyOperationsAborted.as_bool() {
            return Err(std::io::Error::other(t!("移到回收站被中止")));
        }
        Ok(())
    }

    /// 如 `Windows 11 24H2（26100）`，报告问题时用。
    pub fn windows_version() -> String {
        use winreg::RegKey;
        use winreg::enums::HKEY_LOCAL_MACHINE;
        let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
            return t!("未知").into();
        };
        let build: String = k.get_value("CurrentBuild").unwrap_or_default();
        let display: String = k.get_value("DisplayVersion").unwrap_or_default();
        let major = if build.parse::<u32>().unwrap_or(0) >= 22000 { "Windows 11" } else { "Windows 10" };
        t!("{} {}（{}）", major, display, build)
    }

    /// 把文本放进剪贴板。
    pub fn set_clipboard(text: &str) -> bool {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;

        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(None).is_err() {
                return false;
            }
            let ok = (|| -> Option<()> {
                EmptyClipboard().ok()?;
                let mem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
                let ptr = GlobalLock(mem) as *mut u16;
                if ptr.is_null() {
                    return None;
                }
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(mem);
                // 成功后内存归剪贴板所有，不能再释放。
                SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).ok()?;
                Some(())
            })()
            .is_some();
            let _ = CloseClipboard();
            ok
        }
    }
}

#[cfg(windows)]
mod drag {
    //! 把文件拖到资源管理器（或任何接受文件拖放的程序）。

    use std::path::PathBuf;

    use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK};
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize};
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{BHID_DataObject, ILCreateFromPathW, ILFree, IShellItemArray, SHCreateShellItemArrayFromIDLists};
    use windows::core::{BOOL, HRESULT, HSTRING};
    use windows_core::implement;

    #[implement(IDropSource)]
    struct Source;

    impl IDropSource_Impl for Source_Impl {
        fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if escape.as_bool() {
                DRAGDROP_S_CANCEL
            } else if keys.0 & MK_LBUTTON.0 == 0 {
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }
        fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// 开始拖放这些文件（都在同一个文件夹里），直到松开鼠标才返回。
    pub fn drag_files(paths: &[PathBuf]) -> windows::core::Result<()> {
        unsafe {
            let _ = OleInitialize(None);
            let pidls: Vec<*mut ITEMIDLIST> =
                paths.iter().map(|p| ILCreateFromPathW(&HSTRING::from(p.as_path()))).filter(|p| !p.is_null()).collect();
            let r = (|| {
                let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
                let items: IShellItemArray = SHCreateShellItemArrayFromIDLists(&list)?;
                let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
                let source: IDropSource = Source.into();
                let mut effect = DROPEFFECT(0);
                DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect).ok()
            })();
            for p in pidls {
                ILFree(Some(p));
            }
            r
        }
    }
}

#[cfg(windows)]
pub use drag::drag_files;

/// 本地时间，按系统的短日期 + 短时间格式（和资源管理器的"修改日期"一样，如 `2026/12/10 20:27`）。
#[cfg(windows)]
pub fn local_time(t: std::time::SystemTime) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    use windows::core::PCWSTR;
    let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) else { return String::new() };
    let ft = d.as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
        let (mut date, mut time) = ([0u16; 64], [0u16; 64]);
        let n = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&local), PCWSTR::null(), Some(&mut date), PCWSTR::null());
        let m = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&local), PCWSTR::null(), Some(&mut time));
        if n <= 1 || m <= 1 {
            return format!("{}/{}/{} {}:{:02}", local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute);
        }
        format!(
            "{} {}",
            String::from_utf16_lossy(&date[..n as usize - 1]),
            String::from_utf16_lossy(&time[..m as usize - 1])
        )
    }
}

#[cfg(not(windows))]
pub fn local_time(_t: std::time::SystemTime) -> String {
    String::new()
}

/// 资源管理器里显示文件的样子：类型名、小图标、大小的写法。都按扩展名问系统（文件不用真的存在）。
#[cfg(windows)]
pub mod shell {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HGDIOBJ, ReleaseDC,
    };
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
    use windows::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
        StrFormatByteSizeW, StrFormatKBSizeW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    use windows::core::{HSTRING, PCWSTR};

    fn info(name: &str, dir: bool, flags: windows::Win32::UI::Shell::SHGFI_FLAGS) -> Option<SHFILEINFOW> {
        let attr = if dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        let path = HSTRING::from(name);
        let mut fi = SHFILEINFOW::default();
        let r = unsafe {
            SHGetFileInfoW(
                PCWSTR(path.as_ptr()),
                attr,
                Some(&mut fi),
                size_of::<SHFILEINFOW>() as u32,
                flags | SHGFI_USEFILEATTRIBUTES,
            )
        };
        (r != 0).then_some(fi)
    }

    fn text(buf: &[u16]) -> String {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }

    /// "类型"列的文字，如"文本文档"、"文件夹"。
    pub fn type_name(name: &str, dir: bool) -> Option<String> {
        let fi = info(name, dir, SHGFI_TYPENAME)?;
        Some(text(&fi.szTypeName)).filter(|s| !s.is_empty())
    }

    /// 16px 的小图标：(宽, 高, RGBA 像素)。
    pub fn small_icon(name: &str, dir: bool) -> Option<(u32, u32, Vec<u8>)> {
        let fi = info(name, dir, SHGFI_ICON | SHGFI_SMALLICON)?;
        if fi.hIcon.is_invalid() {
            return None;
        }
        let pixels = unsafe {
            let mut ii = ICONINFO::default();
            let r = GetIconInfo(fi.hIcon, &mut ii).ok().and_then(|_| {
                let color = bits(ii.hbmColor)?;
                // 没有 alpha 的旧图标：按掩码补上
                if color.2.chunks(4).all(|p| p[3] == 0) {
                    let mask = bits(ii.hbmMask);
                    let mut c = color;
                    for (i, p) in c.2.chunks_mut(4).enumerate() {
                        let transparent = mask.as_ref().is_some_and(|m| m.2.get(i * 4).is_some_and(|&v| v != 0));
                        p[3] = if transparent { 0 } else { 255 };
                    }
                    Some(c)
                } else {
                    Some(color)
                }
            });
            if !ii.hbmColor.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
            }
            if !ii.hbmMask.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
            }
            let _ = DestroyIcon(fi.hIcon);
            r
        }?;
        Some(pixels)
    }

    /// 位图 → (宽, 高, RGBA)，从上到下。
    unsafe fn bits(bmp: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        if bmp.is_invalid() {
            return None;
        }
        unsafe {
            let dc = GetDC(None);
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            // 先问尺寸
            if GetDIBits(dc, bmp, 0, 0, None, &mut bi, DIB_RGB_COLORS) == 0 {
                ReleaseDC(None, dc);
                return None;
            }
            let (w, h) = (bi.bmiHeader.biWidth, bi.bmiHeader.biHeight.abs());
            if w <= 0 || h <= 0 {
                ReleaseDC(None, dc);
                return None;
            }
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB.0;
            bi.bmiHeader.biHeight = -h; // 从上到下
            bi.bmiHeader.biPlanes = 1;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            if lines == 0 {
                return None;
            }
            // BGRA → RGBA
            for p in buf.chunks_mut(4) {
                p.swap(0, 2);
            }
            Some((w as u32, h as u32, buf))
        }
    }

    /// "大小"列的写法：一律 KB，往上取整，有千位分隔（如 `1 KB`、`1,024 KB`）。
    pub fn kb_size(bytes: u64) -> String {
        let mut buf = [0u16; 64];
        unsafe { StrFormatKBSizeW(bytes as i64, &mut buf) };
        text(&buf)
    }

    /// 状态栏里选中项的总大小（如 `69 字节`、`25.8 KB`、`1.00 MB`）。
    pub fn byte_size(bytes: u64) -> String {
        let mut buf = [0u16; 64];
        unsafe { StrFormatByteSizeW(bytes as i64, &mut buf) };
        text(&buf)
    }
}

/// 不是 Windows 时（只用来开发、测试）的近似写法。
#[cfg(not(windows))]
pub mod shell {
    use onezip_i18n::t;

    pub fn type_name(name: &str, dir: bool) -> Option<String> {
        if dir {
            return Some(t!("文件夹").to_string());
        }
        Some(match name.rsplit_once('.') {
            Some((_, ext)) if !ext.is_empty() => t!("{} 文件", ext.to_uppercase()),
            _ => t!("文件").to_string(),
        })
    }

    pub fn small_icon(_name: &str, _dir: bool) -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    pub fn kb_size(bytes: u64) -> String {
        super::kb_text(bytes)
    }

    pub fn byte_size(bytes: u64) -> String {
        onezip_core::human(bytes)
    }
}

/// `StrFormatKBSize` 的写法：KB，往上取整，千位加逗号。
#[cfg_attr(windows, allow(dead_code))]
fn kb_text(bytes: u64) -> String {
    let kb = bytes.div_ceil(1024).to_string();
    let mut out = String::new();
    for (i, c) in kb.chars().enumerate() {
        if i > 0 && (kb.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out + " KB"
}

#[cfg(not(windows))]
pub fn drag_files(_paths: &[std::path::PathBuf]) -> anyhow::Result<()> {
    anyhow::bail!(onezip_i18n::t!("只支持 Windows"))
}

#[cfg(not(windows))]
mod imp {
    use onezip_i18n::t;
    pub fn bring_to_front(_window: &slint::Window) {}
    pub fn set_owner(_child: &slint::Window, _owner: &slint::Window) {}
    pub fn center_on(_child: &slint::Window, _owner: &slint::Window) {}
    pub fn fit_to_screen(_window: &slint::Window) {}
    pub fn allow_any_foreground() {}
    pub fn set_clipboard(_text: &str) -> bool {
        false
    }
    pub fn shell_open(_target: &str) {}
    pub fn recycle(paths: &[std::path::PathBuf]) -> std::io::Result<()> {
        paths.iter().try_for_each(std::fs::remove_file)
    }
    pub fn windows_version() -> String {
        t!("未知").into()
    }
}

#[cfg(windows)]
pub use imp::hwnd;
pub use imp::{
    allow_any_foreground, bring_to_front, center_on, fit_to_screen, recycle, set_clipboard, set_owner, shell_open, windows_version,
};

/// 窗口 `r` 放进工作区 `area` 后的 (x, y, 宽, 高)；两者都是 (左, 上, 右, 下)。放得下就不动。
#[cfg(any(windows, test))]
fn fit(r: (i32, i32, i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let w = (r.2 - r.0).min(area.2 - area.0);
    let h = (r.3 - r.1).min(area.3 - area.1);
    let x = r.0.min(area.2 - w).max(area.0);
    let y = r.1.min(area.3 - h).max(area.1);
    (x, y, w, h)
}

/// 显示并提到最前。窗口可能要等事件循环跑一轮才真正创建，所以稍后再提一次。
pub fn present<C: ComponentHandle + 'static>(component: &C) {
    // 已经开着的窗口可能是用户自己放到屏幕边上的，不去动它。
    let first = !component.window().is_visible();
    let _ = component.show();
    if first {
        fit_to_screen(component.window());
    }
    bring_to_front(component.window());
    let weak = component.as_weak();
    slint::Timer::single_shot(Duration::from_millis(60), move || {
        if let Some(c) = weak.upgrade() {
            if first {
                fit_to_screen(c.window());
            }
            bring_to_front(c.window());
        }
    });
}

/// 显示一个归属 `owner` 的对话框并提到最前。
pub fn present_owned<C: ComponentHandle + 'static, O: ComponentHandle + 'static>(
    dialog: &C,
    owner: &O,
) {
    let _ = dialog.show();
    set_owner(dialog.window(), owner.window());
    center_on(dialog.window(), owner.window());
    fit_to_screen(dialog.window());
    bring_to_front(dialog.window());
    let d = dialog.as_weak();
    let o = owner.as_weak();
    slint::Timer::single_shot(Duration::from_millis(60), move || {
        if let (Some(d), Some(o)) = (d.upgrade(), o.upgrade()) {
            set_owner(d.window(), o.window());
            center_on(d.window(), o.window());
            fit_to_screen(d.window());
            bring_to_front(d.window());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn kb_sizes_round_up_like_explorer() {
        assert_eq!(super::kb_text(0), "0 KB");
        assert_eq!(super::kb_text(15), "1 KB");
        assert_eq!(super::kb_text(1025), "2 KB");
        assert_eq!(super::kb_text(1 << 20), "1,024 KB");
        assert_eq!(super::kb_text(1 << 30), "1,048,576 KB");
    }

    #[test]
    fn windows_are_kept_inside_the_work_area() {
        let area = (0, 0, 960, 500);
        assert_eq!(fit((100, 50, 700, 400), area), (100, 50, 600, 350), "放得下：不动");
        assert_eq!(fit((500, 200, 1100, 550), area), (360, 150, 600, 350), "超出右下：移进来");
        assert_eq!(fit((40, -60, 1000, 600), area), (0, 0, 960, 500), "太大：缩到工作区大小");
        assert_eq!(fit((-2000, -900, -1400, -500), (-1920, -1080, 0, -40)), (-1920, -900, 600, 400), "左边的副屏");
    }
}
