//! 压缩包旁边被人事先放好的进度文件（GHSA-4cc7-h3c8-3xm8）：本机没有开始过这次解压的记录时，
//! 即使用户指定的输出文件夹和进度文件里写的一样，也不能照着它截短压缩包、改输出文件夹里的文件。

mod common;

use std::fs;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use onezip_core::{Event, ExtractRequest, Observer, Outcome, Placement, Source};

#[test]
fn planted_progress_is_not_followed() {
    // 记录放在临时文件夹里；换一个文件夹就等于"这台电脑没有记录"。
    let state = tempfile::tempdir().unwrap();
    // SAFETY: 这个测试文件只有这一个测试，没有别的线程在读环境变量。
    unsafe { std::env::set_var("HATCHZIP_STATE_DIR", state.path().join("mine")) };

    for placement in [Placement::Smart, Placement::NewFolder] {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("many.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in common::many_files() {
            w.start_file(name, opts).unwrap();
            w.write_all(&bytes).unwrap();
        }
        w.finish().unwrap();
        let full = fs::metadata(&archive).unwrap().len();
        let out = dir.path().join("out");
        let req = ExtractRequest {
            source: Source::Local(archive.clone()),
            output: Some(out.clone()),
            placement,
            ..Default::default()
        };

        // 解到一半停下，留下进度文件。
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let observer: Observer = Arc::new(move |ev| {
            if let Event::ArchiveLeft(n) = ev
                && n < full
            {
                s.store(true, Ordering::Relaxed);
            }
        });
        let first = onezip_core::extract(&req, observer, &stop, &mut |_| true).unwrap();
        assert!(matches!(first, Outcome::Paused));

        // 换成没有记录的"另一台电脑"：同样的文件、同样的输出文件夹，必须拒绝，什么都不动。
        let len = fs::metadata(&archive).unwrap().len();
        let tree = common::read_tree(&out);
        unsafe { std::env::set_var("HATCHZIP_STATE_DIR", state.path().join("other")) };
        let go = Arc::new(AtomicBool::new(false));
        let quiet: Observer = Arc::new(|_| {});
        let err = onezip_core::extract(&req, quiet.clone(), &go, &mut |_| true).unwrap_err();
        assert!(format!("{err:#}").contains("no record of starting it"), "{err:#}");
        assert_eq!(fs::metadata(&archive).unwrap().len(), len);
        assert_eq!(common::read_tree(&out), tree);

        // 有记录的那台电脑照常继续。
        unsafe { std::env::set_var("HATCHZIP_STATE_DIR", state.path().join("mine")) };
        let second = onezip_core::extract(&req, quiet, &go, &mut |_| true).unwrap();
        assert!(matches!(second, Outcome::Finished { .. }));
        assert_eq!(common::read_tree(&out), common::many_files());
    }
}
