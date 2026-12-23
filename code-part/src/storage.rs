use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// Files above this size are refused instead of being loaded into memory on
/// the UI thread. Keeps a single huge/untrusted file from freezing Promix.
pub const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 BOM",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            TextEncoding::Utf8 => TextEncoding::Utf8Bom,
            TextEncoding::Utf8Bom => TextEncoding::Utf16Le,
            TextEncoding::Utf16Le => TextEncoding::Utf16Be,
            TextEncoding::Utf16Be => TextEncoding::Utf8,
        }
    }

    pub fn encode(self, text: &str) -> Vec<u8> {
        match self {
            TextEncoding::Utf8 => text.as_bytes().to_vec(),
            TextEncoding::Utf8Bom => {
                let mut out = Vec::with_capacity(text.len() + 3);
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
                out.extend_from_slice(text.as_bytes());
                out
            }
            TextEncoding::Utf16Le => {
                let mut out = Vec::with_capacity(text.len() * 2 + 2);
                out.extend_from_slice(&[0xFF, 0xFE]);
                for unit in text.encode_utf16() {
                    out.extend_from_slice(&unit.to_le_bytes());
                }
                out
            }
            TextEncoding::Utf16Be => {
                let mut out = Vec::with_capacity(text.len() * 2 + 2);
                out.extend_from_slice(&[0xFE, 0xFF]);
                for unit in text.encode_utf16() {
                    out.extend_from_slice(&unit.to_be_bytes());
                }
                out
            }
        }
    }
}

pub fn detect_encoding(bytes: &[u8]) -> Result<(TextEncoding, String), String> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let body = &bytes[3..];
        let text = std::str::from_utf8(body).map_err(|_| "not valid UTF-8".to_string())?;
        reject_binary_text(text)?;
        return Ok((TextEncoding::Utf8Bom, text.to_string()));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let body = &bytes[2..];
        let text = decode_utf16(body, u16::from_le_bytes)?;
        reject_binary_text(&text)?;
        return Ok((TextEncoding::Utf16Le, text));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let body = &bytes[2..];
        let text = decode_utf16(body, u16::from_be_bytes)?;
        reject_binary_text(&text)?;
        return Ok((TextEncoding::Utf16Be, text));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "not valid UTF-8".to_string())?;
    reject_binary_text(text)?;
    Ok((TextEncoding::Utf8, text.to_string()))
}

fn decode_utf16(bytes: &[u8], to_u16: impl Fn([u8; 2]) -> u16) -> Result<String, String> {
    if bytes.len() % 2 != 0 {
        return Err("truncated UTF-16 data".to_string());
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| to_u16(*pair))
        .collect();
    String::from_utf16(&units).map_err(|_| "invalid UTF-16 data".to_string())
}

fn reject_binary_text(text: &str) -> Result<(), String> {
    if text.contains('\0') {
        return Err("binary file (contains NUL byte)".to_string());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineEnding {
    Lf,
    Crlf,
    Cr,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
            LineEnding::Cr => "CR",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            LineEnding::Lf => LineEnding::Crlf,
            LineEnding::Crlf => LineEnding::Cr,
            LineEnding::Cr => LineEnding::Lf,
        }
    }

    pub fn detect(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut crlf = 0usize;
        let mut lf = 0usize;
        let mut cr = 0usize;
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\r' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        crlf += 1;
                        i += 2;
                        continue;
                    }
                    cr += 1;
                }
                b'\n' => lf += 1,
                _ => {}
            }
            i += 1;
        }
        if crlf >= lf && crlf >= cr && crlf > 0 {
            LineEnding::Crlf
        } else if cr > lf && cr > crlf {
            LineEnding::Cr
        } else if lf > 0 {
            LineEnding::Lf
        } else if crlf > 0 {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        }
    }

    pub fn normalize(self, text: &str) -> String {
        text.replace("\r\n", "\n").replace('\r', "\n")
    }

    pub fn apply(self, text: &str) -> String {
        match self {
            LineEnding::Lf => text.to_string(),
            LineEnding::Crlf => text.replace('\n', "\r\n"),
            LineEnding::Cr => text.replace('\n', "\r"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoadedFile {
    pub text: String,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileStamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
}

pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some(FileStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

pub fn load(path: &Path) -> Result<LoadedFile, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".to_string());
    }
    if meta.len() > MAX_FILE_SIZE {
        return Err(format!(
            "file too large ({:.1} MiB; limit {} MiB)",
            meta.len() as f64 / (1024.0 * 1024.0),
            MAX_FILE_SIZE / (1024 * 1024)
        ));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_SIZE {
        return Err(format!(
            "file too large (limit {} MiB)",
            MAX_FILE_SIZE / (1024 * 1024)
        ));
    }
    let (encoding, raw_text) = detect_encoding(&bytes)?;
    let line_ending = LineEnding::detect(&raw_text);
    let text = line_ending.normalize(&raw_text);
    Ok(LoadedFile {
        text,
        encoding,
        line_ending,
    })
}

pub fn backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{name}.promix.bak"))
}

#[derive(Clone, Copy, Debug)]
pub struct SaveOptions {
    pub create_parents: bool,
    pub backup: bool,
    pub preserve_permissions: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            create_parents: true,
            backup: true,
            preserve_permissions: true,
        }
    }
}

pub fn save(
    path: &Path,
    normalized_text: &str,
    encoding: TextEncoding,
    line_ending: LineEnding,
    options: SaveOptions,
) -> Result<FileStamp, String> {
    let target = resolve_save_target(path);
    if target.is_dir() {
        return Err(format!("{} is a directory", target.display()));
    }

    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    if !parent.exists() {
        if options.create_parents {
            fs::create_dir_all(&parent)
                .map_err(|e| format!("can't create {}: {e}", parent.display()))?;
        } else {
            return Err(format!("directory does not exist: {}", parent.display()));
        }
    }

    let existing = fs::metadata(&target).ok().filter(|m| m.is_file());
    let permissions = existing
        .as_ref()
        .filter(|_| options.preserve_permissions)
        .map(|m| m.permissions());

    if options.backup && existing.is_some() {
        let backup = backup_path(&target);
        let _ = fs::remove_file(&backup);
        fs::copy(&target, &backup)
            .map_err(|e| format!("can't create backup {}: {e}", backup.display()))?;
    }

    let encoded = encoding.encode(&line_ending.apply(normalized_text));
    write_atomic_bytes(&target, &parent, &encoded, permissions)?;

    file_stamp(&target).ok_or_else(|| "saved file has no metadata".to_string())
}

fn resolve_save_target(path: &Path) -> PathBuf {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
        }
        _ => path.to_path_buf(),
    }
}

fn write_atomic_bytes(
    target: &Path,
    parent: &Path,
    bytes: &[u8],
    permissions: Option<fs::Permissions>,
) -> Result<(), String> {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let pid = std::process::id();
    let mut temp_path = None;
    let mut temp_file = None;
    for _ in 0..100 {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{name}.promix.{pid}.{counter}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temp_path = Some(candidate);
                temp_file = Some(file);
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("can't create temporary file: {e}")),
        }
    }
    let (Some(temp_path), Some(mut file)) = (temp_path, temp_file) else {
        return Err("couldn't allocate a temporary save file".to_string());
    };

    let result = (|| -> Result<(), String> {
        file.write_all(bytes)
            .map_err(|e| format!("write failed: {e}"))?;
        file.flush().map_err(|e| format!("flush failed: {e}"))?;
        if let Some(perms) = permissions {
            fs::set_permissions(&temp_path, perms)
                .map_err(|e| format!("set permissions failed: {e}"))?;
        }
        file.sync_all().map_err(|e| format!("sync failed: {e}"))?;
        Ok(())
    })();
    drop(file);
    if let Err(err) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    if let Err(err) = replace_file(&temp_path, target, parent) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    #[cfg(unix)]
    {
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

fn replace_file(temp: &Path, target: &Path, parent: &Path) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = parent;
        fs::rename(temp, target).map_err(|e| format!("rename failed: {e}"))?;
        Ok(())
    }

    #[cfg(windows)]
    {
        if !target.exists() {
            return fs::rename(temp, target).map_err(|e| format!("rename failed: {e}"));
        }
        let swap = parent.join(format!(
            ".{}.promix.swap.{}",
            target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_string()),
            std::process::id()
        ));
        let _ = fs::remove_file(&swap);
        fs::rename(target, &swap).map_err(|e| format!("rename existing failed: {e}"))?;
        match fs::rename(temp, target) {
            Ok(()) => {
                let _ = fs::remove_file(&swap);
                Ok(())
            }
            Err(e) => {
                let _ = fs::rename(&swap, target);
                Err(format!("rename failed: {e}"))
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn test_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("opencode")
        .join("promix-unit-tests")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(&dir).expect("create test dir");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_roundtrips() {
        let sample = "hello 🌿\nline two\n";
        for enc in [
            TextEncoding::Utf8,
            TextEncoding::Utf8Bom,
            TextEncoding::Utf16Le,
            TextEncoding::Utf16Be,
        ] {
            let bytes = enc.encode(sample);
            let (detected, text) = detect_encoding(&bytes).unwrap();
            assert_eq!(detected, enc);
            assert_eq!(text, sample);
        }
    }

    #[test]
    fn rejects_invalid_utf8_and_binary() {
        assert!(detect_encoding(&[0xFF, 0x00, 0x00]).is_err());
        assert!(detect_encoding(b"abc\0def").is_err());
    }

    #[test]
    fn detects_and_applies_line_endings() {
        assert_eq!(LineEnding::detect("a\r\nb\r\n"), LineEnding::Crlf);
        assert_eq!(LineEnding::detect("a\nb\n"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("a\rb\r"), LineEnding::Cr);
        let mixed = "a\r\nb\nc\r";
        assert_eq!(LineEnding::Crlf.normalize(mixed), "a\nb\nc\n");
        assert_eq!(LineEnding::Crlf.apply("a\nb"), "a\r\nb");
    }

    #[test]
    fn atomic_save_backs_up_and_preserves_permissions() {
        let dir = test_dir("storage");
        let path = dir.join("sample.txt");
        let opts = SaveOptions {
            create_parents: true,
            backup: true,
            preserve_permissions: true,
        };
        save(&path, "first\n", TextEncoding::Utf8, LineEnding::Lf, opts).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }
        save(&path, "second\n", TextEncoding::Utf8, LineEnding::Lf, opts).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second\n");
        assert_eq!(fs::read_to_string(backup_path(&path)).unwrap(), "first\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".promix."))
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn utf16_crlf_saves_correctly() {
        let dir = test_dir("utf16");
        let path = dir.join("u16.txt");
        let opts = SaveOptions::default();
        save(
            &path,
            "a\nb\n",
            TextEncoding::Utf16Le,
            LineEnding::Crlf,
            opts,
        )
        .unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.encoding, TextEncoding::Utf16Le);
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        assert_eq!(loaded.text, "a\nb\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
