//! Safe, streaming extraction of the AirDrop `/Upload` payload.
//!
//! The body is a gzip-compressed CPIO archive (TN-RES-002 S4). Both CPIO
//! variants are accepted: "odc" (`070707`, what libarchive writes for
//! "cpio") and "newc" (`070701`/`070702`). Which one current iOS sends is
//! still to be confirmed in E5.
//!
//! The archive comes from a stranger in radio range (TN-SEC-001), so:
//! - only regular files and directories are created; symlinks, devices,
//!   FIFOs and hard links are refused;
//! - every path is relative, without `..`, and lands under `dest`;
//! - files are created with `O_NOFOLLOW | O_EXCL`, never overwritten;
//! - entry count, per-file size and total size are capped, and the caps
//!   are enforced while streaming, before data is written.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;

const S_IFMT: u32 = 0o170000;
const S_IFREG: u32 = 0o100000;
const S_IFDIR: u32 = 0o040000;
const TRAILER: &str = "TRAILER!!!";
const MAX_NAME: usize = 4096;

/// Caps applied while extracting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_file_bytes: 16 << 30,
            max_total_bytes: 32 << 30,
        }
    }
}

#[derive(Debug)]
pub enum ArchiveError {
    Io(io::Error),
    BadMagic([u8; 6]),
    BadHeader(&'static str),
    UnsafePath(String),
    UnsupportedType {
        name: String,
        mode: u32,
    },
    LimitExceeded(&'static str),
    AlreadyExists(String),
    /// The stream ended before the `TRAILER!!!` entry.
    Truncated,
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::BadMagic(m) => write!(f, "not a CPIO archive (magic {m:02x?})"),
            Self::BadHeader(w) => write!(f, "malformed CPIO header: {w}"),
            Self::UnsafePath(p) => write!(f, "unsafe path in archive: {p:?}"),
            Self::UnsupportedType { name, mode } => {
                write!(f, "refusing entry {name:?} of type {:o}", mode & S_IFMT)
            }
            Self::LimitExceeded(w) => write!(f, "archive exceeds limit: {w}"),
            Self::AlreadyExists(p) => write!(f, "duplicate entry: {p:?}"),
            Self::Truncated => f.write_str("archive truncated before trailer"),
        }
    }
}

impl std::error::Error for ArchiveError {}

impl From<io::Error> for ArchiveError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Self::Truncated
        } else {
            Self::Io(e)
        }
    }
}

/// What was extracted, relative to `dest`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extracted {
    pub files: Vec<PathBuf>,
    pub dirs: Vec<PathBuf>,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Odc,
    Newc,
}

struct Header {
    format: Format,
    mode: u32,
    nlink: u64,
    name_size: usize,
    file_size: u64,
}

fn parse_num(field: &[u8], radix: u32) -> Result<u64, ArchiveError> {
    let s = std::str::from_utf8(field).map_err(|_| ArchiveError::BadHeader("non-ASCII number"))?;
    u64::from_str_radix(s, radix).map_err(|_| ArchiveError::BadHeader("bad number"))
}

/// Reads one header. `Ok(None)` at a clean end of stream before any byte.
fn read_header(r: &mut impl Read) -> Result<Option<Header>, ArchiveError> {
    let mut magic = [0u8; 6];
    let mut got = 0;
    while got < 6 {
        let n = r.read(&mut magic[got..])?;
        if n == 0 {
            return if got == 0 {
                Ok(None)
            } else {
                Err(ArchiveError::Truncated)
            };
        }
        got += n;
    }
    match &magic {
        b"070707" => {
            let mut h = [0u8; 70];
            r.read_exact(&mut h)?;
            // dev ino mode uid gid nlink rdev (6 each) mtime(11) namesize(6) filesize(11)
            Ok(Some(Header {
                format: Format::Odc,
                mode: parse_num(&h[12..18], 8)? as u32,
                nlink: parse_num(&h[30..36], 8)?,
                name_size: parse_num(&h[53..59], 8)? as usize,
                file_size: parse_num(&h[59..70], 8)?,
            }))
        }
        b"070701" | b"070702" => {
            let mut h = [0u8; 104];
            r.read_exact(&mut h)?;
            // 13 fields of 8 hex digits: ino mode uid gid nlink mtime filesize
            // devmajor devminor rdevmajor rdevminor namesize check
            let f = |i: usize| parse_num(&h[i * 8..i * 8 + 8], 16);
            Ok(Some(Header {
                format: Format::Newc,
                mode: f(1)? as u32,
                nlink: f(4)?,
                file_size: f(6)?,
                name_size: f(11)? as usize,
            }))
        }
        _ => Err(ArchiveError::BadMagic(magic)),
    }
}

fn skip(r: &mut impl Read, n: u64) -> io::Result<()> {
    let copied = io::copy(&mut r.take(n), &mut io::sink())?;
    if copied != n {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

/// newc pads header+name and file data to 4-byte boundaries.
fn pad4(n: u64) -> u64 {
    (4 - n % 4) % 4
}

/// Turns an archive path into a safe relative path, or refuses it.
pub fn sanitize(name: &str) -> Result<Option<PathBuf>, ArchiveError> {
    if name.contains('\0') {
        return Err(ArchiveError::UnsafePath(name.to_string()));
    }
    let mut out = PathBuf::new();
    for c in Path::new(name).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ArchiveError::UnsafePath(name.to_string()));
            }
        }
    }
    Ok(if out.as_os_str().is_empty() {
        None // "." or empty: the archive root itself
    } else {
        Some(out)
    })
}

/// Creates `rel` (and parents) under `dest` as private directories.
fn make_dirs(dest: &Path, rel: &Path, out: &mut Extracted) -> Result<(), ArchiveError> {
    let mut cur = PathBuf::new();
    for c in rel.components() {
        cur.push(c);
        let full = dest.join(&cur);
        match fs::symlink_metadata(&full) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err(ArchiveError::AlreadyExists(cur.display().to_string())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::DirBuilder::new().mode(0o700).create(&full)?;
                out.dirs.push(cur.clone());
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Extracts a plain (uncompressed) CPIO stream into `dest`, which must be an
/// existing directory owned by the caller.
pub fn extract_cpio(
    mut r: impl Read,
    dest: &Path,
    limits: &Limits,
) -> Result<Extracted, ArchiveError> {
    let mut out = Extracted::default();
    let mut entries = 0usize;
    loop {
        let Some(h) = read_header(&mut r)? else {
            return Err(ArchiveError::Truncated);
        };
        if h.name_size == 0 || h.name_size > MAX_NAME {
            return Err(ArchiveError::BadHeader("name size"));
        }
        let mut name = vec![0u8; h.name_size];
        r.read_exact(&mut name)?;
        if h.format == Format::Newc {
            skip(&mut r, pad4(110 + h.name_size as u64))?;
        }
        if name.pop() != Some(0) {
            return Err(ArchiveError::BadHeader("name not NUL-terminated"));
        }
        let name =
            String::from_utf8(name).map_err(|_| ArchiveError::BadHeader("name not UTF-8"))?;
        if name == TRAILER {
            return Ok(out);
        }

        entries += 1;
        if entries > limits.max_entries {
            return Err(ArchiveError::LimitExceeded("entry count"));
        }
        let data_pad = if h.format == Format::Newc {
            pad4(h.file_size)
        } else {
            0
        };
        let rel = sanitize(&name)?;

        match h.mode & S_IFMT {
            S_IFDIR => {
                if let Some(rel) = rel {
                    make_dirs(dest, &rel, &mut out)?;
                }
                skip(&mut r, h.file_size + data_pad)?;
            }
            S_IFREG => {
                // newc stores hard links as several headers where only the
                // last carries data; we refuse links outright.
                if h.nlink > 1 {
                    return Err(ArchiveError::UnsupportedType { name, mode: h.mode });
                }
                let rel = rel.ok_or_else(|| ArchiveError::UnsafePath(name.clone()))?;
                if h.file_size > limits.max_file_bytes {
                    return Err(ArchiveError::LimitExceeded("file size"));
                }
                if out.total_bytes + h.file_size > limits.max_total_bytes {
                    return Err(ArchiveError::LimitExceeded("total size"));
                }
                if let Some(parent) = rel.parent().filter(|p| !p.as_os_str().is_empty()) {
                    make_dirs(dest, parent, &mut out)?;
                }
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(dest.join(&rel))
                    .map_err(|e| {
                        if e.kind() == io::ErrorKind::AlreadyExists {
                            ArchiveError::AlreadyExists(rel.display().to_string())
                        } else {
                            e.into()
                        }
                    })?;
                let n = io::copy(&mut (&mut r).take(h.file_size), &mut f)?;
                if n != h.file_size {
                    return Err(ArchiveError::Truncated);
                }
                f.flush()?;
                skip(&mut r, data_pad)?;
                out.total_bytes += n;
                out.files.push(rel);
            }
            _ => return Err(ArchiveError::UnsupportedType { name, mode: h.mode }),
        }
    }
}

/// Extracts the gzip-compressed CPIO body of an AirDrop `/Upload`.
pub fn extract_gzip_cpio(
    r: impl Read,
    dest: &Path,
    limits: &Limits,
) -> Result<Extracted, ArchiveError> {
    extract_cpio(GzDecoder::new(r), dest, limits)
}

/// Test and simulator helpers: build archives in both formats.
pub mod build {
    /// One archive entry: a directory (`None`) or a file with contents.
    pub type Entry<'a> = (&'a str, Option<&'a [u8]>);

    fn odc_header(mode: u32, name: &str, size: usize) -> Vec<u8> {
        format!(
            "070707{:06o}{:06o}{:06o}{:06o}{:06o}{:06o}{:06o}{:011o}{:06o}{:011o}",
            0,
            0,
            mode,
            0,
            0,
            1,
            0,
            0,
            name.len() + 1,
            size
        )
        .into_bytes()
    }

    /// "odc" CPIO (what libarchive writes for format "cpio").
    pub fn odc(entries: &[Entry<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        let all = entries
            .iter()
            .copied()
            .chain([("TRAILER!!!", Some(&[][..]))]);
        for (name, data) in all {
            let (mode, body) = match data {
                None => (0o040755, &[][..]),
                Some(d) => (if name == "TRAILER!!!" { 0 } else { 0o100644 }, d),
            };
            out.extend(odc_header(mode, name, body.len()));
            out.extend(name.as_bytes());
            out.push(0);
            out.extend(body);
        }
        out
    }

    /// "newc" CPIO with 4-byte padding.
    pub fn newc(entries: &[Entry<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        let all = entries
            .iter()
            .copied()
            .chain([("TRAILER!!!", Some(&[][..]))]);
        for (i, (name, data)) in all.enumerate() {
            let (mode, body) = match data {
                None => (0o040755u32, &[][..]),
                Some(d) => (if name == "TRAILER!!!" { 0 } else { 0o100644 }, d),
            };
            let fields = [
                i as u32 + 1,
                mode,
                0,
                0,
                1,
                0,
                body.len() as u32,
                0,
                0,
                0,
                0,
                name.len() as u32 + 1,
                0,
            ];
            out.extend(b"070701");
            for f in fields {
                out.extend(format!("{f:08x}").into_bytes());
            }
            out.extend(name.as_bytes());
            out.push(0);
            while out.len() % 4 != 0 {
                out.push(0);
            }
            out.extend(body);
            while out.len() % 4 != 0 {
                out.push(0);
            }
        }
        out
    }

    pub fn gzip(data: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::build::*;
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn extracts_odc_and_newc_through_gzip() {
        let entries: &[Entry<'_>] = &[
            ("./Photos", None),
            ("./Photos/IMG_0001.HEIC", Some(b"heic-bytes")),
            ("note.txt", Some(b"hi")),
        ];
        for archive in [odc(entries), newc(entries)] {
            let d = dir();
            let x = extract_gzip_cpio(&gzip(&archive)[..], d.path(), &Limits::default()).unwrap();
            assert_eq!(x.total_bytes, 12);
            assert_eq!(
                fs::read(d.path().join("Photos/IMG_0001.HEIC")).unwrap(),
                b"heic-bytes"
            );
            assert_eq!(fs::read(d.path().join("note.txt")).unwrap(), b"hi");
            assert_eq!(x.files.len(), 2);
        }
    }

    #[test]
    fn newc_odd_sizes_are_padded_correctly() {
        let entries: &[Entry<'_>] = &[
            ("a", Some(b"1")),
            ("bb", Some(b"22")),
            ("ccc", Some(b"333")),
        ];
        let d = dir();
        extract_cpio(&newc(entries)[..], d.path(), &Limits::default()).unwrap();
        assert_eq!(fs::read(d.path().join("ccc")).unwrap(), b"333");
    }

    #[test]
    fn refuses_path_traversal() {
        for bad in ["../evil", "/etc/passwd", "a/../../evil", "ok/../../x"] {
            let d = dir();
            let e = extract_cpio(&odc(&[(bad, Some(b"x"))])[..], d.path(), &Limits::default());
            assert!(
                matches!(e, Err(ArchiveError::UnsafePath(_))),
                "{bad}: {e:?}"
            );
        }
    }

    #[test]
    fn refuses_symlinks_and_devices() {
        let mut a = odc(&[("link", Some(b"/etc/shadow"))]);
        // Patch the mode field (offset 18..24) to a symlink, 0120777.
        a[18..24].copy_from_slice(b"120777");
        let d = dir();
        let e = extract_cpio(&a[..], d.path(), &Limits::default());
        assert!(
            matches!(e, Err(ArchiveError::UnsupportedType { .. })),
            "{e:?}"
        );
        assert!(fs::symlink_metadata(d.path().join("link")).is_err());
    }

    #[test]
    fn refuses_writing_through_a_planted_symlink() {
        let d = dir();
        std::os::unix::fs::symlink("/tmp", d.path().join("trap")).unwrap();
        let e = extract_cpio(
            &odc(&[("trap", Some(b"x"))])[..],
            d.path(),
            &Limits::default(),
        );
        assert!(
            matches!(e, Err(ArchiveError::Io(_) | ArchiveError::AlreadyExists(_))),
            "{e:?}"
        );
        let e = extract_cpio(
            &odc(&[("trap/x", Some(b"x"))])[..],
            d.path(),
            &Limits::default(),
        );
        assert!(matches!(e, Err(ArchiveError::AlreadyExists(_))), "{e:?}");
    }

    #[test]
    fn duplicate_entries_are_not_overwritten() {
        let d = dir();
        let a = odc(&[("f", Some(b"first")), ("f", Some(b"second"))]);
        let e = extract_cpio(&a[..], d.path(), &Limits::default());
        assert!(matches!(e, Err(ArchiveError::AlreadyExists(_))));
        assert_eq!(fs::read(d.path().join("f")).unwrap(), b"first");
    }

    #[test]
    fn limits_are_enforced_before_writing() {
        let d = dir();
        let lim = Limits {
            max_file_bytes: 4,
            ..Limits::default()
        };
        let e = extract_cpio(&odc(&[("big", Some(b"12345"))])[..], d.path(), &lim);
        assert!(matches!(e, Err(ArchiveError::LimitExceeded("file size"))));
        assert!(!d.path().join("big").exists());

        let lim = Limits {
            max_total_bytes: 5,
            ..Limits::default()
        };
        let a = odc(&[("a", Some(b"123")), ("b", Some(b"456"))]);
        let e = extract_cpio(&a[..], d.path(), &lim);
        assert!(matches!(e, Err(ArchiveError::LimitExceeded("total size"))));

        let lim = Limits {
            max_entries: 1,
            ..Limits::default()
        };
        let e = extract_cpio(&a[..], dir().path(), &lim);
        assert!(matches!(e, Err(ArchiveError::LimitExceeded("entry count"))));
    }

    #[test]
    fn truncation_and_garbage_are_errors_not_panics() {
        let a = odc(&[("f", Some(b"hello"))]);
        for n in 0..a.len() {
            let _ = extract_cpio(&a[..n], dir().path(), &Limits::default());
        }
        let e = extract_cpio(&a[..a.len() - 20], dir().path(), &Limits::default());
        assert!(e.is_err());
        let e = extract_cpio(&b"GARBAGE-NOT-CPIO"[..], dir().path(), &Limits::default());
        assert!(matches!(e, Err(ArchiveError::BadMagic(_))));
    }

    #[test]
    fn files_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir();
        extract_cpio(
            &odc(&[("p/f", Some(b"x"))])[..],
            d.path(),
            &Limits::default(),
        )
        .unwrap();
        let m = fs::metadata(d.path().join("p/f"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(m & 0o777, 0o600);
        let m = fs::metadata(d.path().join("p"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(m & 0o777, 0o700);
    }
}
