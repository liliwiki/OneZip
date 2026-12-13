//! 几个文件首尾相接当成一个文件读：用户自己拆开、名字又不是 `.001` / `.002` 那种的分卷。
#![cfg_attr(not(windows), allow(dead_code))]

use std::io::{self, Read, Seek, SeekFrom};

/// 依次读完每一段。
pub(crate) struct Joined<R> {
    parts: Vec<(R, u64)>,
    /// 每段在整体里的起点，最后多一个总长。
    starts: Vec<u64>,
    pos: u64,
}

impl<R: Read + Seek> Joined<R> {
    /// `parts`：每一段和它的长度。
    pub(crate) fn new(parts: Vec<(R, u64)>) -> Self {
        let mut starts = Vec::with_capacity(parts.len() + 1);
        let mut at = 0u64;
        for (_, len) in &parts {
            starts.push(at);
            at += len;
        }
        starts.push(at);
        Joined { parts, starts, pos: 0 }
    }

    pub(crate) fn len(&self) -> u64 {
        *self.starts.last().unwrap()
    }
}

impl<R: Read + Seek> Read for Joined<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.pos >= self.len() {
            return Ok(0);
        }
        // pos 落在哪一段。
        let i = self.starts.partition_point(|&s| s <= self.pos) - 1;
        let (part, len) = &mut self.parts[i];
        let inside = self.pos - self.starts[i];
        let want = (buf.len() as u64).min(*len - inside) as usize;
        part.seek(SeekFrom::Start(inside))?;
        let n = part.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "a part is shorter than when it was opened"));
        }
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for Joined<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => self.len().checked_add_signed(d),
        };
        self.pos = target.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_across_parts() {
        let parts = vec![b"hello ".to_vec(), Vec::new(), b"wor".to_vec(), b"ld".to_vec()];
        let mut j = Joined::new(parts.into_iter().map(|p| {
            let n = p.len() as u64;
            (Cursor::new(p), n)
        }).collect());
        assert_eq!(j.len(), 11);
        let mut all = String::new();
        j.read_to_string(&mut all).unwrap();
        assert_eq!(all, "hello world");
        j.seek(SeekFrom::End(-4)).unwrap();
        let mut b = [0u8; 3];
        j.read_exact(&mut b).unwrap();
        assert_eq!(&b, b"orl");
        j.seek(SeekFrom::Current(-6)).unwrap();
        let mut b = [0u8; 5];
        j.read_exact(&mut b).unwrap();
        assert_eq!(&b, b"o wor");
        assert!(j.seek(SeekFrom::Current(-100)).is_err());
    }
}
