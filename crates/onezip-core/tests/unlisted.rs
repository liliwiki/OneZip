//! 边解边删时，压缩包里有没列出来的内容就不能动它：否则原包删掉后，那些内容也跟着没了。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use onezip_core::{ExtractRequest, Outcome, Source};

fn extract(archive: &Path, out: &Path, keep_source: bool) -> anyhow::Result<Outcome> {
    let req = ExtractRequest {
        source: Source::Local(archive.to_path_buf()),
        output: Some(out.to_path_buf()),
        keep_free: 0,
        keep_source,
        ..Default::default()
    };
    onezip_core::extract(&req, Arc::new(|_| {}), &Arc::new(AtomicBool::new(false)), &mut |_| true)
}

fn place(name: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join(name);
    fs::write(&archive, bytes).unwrap();
    let out = dir.path().join("out");
    (dir, archive, out)
}

/// 边解边删应当报错，并且压缩包一个字节都没变。
fn refused_untouched(name: &str, bytes: &[u8]) {
    let (_dir, archive, out) = place(name, bytes);
    let result = extract(&archive, &out, false);
    assert!(result.is_err(), "{name} 应当拒绝边解边删");
    assert_eq!(fs::read(&archive).unwrap(), bytes, "{name} 不应有任何改动");
}

fn tar_of(name: &str, data: &[u8]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(data.len() as u64);
    h.set_mode(0o644);
    b.append_data(&mut h, name, data).unwrap();
    b.into_inner().unwrap()
}

#[test]
fn joined_tars() {
    let mut both = tar_of("a.txt", b"first");
    both.extend(tar_of("b.txt", b"second"));
    refused_untouched("joined.tar", &both);

    // 保留原包时照样能解出第一个。
    let (_dir, archive, out) = place("joined.tar", &both);
    extract(&archive, &out, true).unwrap();
    assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"first");
    assert_eq!(fs::read(&archive).unwrap(), both);
}

#[test]
fn zip_with_more_entries_than_it_says() {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in [("a.txt", b"one"), ("b.txt", b"two")] {
        w.start_file(name, opts).unwrap();
        w.write_all(data).unwrap();
    }
    let mut bytes = w.finish().unwrap().into_inner();
    // 结尾记录里的条目数由 2 改成 1。
    let end = bytes.len() - 22;
    assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
    bytes[end + 8] = 1;
    bytes[end + 10] = 1;
    refused_untouched("count.zip", &bytes);
}

#[test]
fn sevenz_that_says_it_is_empty() {
    // 起始头全零、校验值正确，后面却跟着数据。
    let next = [0u8; 20];
    let mut bytes = b"7z\xBC\xAF\x27\x1C\x00\x04".to_vec();
    bytes.extend(crc32fast::hash(&next).to_le_bytes());
    bytes.extend(next);
    bytes.extend([7u8; 4096]);
    refused_untouched("empty.7z", &bytes);
}

/// 有的程序给链接也写上大小（其实没有数据），后面的文件不能因此被跳过。
#[test]
fn files_after_a_link_with_a_size() {
    let mut b = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(3);
    h.set_mode(0o644);
    b.append_data(&mut h, "a.txt", &b"one"[..]).unwrap();
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Link);
    h.set_path("link.txt").unwrap();
    h.set_link_name("a.txt").unwrap();
    h.set_size(1024);
    h.set_mode(0o644);
    h.set_cksum();
    b.append(&h, std::io::empty()).unwrap();
    let mut h = tar::Header::new_gnu();
    h.set_size(3);
    h.set_mode(0o644);
    b.append_data(&mut h, "b.txt", &b"two"[..]).unwrap();
    let bytes = b.into_inner().unwrap();

    let (_dir, archive, out) = place("link.tar", &bytes);
    extract(&archive, &out, false).unwrap();
    assert_eq!(fs::read(out.join("link.txt")).unwrap(), b"one");
    assert_eq!(fs::read(out.join("b.txt")).unwrap(), b"two");
    assert!(!archive.exists());
}
