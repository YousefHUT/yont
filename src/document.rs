//! Dosya okuma ve yazma, kodlama, kurtarma, dış değişiklik.

use crate::config::{self, hash};
use crate::s;
use crate::text::{Buffer, Indent};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8 { bom: bool },
    Utf16 { be: bool },
    Other(&'static encoding_rs::Encoding),
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 { bom: false } => "UTF-8",
            Self::Utf8 { bom: true } => "UTF-8 BOM",
            Self::Utf16 { be: false } => "UTF-16 LE",
            Self::Utf16 { be: true } => "UTF-16 BE",
            Self::Other(e) => e.name(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eol {
    Lf,
    Crlf,
    /// Karışık satır sonları metinde olduğu gibi tutulur; dokunulmayan satır değişmez.
    Mixed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DiskState {
    Same,
    Changed,
    Deleted,
}

#[derive(Debug)]
pub enum SaveError {
    /// Dosya son okumadan beri başka bir program tarafından değiştirilmiş.
    Conflict,
    /// Metinde bu kodlamada yazılamayan karakter var.
    Unmappable(&'static str),
    NoPath,
    ReadOnly,
    Io(std::io::Error),
}

#[derive(Debug)]
pub enum OpenError {
    Binary,
    TooLarge,
    Io(std::io::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Binary => f.write_str(s!(
                "ikili dosya, metin olarak açılamaz",
                "binary file, cannot be opened as text"
            )),
            Self::TooLarge => f.write_str(s!(
                "512 MB'tan büyük dosya açılamaz",
                "files over 512 MB cannot be opened"
            )),
            Self::Io(e) => f.write_str(&io_text(e)),
        }
    }
}

pub fn io_text(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => s!("bulunamadı", "not found").into(),
        PermissionDenied => s!("erişim izni yok", "permission denied").into(),
        AlreadyExists => s!("zaten var", "already exists").into(),
        IsADirectory => s!("bu bir klasör", "this is a folder").into(),
        StorageFull => s!("diskte yer yok", "the disk is full").into(),
        ReadOnlyFilesystem => {
            s!("dosya sistemi salt okunur", "the file system is read-only").into()
        }
        _ => e.to_string(),
    }
}

pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub buffer: Buffer,
    pub encoding: Encoding,
    pub eol: Eol,
    /// Kodlaması bayt bayt geri yazılamayan dosya bozulmasın diye salt okunur açılır.
    pub read_only: bool,
    disk_hash: Option<u64>,
    /// Kullanıcı kararı bekleyen dış değişiklik.
    pub conflict: bool,
    /// Dışarıdan son yenilemede değişen satırlar.
    pub marks: Vec<Range<usize>>,
    /// Yenilemenin kendi satır kaymaları işlendikten sonra geçerli olacak işaretler.
    pub new_marks: Option<Vec<Range<usize>>>,
    recovery_version: u64,
    pub wrap: bool,
}

struct Decoded {
    text: String,
    encoding: Encoding,
    eol: Eol,
    exact: bool,
}

fn decode(bytes: &[u8]) -> Result<Decoded, OpenError> {
    let (text, encoding) = if let Some(r) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        (String::from_utf8_lossy(r).into_owned(), Encoding::Utf8 { bom: true })
    } else if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        let be = bytes[0] == 0xfe;
        let units = bytes[2..].chunks(2).map(|c| {
            let c = [c[0], *c.get(1).unwrap_or(&0)];
            if be { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) }
        });
        (
            char::decode_utf16(units).map(|r| r.unwrap_or('\u{fffd}')).collect(),
            Encoding::Utf16 { be },
        )
    } else if bytes[..bytes.len().min(8192)].contains(&0) {
        return Err(OpenError::Binary);
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        (s.to_string(), Encoding::Utf8 { bom: false })
    } else {
        // ISO-2022-JP yalnızca ASCII bayt içerir; buraya gelmeden UTF-8 sayılmıştır.
        let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
        d.feed(bytes, true);
        let e = d.guess(Some(b"tr"), chardetng::Utf8Detection::Allow);
        (
            e.decode_without_bom_handling(bytes).0.into_owned(),
            if e == encoding_rs::UTF_8 {
                Encoding::Utf8 { bom: false }
            } else {
                Encoding::Other(e)
            },
        )
    };
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count();
    let eol = if crlf == 0 {
        Eol::Lf
    } else if crlf == lf {
        Eol::Crlf
    } else {
        Eol::Mixed
    };
    let text = if eol == Eol::Crlf { text.replace("\r\n", "\n") } else { text };
    let exact = encode(&text, encoding, eol).is_ok_and(|b| b == bytes);
    Ok(Decoded { text, encoding, eol, exact })
}

fn encode(text: &str, enc: Encoding, eol: Eol) -> Result<Vec<u8>, SaveError> {
    let t = if eol == Eol::Crlf {
        std::borrow::Cow::Owned(text.replace('\n', "\r\n"))
    } else {
        text.into()
    };
    match enc {
        Encoding::Utf8 { bom } => {
            let mut v = if bom { b"\xef\xbb\xbf".to_vec() } else { Vec::new() };
            v.extend_from_slice(t.as_bytes());
            Ok(v)
        }
        Encoding::Utf16 { be } => {
            let f = |u: u16| if be { u.to_be_bytes() } else { u.to_le_bytes() };
            Ok(std::iter::once(0xfeff).chain(t.encode_utf16()).flat_map(f).collect())
        }
        Encoding::Other(e) => match e.encode(&t) {
            (b, _, false) => Ok(b.into_owned()),
            _ => Err(SaveError::Unmappable(e.name())),
        },
    }
}

#[derive(Serialize, Deserialize)]
pub struct Recovery {
    pub path: Option<PathBuf>,
    pub root: PathBuf,
    pub text: String,
    pid: u32,
    #[serde(skip)]
    pub file: PathBuf,
}

fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    // SAFETY: 0 numaralı sinyal yalnızca sürecin varlığını sorgular.
    unsafe {
        !cfg!(test) && pid != std::process::id() && libc::kill(pid as i32, 0) == 0
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

impl Recovery {
    fn dir() -> PathBuf {
        config::state_dir().join("recovery")
    }

    /// Bu projede çökmüş oturumlardan kalan metinler; tek başına açılmış dosyaları da kapsar.
    pub fn list(root: &Path) -> Vec<Recovery> {
        let inside = |p: &PathBuf| !crate::app::shallow(root) && p.starts_with(root);
        Self::find(|r| r.root == root || r.path.as_ref().is_some_and(inside))
    }

    pub fn find(keep: impl Fn(&Recovery) -> bool) -> Vec<Recovery> {
        let Ok(rd) = std::fs::read_dir(Self::dir()) else { return Vec::new() };
        rd.flatten()
            .filter_map(|e| {
                let mut r: Recovery =
                    serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()?;
                r.file = e.path();
                (keep(&r) && !pid_alive(r.pid)).then_some(r)
            })
            .collect()
    }

    pub fn remove(&self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

impl Document {
    pub fn new_empty(id: u64) -> Self {
        Self {
            id,
            path: None,
            buffer: Buffer::from_text(""),
            encoding: Encoding::Utf8 { bom: false },
            eol: if cfg!(windows) { Eol::Crlf } else { Eol::Lf },
            read_only: false,
            disk_hash: None,
            conflict: false,
            marks: Vec::new(),
            new_marks: None,
            recovery_version: 0,
            wrap: false,
        }
    }

    /// Dosya yoksa o adla boş belge açar; ilk kaydetmede oluşur.
    pub fn open(id: u64, path: &Path, cfg: &config::Config) -> Result<Self, OpenError> {
        let mut d = Self::new_empty(id);
        d.path = Some(path.to_path_buf());
        let ext = d.ext();
        d.wrap = matches!(ext.as_str(), "md" | "markdown" | "txt");
        let fallback = cfg.indent_for(&ext).unwrap_or_else(|| config::usual_indent(&ext));
        d.buffer.indent = fallback;
        let bytes = match std::fs::metadata(path) {
            Ok(m) if m.is_dir() => {
                return Err(OpenError::Io(std::io::ErrorKind::IsADirectory.into()));
            }
            Ok(m) if m.len() > 512 << 20 => return Err(OpenError::TooLarge),
            Ok(_) => std::fs::read(path).map_err(OpenError::Io)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(d),
            Err(e) => return Err(OpenError::Io(e)),
        };
        let dec = decode(&bytes)?;
        d.buffer = Buffer::from_text(&dec.text);
        d.buffer.indent = crate::text::indent::detect(dec.text.lines()).unwrap_or(fallback);
        d.encoding = dec.encoding;
        d.eol = if dec.text.contains('\n') { dec.eol } else { d.eol };
        d.read_only = !dec.exact;
        d.disk_hash = Some(hash(&bytes));
        Ok(d)
    }

    pub fn ext(&self) -> String {
        self.path.as_deref().map(ext_of).unwrap_or_default()
    }

    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| s!("adsız", "untitled").into(), |n| n.to_string_lossy().into_owned())
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    pub fn set_indent(&mut self, i: Indent, convert: bool) {
        if convert {
            let old = self.buffer.text();
            let new = crate::text::indent::convert(&old, self.buffer.indent, i);
            if new != old {
                let edits = old
                    .lines()
                    .zip(new.lines())
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(l, (a, b))| {
                        let s = self.buffer.pos_at(l, 0);
                        let (x, y) =
                            (crate::text::indent::leading(a), crate::text::indent::leading(b));
                        (s..s + x.len(), y.to_string())
                    })
                    .collect();
                self.buffer.replace_many(edits);
            }
        }
        self.buffer.indent = i;
    }

    pub fn check_disk(&self) -> DiskState {
        let (Some(p), Some(h)) = (&self.path, self.disk_hash) else {
            // Hiç kaydedilmemiş belge: o adda dosya belirmişse değişmiş sayılır.
            return if self.path.as_ref().is_some_and(|p| p.exists()) {
                DiskState::Changed
            } else {
                DiskState::Same
            };
        };
        match std::fs::read(p) {
            Ok(b) if hash(&b) == h => DiskState::Same,
            Ok(_) => DiskState::Changed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => DiskState::Deleted,
            Err(_) => DiskState::Same,
        }
    }

    pub fn disk_text(&self) -> Result<String, OpenError> {
        let p = self.path.as_ref().ok_or(OpenError::Io(std::io::ErrorKind::NotFound.into()))?;
        Ok(decode(&std::fs::read(p).map_err(OpenError::Io)?)?.text)
    }

    pub fn save(&mut self, force: bool) -> Result<(), SaveError> {
        let path = self.path.clone().ok_or(SaveError::NoPath)?;
        if self.read_only {
            return Err(SaveError::ReadOnly);
        }
        if !force && self.check_disk() == DiskState::Changed {
            self.conflict = true;
            return Err(SaveError::Conflict);
        }
        let bytes = encode(&self.buffer.text(), self.encoding, self.eol)?;
        write_keeping_meta(&path, &bytes).map_err(SaveError::Io)?;
        self.disk_hash = Some(hash(&bytes));
        self.conflict = false;
        self.buffer.mark_saved();
        self.remove_recovery();
        Ok(())
    }

    /// Diskteki hali alır; geri alınabilir ve değişen satırları işaretler.
    pub fn reload_from_disk(&mut self) -> Result<(), OpenError> {
        let p = self.path.clone().ok_or(OpenError::Io(std::io::ErrorKind::NotFound.into()))?;
        let bytes = std::fs::read(&p).map_err(OpenError::Io)?;
        let dec = decode(&bytes)?;
        self.new_marks = Some(self.buffer.reload(&dec.text));
        self.encoding = dec.encoding;
        self.eol = dec.eol;
        self.read_only = !dec.exact;
        self.disk_hash = Some(hash(&bytes));
        self.conflict = false;
        self.remove_recovery();
        Ok(())
    }

    /// "Benimki kalsın": diskteki yeni hal görüldü sayılır, kaydedince üzerine yazılır.
    pub fn keep_mine(&mut self) {
        self.disk_hash = self.path.as_ref().and_then(|p| std::fs::read(p).ok()).map(|b| hash(&b));
        self.conflict = false;
        self.buffer.mark_unsaved();
    }

    fn recovery_file(&self) -> PathBuf {
        let key = match &self.path {
            Some(p) => format!("{:016x}", hash(p.as_os_str().as_encoded_bytes())),
            None => format!("adsiz-{}-{}", std::process::id(), self.id),
        };
        Recovery::dir().join(key + ".json")
    }

    pub fn needs_recovery(&self) -> bool {
        self.is_dirty() && self.buffer.version() != self.recovery_version
    }

    pub fn write_recovery(&mut self, root: &Path) -> std::io::Result<()> {
        let r = Recovery {
            path: self.path.clone(),
            root: root.into(),
            text: self.buffer.text(),
            pid: std::process::id(),
            file: PathBuf::new(),
        };
        config::write_private(&self.recovery_file(), &serde_json::to_vec(&r)?)?;
        self.recovery_version = self.buffer.version();
        Ok(())
    }

    pub fn remove_recovery(&self) {
        let _ = std::fs::remove_file(self.recovery_file());
    }

    /// Düzenleme sonrası işaretleri satırlarla birlikte kaydırır.
    pub fn shift_marks(&mut self, c: crate::text::buffer::LineChange) {
        let d = c.added as isize - c.removed as isize;
        if d == 0 {
            return;
        }
        for m in &mut self.marks {
            for v in [&mut m.start, &mut m.end] {
                if *v > c.line {
                    *v = (*v as isize + d).max(c.line as isize) as usize;
                }
            }
        }
        self.marks.retain(|m| !m.is_empty());
    }
}

pub fn ext_of(p: &Path) -> String {
    p.extension()
        .or_else(|| p.file_name())
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn write_keeping_meta(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Sembolik bağın kendisi değil hedefi yazılır.
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let Ok(meta) = std::fs::metadata(&real) else {
        return config::write_atomic(&real, bytes);
    };
    if meta.permissions().readonly() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid her zaman başarılıdır ve belleğe dokunmaz.
        let me = unsafe { libc::geteuid() };
        // Sabit bağ ya da başkasına ait dosya: yeniden adlandırma bağı veya sahipliği bozar.
        if meta.nlink() > 1 || meta.uid() != me {
            return std::fs::write(&real, bytes);
        }
    }
    let dir = real.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".{}.{}.yont",
        real.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let r = (|| {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.set_permissions(meta.permissions())?;
        f.sync_all()?;
        std::fs::rename(&tmp, &real)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
        // Klasöre yazma izni yoksa dosyanın kendisine yazmayı dene.
        return std::fs::write(&real, bytes);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn open(p: &Path) -> Document {
        Document::open(1, p, &Config::default()).unwrap()
    }

    #[test]
    fn byte_exact_round_trip() {
        let t = tempfile::tempdir().unwrap();
        let tr = encoding_rs::WINDOWS_1254
            .encode("Işık ağacın gölgesinde şöyle düştü; çığlık attı.\r\nİğne\r\n")
            .0
            .into_owned();
        let mut u16le = b"\xff\xfe".to_vec();
        u16le.extend("ağ\r\n".encode_utf16().flat_map(u16::to_le_bytes));
        for (i, b) in [
            b"a\r\nb\r\n".to_vec(),
            b"a\r\nb\nc\r\n".to_vec(),
            b"\xef\xbb\xbfa\n".to_vec(),
            "tek satır".as_bytes().to_vec(),
            b"".to_vec(),
            tr,
            u16le,
        ]
        .into_iter()
        .enumerate()
        {
            let p = t.path().join(format!("f{i}"));
            std::fs::write(&p, &b).unwrap();
            let mut d = open(&p);
            assert!(!d.read_only, "{i}");
            d.save(true).unwrap();
            assert_eq!(std::fs::read(&p).unwrap(), b, "{i}");
        }
    }

    #[test]
    fn mixed_line_endings_stay_untouched() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("f");
        std::fs::write(&p, b"a\r\nb\nc\r\n").unwrap();
        let mut d = open(&p);
        d.buffer.set_caret(d.buffer.pos_at(1, 1), false);
        d.buffer.insert("X");
        d.save(false).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"a\r\nbX\nc\r\n");
    }

    #[test]
    fn conflict_and_deletion() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("çalışma dosyası.txt");
        std::fs::write(&p, "a").unwrap();
        let mut d = open(&p);
        d.buffer.insert("benim ");
        std::fs::write(&p, "başkası").unwrap();
        assert!(matches!(d.save(false), Err(SaveError::Conflict)));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "başkası");
        d.keep_mine();
        d.save(false).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "benim a");
        std::fs::remove_file(&p).unwrap();
        assert_eq!(d.check_disk(), DiskState::Deleted);
        d.save(false).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "benim a");
    }

    #[test]
    fn binary_and_unwritable() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("b");
        std::fs::write(&p, b"\x7fELF\0\0").unwrap();
        assert!(matches!(Document::open(1, &p, &Config::default()), Err(OpenError::Binary)));
        std::fs::write(&p, encoding_rs::WINDOWS_1254.encode("güneş ağaç ığdır şişe çığ").0)
            .unwrap();
        let mut d = open(&p);
        d.buffer.insert("🙂");
        assert!(matches!(d.save(false), Err(SaveError::Unmappable(_))));
        d.encoding = Encoding::Utf8 { bom: false };
        d.save(false).unwrap();
        assert!(std::fs::read_to_string(&p).unwrap().starts_with("🙂güneş"));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_links_and_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let (real, link) = (t.path().join("asil.sh"), t.path().join("bag"));
        std::fs::write(&real, "a").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o750)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut d = open(&link);
        d.buffer.insert("x");
        d.save(false).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "xa");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o750);
        assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 2);
    }

    #[test]
    fn indent_conversion() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.js");
        std::fs::write(&p, "a {\n    b\n}\n").unwrap();
        let mut d = open(&p);
        d.set_indent(Indent { tabs: false, width: 2 }, true);
        assert_eq!(d.buffer.text(), "a {\n  b\n}\n");
        d.buffer.undo();
        assert_eq!(d.buffer.text(), "a {\n    b\n}\n");
    }
}
