//! ZIP tanpa kompresi yang ditulis sambil dikirim (tidak ada file sementara).
//!
//! Ukuran akhirnya diketahui sejak awal, jadi HP bisa menampilkan persen unduhan. CRC dihitung tepat
//! sebelum tiap file dikirim; hasilnya ZIP biasa yang dipahami semua pembaca, tanpa ZIP64.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::WindowsProgramming::FileTimeToDosDateTime;

const LOCAL: u64 = 30;
const CENTRAL: u64 = 46;
const END: u64 = 22;
/// Nama UTF-8.
const FLAGS: u16 = 1 << 11;
const VERSION: u16 = 20;

#[derive(Clone, Debug)]
pub struct Entry {
    /// Nama di dalam ZIP, memakai `/`; folder berakhiran `/`.
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    /// (jam, tanggal) format DOS.
    time: (u16, u16),
}

impl Entry {
    fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    /// Lebih dari 4 GB atau 65 ribu isi: butuh ZIP64, yang tidak didukung semua aplikasi HP.
    TooBig,
    Unreadable,
}

fn dos_time(written: u64) -> (u16, u16) {
    let utc = FILETIME {
        dwLowDateTime: written as u32,
        dwHighDateTime: (written >> 32) as u32,
    };
    let mut local = FILETIME::default();
    let (mut date, mut time) = (0u16, 0u16);
    unsafe {
        if FileTimeToLocalFileTime(&utc, &mut local).is_err()
            || FileTimeToDosDateTime(&local, &mut date, &mut time).is_err()
        {
            return (0, 0x21); // 1 Januari 1980
        }
    }
    (time, date)
}

/// Kumpulkan `path` (file atau folder beserta isinya) sebagai `name` di dalam ZIP.
pub fn collect(path: &Path, name: &str, out: &mut Vec<Entry>) -> Result<(), Problem> {
    let meta = std::fs::metadata(path).map_err(|_| Problem::Unreadable)?;
    let dir = meta.is_dir();
    if out.len() >= u16::MAX as usize - 1 {
        return Err(Problem::TooBig);
    }
    out.push(Entry {
        name: if dir { format!("{name}/") } else { name.to_string() },
        path: path.to_path_buf(),
        size: if dir { 0 } else { meta.len() },
        time: dos_time(meta.last_write_time()),
    });
    if dir {
        for item in std::fs::read_dir(path).map_err(|_| Problem::Unreadable)? {
            let item = item.map_err(|_| Problem::Unreadable)?;
            // Symlink dan junction bisa menunjuk ke luar folder ini atau berputar: tidak diikuti.
            if item.file_type().map_err(|_| Problem::Unreadable)?.is_symlink() {
                continue;
            }
            let inner = format!("{name}/{}", item.file_name().to_string_lossy());
            collect(&item.path(), &inner, out)?;
        }
    }
    Ok(())
}

/// Ukuran ZIP jadi, atau `TooBig`.
pub fn size(entries: &[Entry]) -> Result<u64, Problem> {
    let mut total = END;
    for e in entries {
        if e.name.len() > u16::MAX as usize {
            return Err(Problem::TooBig);
        }
        total += LOCAL + CENTRAL + 2 * e.name.len() as u64 + e.size;
    }
    if total >= u32::MAX as u64 || entries.len() >= u16::MAX as usize {
        return Err(Problem::TooBig);
    }
    Ok(total)
}

/// Salin tepat `len` byte; file yang menyusut sejak dibagikan dianggap gagal.
pub fn copy_exact(from: &mut impl Read, to: &mut impl Write, mut len: u64) -> io::Result<()> {
    let mut buffer = vec![0u8; 256 * 1024];
    while len > 0 {
        let want = buffer.len().min(usize::try_from(len).unwrap_or(usize::MAX));
        let n = from.read(&mut buffer[..want])?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        to.write_all(&buffer[..n])?;
        len -= n as u64;
    }
    Ok(())
}

struct Crc(crc32fast::Hasher);

impl Write for Crc {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.update(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn put16(out: &mut Vec<u8>, values: &[u16]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn put32(out: &mut Vec<u8>, values: &[u32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Tulis seluruh ZIP; panjangnya persis [`size`].
pub fn write(entries: &[Entry], out: &mut impl Write) -> io::Result<()> {
    let mut central = Vec::new();
    let mut offset = 0u64;
    for e in entries {
        let mut file = if e.is_dir() {
            None
        } else {
            Some(File::open(&e.path)?)
        };
        let mut crc = 0;
        if e.size > 0 {
            let mut hasher = Crc(crc32fast::Hasher::new());
            copy_exact(&mut File::open(&e.path)?, &mut hasher, e.size)?;
            crc = hasher.0.finalize();
        }
        let len = e.size as u32;
        let name = e.name.as_bytes();
        let mut header = Vec::with_capacity(LOCAL as usize + name.len());
        put32(&mut header, &[0x0403_4b50]);
        put16(&mut header, &[VERSION, FLAGS, 0, e.time.0, e.time.1]);
        put32(&mut header, &[crc, len, len]);
        put16(&mut header, &[name.len() as u16, 0]);
        header.extend_from_slice(name);
        out.write_all(&header)?;
        if let Some(file) = &mut file {
            copy_exact(file, out, e.size)?;
        }

        put32(&mut central, &[0x0201_4b50]);
        put16(&mut central, &[VERSION, VERSION, FLAGS, 0, e.time.0, e.time.1]);
        put32(&mut central, &[crc, len, len]);
        put16(&mut central, &[name.len() as u16, 0, 0, 0, 0]);
        put32(&mut central, &[if e.is_dir() { 0x10 } else { 0 }, offset as u32]);
        central.extend_from_slice(name);
        offset += header.len() as u64 + e.size;
    }
    let count = entries.len() as u16;
    let central_len = central.len() as u32;
    put32(&mut central, &[0x0605_4b50]);
    put16(&mut central, &[0, 0, count, count]);
    put32(&mut central, &[central_len, offset as u32]);
    put16(&mut central, &[0]);
    out.write_all(&central)
}
