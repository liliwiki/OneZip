//! 藏在别的文件后面的压缩包。
//!
//! 网盘上常见的做法：先压缩，再在前面拼一段 MP4（`ftyp`、`mdat`、`moov`），
//! 名字改成 .mp4 或仍叫 .zip，让网盘当成视频。有的还套好几层（MP4 + zip，里面又是
//! MP4 + zip，最里面是 7z），压缩包后面再拼一段 RAR 或 bzip2 数据和一个空的 `mdat`。
//!
//! 这里只认 MP4（ISO BMFF）开头的：顺着顶层的盒子往后走，走到不再是盒子的地方，
//! 如果紧挨着（允许几 KB 的垃圾字节）是 zip / 7z / RAR 的开头，那就是藏着的压缩包。
//! 正常的视频盒子一直排到文件末尾，不会被误认。

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// 盒子链断开后往后找压缩包开头的范围。
const SLACK: usize = 64 << 10;
/// 最多走这么多个顶层盒子（正常 MP4 只有几个）。
const MAX_BOXES: usize = 256;

/// 藏着的压缩包。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Embedded {
    /// 压缩包在文件里的起点。
    pub offset: u64,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Zip,
    SevenZip,
    Rar,
}

const SIGNATURES: &[(&[u8], Kind)] = &[
    (b"PK\x03\x04", Kind::Zip),
    (b"7z\xBC\xAF\x27\x1C", Kind::SevenZip),
    (b"Rar!\x1A\x07", Kind::Rar),
];

/// `path` 是 MP4 开头、后面藏着压缩包时返回它的位置。读不了或不是这种文件时返回 `None`。
pub(crate) fn find(path: &Path) -> Option<Embedded> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    find_in(&mut f, len).ok().flatten()
}

pub(crate) fn find_in<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<Embedded>> {
    let mut pos = 0u64;
    for n in 0..MAX_BOXES {
        if pos >= len {
            // 盒子正好排到末尾：普通视频。
            return Ok(None);
        }
        let mut h = [0u8; 16];
        r.seek(SeekFrom::Start(pos))?;
        let got = read_up_to(r, &mut h)?;
        let size32 = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
        let kind = &h[4..8];
        if n == 0 && (got < 8 || kind != b"ftyp") {
            return Ok(None);
        }
        let size = match size32 {
            // 64 位长度。
            1 if got >= 16 => u64::from_be_bytes(h[8..16].try_into().unwrap()),
            // 一直到文件末尾：后面不会有别的东西。
            0 if is_box_type(kind) => return Ok(None),
            s => s,
        };
        if got < 8 || !is_box_type(kind) || size < 8 || size > len - pos {
            return if n > 0 { scan(r, pos, len) } else { Ok(None) };
        }
        pos += size;
    }
    Ok(None)
}

/// 盒子类型：四个可见的 ASCII 字符（顶层盒子不用 `©` 之类）。
fn is_box_type(t: &[u8]) -> bool {
    t.iter().all(|&b| b.is_ascii_alphanumeric() || b == b' ')
}

/// 从 `at` 起找压缩包开头。
fn scan<R: Read + Seek>(r: &mut R, at: u64, len: u64) -> io::Result<Option<Embedded>> {
    let want = (len - at).min(SLACK as u64) as usize;
    let mut buf = vec![0u8; want];
    r.seek(SeekFrom::Start(at))?;
    let got = read_up_to(r, &mut buf)?;
    let buf = &buf[..got];
    for i in 0..buf.len() {
        for (sig, kind) in SIGNATURES {
            if buf[i..].starts_with(sig) {
                return Ok(Some(Embedded {
                    offset: at + i as u64,
                    kind: *kind,
                }));
            }
        }
    }
    Ok(None)
}

fn read_up_to<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn mp4_box(t: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = ((8 + payload.len()) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(t);
        v.extend_from_slice(payload);
        v
    }

    fn video() -> Vec<u8> {
        let mut v = mp4_box(b"ftyp", b"isom\0\0\x02\0isomiso2mp41");
        v.extend(mp4_box(b"free", b""));
        v.extend(mp4_box(b"mdat", &[0x21; 5000]));
        v.extend(mp4_box(b"moov", &[0x00, 0x00, 0x00, 0x6c, b'm', b'v', b'h', b'd', 7, 7]));
        v
    }

    fn find(data: &[u8]) -> Option<Embedded> {
        find_in(&mut Cursor::new(data), data.len() as u64).unwrap()
    }

    #[test]
    fn plain_video_has_nothing() {
        assert_eq!(find(&video()), None);
    }

    #[test]
    fn zip_right_after_moov() {
        let mut v = video();
        let at = v.len() as u64;
        v.extend_from_slice(b"PK\x03\x04\x2d\0\0\0\x08\0rest of the zip");
        v.extend_from_slice(b"Rar!\x1A\x07\x01\0junk");
        v.extend(mp4_box(b"mdat", b""));
        assert_eq!(find(&v), Some(Embedded { offset: at, kind: Kind::Zip }));
    }

    #[test]
    fn junk_before_the_archive() {
        let mut v = video();
        let at = v.len() as u64;
        v.extend_from_slice(&[0x96, 0x60, 0x79, 0x40, 0x89, 0x81, 0x46, 0xD3, 0xF9, 0x56, 0xFE, 0x31]);
        v.extend_from_slice(b"7z\xBC\xAF\x27\x1C\0\x04");
        assert_eq!(find(&v), Some(Embedded { offset: at + 12, kind: Kind::SevenZip }));
    }

    #[test]
    fn not_mp4() {
        assert_eq!(find(b"PK\x03\x04 a normal zip"), None);
        assert_eq!(find(b""), None);
    }

    #[test]
    fn truncated_video_with_no_archive() {
        let mut v = video();
        v.extend_from_slice(&[0xAB; 300]);
        assert_eq!(find(&v), None);
    }
}
