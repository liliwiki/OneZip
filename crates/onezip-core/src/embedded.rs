//! 藏在别的文件里的压缩包（"图种"、伪装成视频的压缩包）。
//!
//! 网盘上常见的做法：在压缩包前面拼一张图片或一段视频，名字改成 .jpg / .mp4，或者仍叫 .zip，
//! 让网盘当成图片、视频。后面还可能再拼别的数据（Lili 的样本是 MP4 + zip + 一段 RAR + 空的 `mdat`）。
//!
//! 两种找法，都不看名字：
//!
//! 1. zip 的目录在末尾，目录里记着它离 zip 开头多远，所以从末尾倒推就知道 zip 从哪开始，
//!    前面拼的是什么都没关系。
//! 2. 7z、RAR 没有这样的末尾目录。外壳是认识的格式（MP4/MOV、PNG、JPEG、GIF、BMP、
//!    RIFF 即 WebP/AVI/WAV）时，算出外壳在哪结束，紧接着（允许几 KB 垃圾字节）是 7z / RAR /
//!    zip 的开头就是它。外壳不认识时找不到藏在后面的 7z / RAR。
//!
//! 文件本身就是压缩包（开头就是压缩包标识）时不算"藏着"。

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// 外壳结束后往后找压缩包开头的范围。
const SLACK: usize = 64 << 10;
/// 外壳里最多走这么多个块（MP4 盒子、PNG 块、JPEG 段……），防止畸形文件拖太久。
const MAX_BLOCKS: usize = 1 << 16;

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

impl Kind {
    /// 对应的扩展名，给 7z.dll 挑处理器用。
    #[allow(dead_code)]
    pub(crate) fn ext(self) -> &'static str {
        match self {
            Kind::Zip => "zip",
            Kind::SevenZip => "7z",
            Kind::Rar => "rar",
        }
    }
}

const ZIP_LOCAL: &[u8] = b"PK\x03\x04";
const ZIP_CENTRAL: &[u8] = b"PK\x01\x02";
const ZIP_END: &[u8] = b"PK\x05\x06";
const ZIP64_END: &[u8] = b"PK\x06\x06";
const ZIP64_LOCATOR: &[u8] = b"PK\x06\x07";
const SEVEN_Z: &[u8] = b"7z\xBC\xAF\x27\x1C";
const RAR: &[u8] = b"Rar!\x1A\x07";

/// `path` 里藏着压缩包时返回它的位置。读不了、本身就是压缩包、或什么都没藏时返回 `None`。
pub(crate) fn find(path: &Path) -> Option<Embedded> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    find_in(&mut f, len).ok().flatten()
}

/// 文件开头就是 zip / 7z / RAR 的标识（本身是压缩包，不论名字）。
pub(crate) fn starts_as_archive(path: &Path) -> bool {
    let mut head = Vec::new();
    File::open(path).and_then(|f| f.take(8).read_to_end(&mut head)).is_ok()
        && [ZIP_LOCAL, SEVEN_Z, RAR].iter().any(|s| head.starts_with(s))
}

pub(crate) fn find_in<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<Embedded>> {
    let head = read_at(r, 0, 64.min(len) as usize)?;
    if [ZIP_LOCAL, SEVEN_Z, RAR].iter().any(|s| head.starts_with(s)) {
        return Ok(None);
    }
    if let Some(offset) = zip_by_end(r, len)? {
        return Ok(Some(Embedded { offset, kind: Kind::Zip }));
    }
    match carrier_end(r, &head, len)? {
        Some(end) if end < len => scan(r, end, len),
        _ => Ok(None),
    }
}

// ---- zip：从末尾的目录倒推 ----

/// zip 的结束记录离文件末尾最远多少：记录本身、最长的注释，再给后面拼的数据留些余地。
const END_SEARCH: u64 = 22 + 0xFFFF + (256 << 10);

/// 文件里有一个从 `offset > 0` 开始的 zip 时返回 `offset`。
fn zip_by_end<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<u64>> {
    let start = len.saturating_sub(END_SEARCH);
    let t = read_at(r, start, (len - start) as usize)?;
    // 从后往前试每一个结束记录，第一个前后对得上的就是。
    for i in (0..t.len().saturating_sub(21)).rev() {
        if !t[i..].starts_with(ZIP_END) {
            continue;
        }
        let comment = u16_at(&t, i + 20) as usize;
        if i + 22 + comment > t.len() {
            continue;
        }
        let eocd = start + i as u64;
        let (mut end_of_cd, mut cd_size, mut cd_offset) = (eocd, u32_at(&t, i + 12) as u64, u32_at(&t, i + 16) as u64);
        // ZIP64：定位记录紧挨在结束记录前，ZIP64 结束记录（不带扩展数据时 56 字节）再往前。
        if i >= 20 + 56 && t[i - 20..].starts_with(ZIP64_LOCATOR) && t[i - 76..].starts_with(ZIP64_END) {
            let z = i - 76;
            end_of_cd = start + z as u64;
            cd_size = u64_at(&t, z + 40);
            cd_offset = u64_at(&t, z + 48);
        }
        let Some(base) = end_of_cd.checked_sub(cd_size).and_then(|cd| cd.checked_sub(cd_offset)) else {
            continue;
        };
        if base == 0 {
            // 普通 zip（开头不是 PK 是因为别的原因，比如是空的或是分卷），不算藏着的。
            return Ok(None);
        }
        let cd_ok = cd_size == 0 || read_at(r, base + cd_offset, 4)? == ZIP_CENTRAL;
        if cd_ok && read_at(r, base, 4)? == ZIP_LOCAL {
            return Ok(Some(base));
        }
    }
    Ok(None)
}

// ---- 外壳在哪结束 ----

/// 认识的外壳格式在文件里结束的位置；不认识或结构不对时返回 `None`。
fn carrier_end<R: Read + Seek>(r: &mut R, head: &[u8], len: u64) -> io::Result<Option<u64>> {
    if head.len() >= 8 && &head[4..8] == b"ftyp" {
        mp4_end(r, len)
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        png_end(r, len)
    } else if head.starts_with(b"\xFF\xD8\xFF") {
        jpeg_end(r, len)
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        gif_end(r, len)
    } else if head.len() >= 14 && head.starts_with(b"BM") {
        Ok(Some(u32::from_le_bytes(head[2..6].try_into().unwrap()) as u64).filter(|&e| e >= 14 && e <= len))
    } else if head.len() >= 12 && head.starts_with(b"RIFF") {
        let size = u32::from_le_bytes(head[4..8].try_into().unwrap()) as u64;
        Ok(Some(8 + size + (size & 1)).filter(|&e| e <= len))
    } else {
        Ok(None)
    }
}

/// MP4 / MOV：顶层盒子一个接一个，走到不再是盒子的地方。
fn mp4_end<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<u64>> {
    let mut pos = 0u64;
    for _ in 0..MAX_BLOCKS {
        if pos >= len {
            return Ok(Some(pos));
        }
        let h = read_at(r, pos, 16.min(len - pos) as usize)?;
        if h.len() < 8 || !h[4..8].iter().all(|&b| b.is_ascii_alphanumeric() || b == b' ') {
            return Ok(Some(pos));
        }
        let size = match u32_be(&h, 0) as u64 {
            1 if h.len() >= 16 => u64::from_be_bytes(h[8..16].try_into().unwrap()),
            // 一直到文件末尾：后面不会有别的东西。
            0 => return Ok(Some(len)),
            s => s,
        };
        if size < 8 || size > len - pos {
            return Ok(Some(pos));
        }
        pos += size;
    }
    Ok(None)
}

/// PNG：签名后是一个个块（长度、类型、数据、CRC），到 IEND 为止。
fn png_end<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<u64>> {
    let mut pos = 8u64;
    for _ in 0..MAX_BLOCKS {
        let h = read_at(r, pos, 8.min(len.saturating_sub(pos)) as usize)?;
        if h.len() < 8 {
            return Ok(None);
        }
        let end = pos + 12 + u32_be(&h, 0) as u64;
        if end > len {
            return Ok(None);
        }
        if &h[4..8] == b"IEND" {
            return Ok(Some(end));
        }
        pos = end;
    }
    Ok(None)
}

/// JPEG：一个个段（FF xx + 长度），扫描段之后是压缩数据，里面的 FF 后面跟着 00 或 RST，
/// 直到 FF D9 结束。
fn jpeg_end<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<u64>> {
    r.seek(SeekFrom::Start(2))?;
    let mut b = BufReader::with_capacity(64 << 10, r.by_ref().take(len - 2));
    let mut pos = 2u64;
    let mut byte = |pos: &mut u64| -> io::Result<Option<u8>> {
        let mut x = [0u8];
        Ok(match b.read(&mut x)? {
            0 => None,
            _ => {
                *pos += 1;
                Some(x[0])
            }
        })
    };
    let mut pending: Option<u8> = None;
    for _ in 0..MAX_BLOCKS {
        // 下一个标记。
        let marker = match pending.take() {
            Some(m) => m,
            None => {
                if byte(&mut pos)? != Some(0xFF) {
                    return Ok(None);
                }
                let mut m = byte(&mut pos)?;
                while m == Some(0xFF) {
                    m = byte(&mut pos)?;
                }
                match m {
                    Some(m) => m,
                    None => return Ok(None),
                }
            }
        };
        match marker {
            0xD9 => return Ok(Some(pos)),
            0x01 | 0xD0..=0xD7 => continue,
            _ => {}
        }
        let (Some(hi), Some(lo)) = (byte(&mut pos)?, byte(&mut pos)?) else {
            return Ok(None);
        };
        let seg = u16::from_be_bytes([hi, lo]) as u64;
        if seg < 2 {
            return Ok(None);
        }
        for _ in 0..seg - 2 {
            if byte(&mut pos)?.is_none() {
                return Ok(None);
            }
        }
        if marker == 0xDA {
            // 压缩数据，直到一个真正的标记。
            loop {
                match byte(&mut pos)? {
                    None => return Ok(None),
                    Some(0xFF) => {
                        let mut m = byte(&mut pos)?;
                        while m == Some(0xFF) {
                            m = byte(&mut pos)?;
                        }
                        match m {
                            None => return Ok(None),
                            Some(0x00 | 0xD0..=0xD7) => {}
                            Some(m) => {
                                pending = Some(m);
                                break;
                            }
                        }
                    }
                    Some(_) => {}
                }
            }
        }
    }
    Ok(None)
}

/// GIF：头、全局调色板，之后是扩展块和图像块（都由子块组成），到 0x3B 结束。
fn gif_end<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<u64>> {
    r.seek(SeekFrom::Start(0))?;
    let mut b = BufReader::with_capacity(64 << 10, r.by_ref().take(len));
    let mut pos = 0u64;
    let mut take = |n: usize, pos: &mut u64| -> io::Result<Option<Vec<u8>>> {
        let mut v = vec![0u8; n];
        match b.read_exact(&mut v) {
            Ok(()) => {
                *pos += n as u64;
                Ok(Some(v))
            }
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(e),
        }
    };
    let palette = |flags: u8| if flags & 0x80 != 0 { 3usize << ((flags & 7) + 1) } else { 0 };
    let Some(h) = take(13, &mut pos)? else { return Ok(None) };
    if take(palette(h[10]), &mut pos)?.is_none() {
        return Ok(None);
    }
    for _ in 0..MAX_BLOCKS {
        let Some(kind) = take(1, &mut pos)? else { return Ok(None) };
        match kind[0] {
            0x3B => return Ok(Some(pos)),
            0x21 => {
                if take(1, &mut pos)?.is_none() {
                    return Ok(None);
                }
            }
            0x2C => {
                let Some(d) = take(9, &mut pos)? else { return Ok(None) };
                if take(palette(d[8]) + 1, &mut pos)?.is_none() {
                    return Ok(None);
                }
            }
            _ => return Ok(None),
        }
        // 子块：长度 + 数据，长度 0 结束。
        loop {
            let Some(n) = take(1, &mut pos)? else { return Ok(None) };
            if n[0] == 0 {
                break;
            }
            if take(n[0] as usize, &mut pos)?.is_none() {
                return Ok(None);
            }
        }
    }
    Ok(None)
}

// ---- 外壳之后找压缩包开头 ----

fn scan<R: Read + Seek>(r: &mut R, at: u64, len: u64) -> io::Result<Option<Embedded>> {
    let buf = read_at(r, at, (len - at).min(SLACK as u64) as usize)?;
    for i in 0..buf.len() {
        let rest = &buf[i..];
        let offset = at + i as u64;
        let kind = if rest.starts_with(ZIP_LOCAL) {
            Kind::Zip
        } else if rest.starts_with(RAR) && matches!(rest.get(6), Some(0) | Some(1)) {
            Kind::Rar
        } else if rest.starts_with(SEVEN_Z) && seven_z_ok(rest, len - offset) {
            Kind::SevenZip
        } else {
            continue;
        };
        return Ok(Some(Embedded { offset, kind }));
    }
    Ok(None)
}

/// 7z 起始头：签名、版本，然后是后面 20 字节的 CRC，以及尾部头的位置要落在文件里。
fn seven_z_ok(b: &[u8], room: u64) -> bool {
    if b.len() < 32 || u32::from_le_bytes(b[8..12].try_into().unwrap()) != crc32fast::hash(&b[12..32]) {
        return false;
    }
    let next = u64_at(b, 12);
    let size = u64_at(b, 20);
    32u64.checked_add(next).and_then(|e| e.checked_add(size)).is_some_and(|e| e <= room)
}

// ---- 小工具 ----

fn read_at<R: Read + Seek>(r: &mut R, at: u64, n: usize) -> io::Result<Vec<u8>> {
    r.seek(SeekFrom::Start(at))?;
    let mut buf = Vec::with_capacity(n);
    r.by_ref().take(n as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn u32_be(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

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

    fn png() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, data) in [(&b"IHDR"[..], &[0u8; 13][..]), (b"IDAT", &[0x50, 0x4B, 0x03, 0x04, 9]), (b"IEND", &[])] {
            v.extend((data.len() as u32).to_be_bytes());
            v.extend_from_slice(kind);
            v.extend_from_slice(data);
            v.extend([0xAA; 4]);
        }
        v
    }

    fn jpeg() -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 6, b'J', b'F', b'I', b'F'];
        // 扫描段：头 + 压缩数据，里面有填充的 FF 00 和 RST 标记。
        v.extend([0xFF, 0xDA, 0, 4, 1, 2]);
        v.extend([0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD3, 0x56, b'P', b'K', 3, 4]);
        v.extend([0xFF, 0xD9]);
        v
    }

    fn gif() -> Vec<u8> {
        let mut v = b"GIF89a".to_vec();
        v.extend([1, 0, 1, 0, 0x80, 0, 0]); // 全局调色板 2 色
        v.extend([0; 6]);
        v.extend([0x21, 0xF9, 4, 0, 0, 0, 0, 0]);
        v.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x4C, 0x01, 0]);
        v.push(0x3B);
        v
    }

    /// 一个只有一个文件的真 zip。
    fn zip(name: &str, data: &[u8], zip64: bool) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut out);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
                .large_file(zip64);
            z.start_file(name, opts).unwrap();
            z.write_all(data).unwrap();
            z.set_comment("SHA-256 Hash of 'x'").unwrap();
            z.finish().unwrap();
        }
        out.into_inner()
    }

    /// 一个只有起始头的 7z（尾部头为空）。
    fn seven_z() -> Vec<u8> {
        let mut v = SEVEN_Z.to_vec();
        v.extend([0, 4]);
        let tail = [0u8; 20];
        v.extend(crc32fast::hash(&tail).to_le_bytes());
        v.extend(tail);
        v
    }

    fn find(data: &[u8]) -> Option<Embedded> {
        find_in(&mut Cursor::new(data), data.len() as u64).unwrap()
    }

    fn hide(carrier: &[u8], junk: &[u8], archive: &[u8], after: &[u8]) -> (Vec<u8>, u64) {
        let mut v = carrier.to_vec();
        v.extend_from_slice(junk);
        let at = v.len() as u64;
        v.extend_from_slice(archive);
        v.extend_from_slice(after);
        (v, at)
    }

    #[test]
    fn plain_files_hide_nothing() {
        for f in [video(), png(), jpeg(), gif()] {
            assert_eq!(find(&f), None);
        }
        assert_eq!(find(&zip("a.txt", b"hi", false)), None);
        assert_eq!(find(&seven_z()), None);
        assert_eq!(find(b""), None);
        assert_eq!(find(b"plain text, PK\x03\x04 inside"), None);
    }

    #[test]
    fn zip_behind_anything_is_found_from_its_end() {
        // 外壳不认识也行，后面再拼一段 RAR 和空 mdat 也行（Lili 的样本）。
        for carrier in [video(), png(), jpeg(), gif(), b"some unknown header\x00\x01".to_vec()] {
            for zip64 in [false, true] {
                let (v, at) = hide(&carrier, &[0x96, 0x60, 0x79], &zip("课程_1.mp4", &[7; 3000], zip64), b"Rar!\x1A\x07\x01\0junk\0\0\0\x08mdat");
                assert_eq!(find(&v), Some(Embedded { offset: at, kind: Kind::Zip }), "zip64={zip64}");
            }
        }
    }

    #[test]
    fn seven_z_and_rar_after_known_carriers() {
        for carrier in [video(), png(), jpeg(), gif()] {
            let (v, at) = hide(&carrier, &[1, 2, 3], &seven_z(), b"");
            assert_eq!(find(&v), Some(Embedded { offset: at, kind: Kind::SevenZip }));
            let (v, at) = hide(&carrier, b"", b"Rar!\x1A\x07\x01\0rest", b"");
            assert_eq!(find(&v), Some(Embedded { offset: at, kind: Kind::Rar }));
        }
    }

    #[test]
    fn bmp_and_riff_by_their_size() {
        let mut bmp = b"BM".to_vec();
        bmp.extend(40u32.to_le_bytes());
        bmp.resize(40, 0);
        let (v, at) = hide(&bmp, b"", b"Rar!\x1A\x07\x00more", b"");
        assert_eq!(find(&v), Some(Embedded { offset: at, kind: Kind::Rar }));
        let mut riff = b"RIFF".to_vec();
        riff.extend(12u32.to_le_bytes());
        riff.extend(b"WEBPVP8 \0\0\0\0");
        let (v, at) = hide(&riff, b"", &seven_z(), b"");
        assert_eq!(find(&v), Some(Embedded { offset: at, kind: Kind::SevenZip }));
    }

    #[test]
    fn seven_z_needs_a_good_start_header() {
        let mut bad = seven_z();
        bad[12] ^= 1;
        let (v, _) = hide(&png(), b"", &bad, b"");
        assert_eq!(find(&v), None);
    }

    #[test]
    fn unknown_carrier_with_seven_z_is_not_found() {
        let (v, _) = hide(b"unknown header bytes", b"", &seven_z(), b"");
        assert_eq!(find(&v), None);
    }
}
