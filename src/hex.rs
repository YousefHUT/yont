//! Metin olmayan dosyalar: parça parça okuma, bayt değiştirme, arama, yazılar ve program bilgisi.

use crate::{f, s};
use object::read::elf::{Dyn, FileHeader};
use object::{Endianness, Object, ObjectSection, ObjectSymbol, ReadCache, ReadRef};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Bir sayfanın bayt sayısı.
const PAGE: u64 = 64 << 10;
/// Bellekte tutulan en çok parça (4 MB).
const PAGES: usize = 64;
/// Metinler listesinin üst sınırı.
pub const MAX_STRINGS: usize = 200_000;
/// Sembol listesinin üst sınırı.
const MAX_SYMBOLS: usize = 100_000;

/// Metin olarak açılamayacak dosya mı.
pub fn is_binary(p: &Path) -> bool {
    let mut b = Vec::new();
    let Ok(f) = File::open(p) else { return false };
    if f.take(8192).read_to_end(&mut b).is_err()
        || b.starts_with(b"\xff\xfe")
        || b.starts_with(b"\xfe\xff")
    {
        return false;
    }
    b.contains(&0) || std::fs::metadata(p).is_ok_and(|m| m.len() > 512 << 20)
}

/// Hex kaydetmenin başarısız olma nedeni.
#[derive(Debug, PartialEq)]
pub enum SaveError {
    /// Dosya bu sırada başka bir program tarafından değiştirildi.
    Changed,
    /// Sistem hatasının açıklaması.
    Io(String),
}

/// Dosyanın boyu ve değişme zamanı.
type Stamp = (u64, Option<SystemTime>);

/// Sayfa sayfa okunan dosya ve üstündeki kaydedilmemiş değişiklikler.
pub struct HexFile {
    /// Dosyanın yolu.
    pub path: PathBuf,
    /// Dosyanın bayt sayısı.
    pub len: u64,
    /// Okumak için açık tutulan dosya.
    file: File,
    /// Son okunduğundaki boy ve zaman.
    stamp: Stamp,
    /// Bellekteki sayfalar ve son kullanılma sıraları.
    pages: HashMap<u64, (Vec<u8>, u64)>,
    /// Sayfa kullanım sayacı.
    clock: u64,
    /// Kaydedilmemiş baytlar: adres → yeni değer.
    edits: BTreeMap<u64, u8>,
    /// (konum, önceki değişiklik, yeni değer)
    undo: Vec<(u64, Option<u8>, u8)>,
    /// Yinelenebilecek değişiklikler: (adres, önceki değer, yeni değer).
    redo: Vec<(u64, Option<u8>, u8)>,
    /// Aynı baytın iki basamağı tek adımda geri alınır.
    joined: bool,
}

/// Dosyanın şu anki boyu ve zamanı.
fn stamp(p: &Path) -> std::io::Result<Stamp> {
    let m = std::fs::metadata(p)?;
    Ok((m.len(), m.modified().ok()))
}

impl HexFile {
    /// Dosyayı açar; içerik okunmaz.
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let st = stamp(path)?;
        Ok(Self {
            path: path.into(),
            len: st.0,
            file,
            stamp: st,
            pages: HashMap::new(),
            clock: 0,
            edits: BTreeMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            joined: false,
        })
    }

    /// Sayfayı bellekten verir, yoksa okur ve en eski sayfayı atar.
    fn page(&mut self, n: u64) -> &[u8] {
        self.clock += 1;
        if !self.pages.contains_key(&n) {
            if self.pages.len() >= PAGES
                && let Some(old) = self.pages.iter().min_by_key(|p| p.1.1).map(|p| *p.0)
            {
                self.pages.remove(&old);
            }
            let mut b = Vec::new();
            let r = self.file.seek(SeekFrom::Start(n * PAGE));
            if r.is_ok() {
                let _ = (&self.file).take(PAGE).read_to_end(&mut b);
            }
            self.pages.insert(n, (b, 0));
        }
        let p = self.pages.get_mut(&n).unwrap();
        p.1 = self.clock;
        &p.0
    }

    /// Adresteki bayt; kaydedilmemiş değişiklik varsa o.
    pub fn byte(&mut self, at: u64) -> Option<u8> {
        if at >= self.len {
            return None;
        }
        if let Some(b) = self.edits.get(&at) {
            return Some(*b);
        }
        self.page(at / PAGE).get((at % PAGE) as usize).copied()
    }

    /// Adresten başlayarak en çok `n` bayt okur.
    pub fn read(&mut self, at: u64, n: usize) -> Vec<u8> {
        let end = at.saturating_add(n as u64).min(self.len);
        let mut out = Vec::with_capacity(end.saturating_sub(at) as usize);
        let mut i = at;
        while i < end {
            let from = (i % PAGE) as usize;
            let page = self.page(i / PAGE);
            let to = page.len().min(from + (end - i) as usize);
            if to <= from {
                break;
            }
            out.extend_from_slice(&page[from..to]);
            i += (to - from) as u64;
        }
        self.overlay(at, &mut out);
        out
    }

    /// Kaydedilmemiş baytları okunan parçanın üstüne koyar.
    fn overlay(&self, at: u64, b: &mut [u8]) {
        for (k, v) in self.edits.range(at..at + b.len() as u64) {
            b[(k - at) as usize] = *v;
        }
    }

    /// Bu bayt değiştirilmiş ama kaydedilmemiş.
    pub fn edited(&self, at: u64) -> bool {
        self.edits.contains_key(&at)
    }

    /// Kaydedilmemiş bayt sayısı.
    pub fn dirty(&self) -> usize {
        self.edits.len()
    }

    /// Baytı değiştirir. `join`: önceki değişiklikle aynı baytın devamı.
    pub fn set(&mut self, at: u64, v: u8, join: bool) {
        if at >= self.len {
            return;
        }
        let old = self.edits.get(&at).copied();
        self.edits.insert(at, v);
        self.redo.clear();
        match self.undo.last_mut() {
            Some(u) if join && self.joined && u.0 == at => u.2 = v,
            _ => self.undo.push((at, old, v)),
        }
        self.joined = true;
    }

    /// Geri alınan baytın yerini döndürür.
    pub fn undo(&mut self) -> Option<u64> {
        let u = self.undo.pop()?;
        match u.1 {
            Some(b) => self.edits.insert(u.0, b),
            None => self.edits.remove(&u.0),
        };
        self.redo.push(u);
        self.joined = false;
        Some(u.0)
    }

    /// Geri alınanı yineler, değişen adresi döndürür.
    pub fn redo(&mut self) -> Option<u64> {
        let u = self.redo.pop()?;
        self.edits.insert(u.0, u.2);
        self.undo.push(u);
        self.joined = false;
        Some(u.0)
    }

    /// Dosya başka bir programca değişmiş.
    pub fn changed_outside(&self) -> bool {
        stamp(&self.path).ok() != Some(self.stamp)
    }

    /// Dosyayı yeniden okur; değişiklikler bırakılır.
    pub fn reload(&mut self) -> std::io::Result<()> {
        *self = Self::open(&self.path)?;
        Ok(())
    }

    /// Yalnızca değişen baytları yerine yazar; dosyanın boyu, izinleri ve bağları değişmez.
    pub fn save(&mut self, force: bool) -> Result<usize, SaveError> {
        let io = |e: std::io::Error| SaveError::Io(crate::document::io_text(&e));
        if !force && self.changed_outside() {
            return Err(SaveError::Changed);
        }
        let mut w = std::fs::OpenOptions::new().write(true).open(&self.path).map_err(io)?;
        // Bu sırada kısalmış dosya büyütülmez.
        let len = w.metadata().map_err(io)?.len();
        self.edits.retain(|at, _| *at < len);
        let n = self.edits.len();
        // Yan yana baytlar tek seferde yazılır.
        let mut run: (u64, Vec<u8>) = (0, Vec::new());
        let mut put = |r: &(u64, Vec<u8>)| -> std::io::Result<()> {
            if !r.1.is_empty() {
                w.seek(SeekFrom::Start(r.0))?;
                w.write_all(&r.1)?;
            }
            Ok(())
        };
        for (at, b) in &self.edits {
            if run.0 + run.1.len() as u64 != *at || run.1.is_empty() {
                put(&run).map_err(io)?;
                run = (*at, Vec::new());
            }
            run.1.push(*b);
        }
        put(&run).map_err(io)?;
        w.sync_all().map_err(io)?;
        self.edits.clear();
        self.undo.clear();
        self.redo.clear();
        self.pages.clear();
        self.file = File::open(&self.path).map_err(io)?;
        self.stamp = stamp(&self.path).map_err(io)?;
        self.len = self.stamp.0;
        Ok(n)
    }

    /// Arka planda aranmak üzere aynı içeriğin kopyası.
    pub fn twin(&self) -> std::io::Result<Self> {
        let mut t = Self::open(&self.path)?;
        t.edits.clone_from(&self.edits);
        Ok(t)
    }

    /// `from`'dan başlayarak arar, sona gelince başa döner.
    pub fn find(&mut self, needle: &[u8], from: u64, forward: bool) -> Option<u64> {
        let n = needle.len() as u64;
        if n == 0 || n > self.len {
            return None;
        }
        let last = self.len - n;
        let step = (1 << 20).max(n);
        let ahead = memchr::memmem::Finder::new(needle);
        let back = memchr::memmem::FinderRev::new(needle);
        let mut buf = Vec::new();
        // Parçalar, sınırda kalan eşleşme kaçmasın diye iğne boyu kadar üst üste biner.
        let mut scan = |a: u64, b: u64| -> Option<u64> {
            let blocks = b.saturating_sub(a).div_ceil(step);
            for i in 0..blocks {
                let i = if forward { i } else { blocks - 1 - i };
                let start = a + i * step;
                let end = (start + step).min(b);
                buf.clear();
                self.file.seek(SeekFrom::Start(start)).ok()?;
                (&self.file).take(end - start + n - 1).read_to_end(&mut buf).ok()?;
                self.overlay(start, &mut buf);
                let hit = if forward { ahead.find(&buf) } else { back.rfind(&buf) };
                if let Some(h) = hit {
                    return Some(start + h as u64);
                }
            }
            None
        };
        if forward {
            scan(from.min(last + 1), last + 1).or_else(|| scan(0, from.min(last + 1)))
        } else {
            scan(0, from.min(last + 1)).or_else(|| scan(from.min(last + 1), last + 1))
        }
    }
}

/// Arama sözü: `7f 45` gibi ikişer basamaklı onaltılık baytlar ya da düz metin.
pub fn needle(q: &str) -> Vec<u8> {
    let parts: Vec<&str> = q.split_whitespace().collect();
    let hex: Option<Vec<u8>> = parts
        .iter()
        .map(|p| (p.len() == 2).then(|| u8::from_str_radix(p, 16).ok()).flatten())
        .collect();
    match hex {
        Some(v) if !v.is_empty() => v,
        _ => q.as_bytes().to_vec(),
    }
}

/// `0x1f40`, `1f40h` ya da ondalık adres.
pub fn address(s: &str) -> Option<u64> {
    let s = s.trim().replace('_', "").to_lowercase();
    match s.strip_prefix("0x").or(s.strip_suffix('h')) {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

// ---- yazılar ----

/// Dosyada bulunan bir metin parçası.
#[derive(Debug, Clone, PartialEq)]
pub struct Str {
    /// Başladığı adres.
    pub at: u64,
    /// Metnin kendisi.
    pub text: Box<str>,
    /// UTF-16.
    pub wide: bool,
}

/// En az 4 karakterlik yazılar; sınıra gelirse ikinci değer `true`.
pub fn strings(path: &Path) -> std::io::Result<(Vec<Str>, bool)> {
    /// Bir seferde okunan bayt sayısı.
    const CHUNK: usize = 1 << 20;
    let mut f = File::open(path)?;
    let mut out: Vec<Str> = Vec::new();
    let ok = |c: char| c == '\t' || (!c.is_control() && c != '\u{fffd}');
    // Süren yazılar: UTF-8 ve iki hizada UTF-16LE.
    let mut run: (u64, String) = (0, String::new());
    let mut wide: [(u64, String); 2] = Default::default();
    let mut buf: Vec<u8> = Vec::new();
    let mut base = 0u64;
    let end = |r: &mut (u64, String), wide: bool, out: &mut Vec<Str>| {
        if r.1.is_empty() {
            return;
        }
        if r.1.chars().count() >= 4 && !r.1.trim().is_empty() {
            let text: String = r.1.chars().take(400).collect();
            out.push(Str { at: r.0, text: text.into(), wide });
        }
        r.1.clear();
    };
    loop {
        let have = buf.len();
        (&mut f).take((CHUNK + 4 - have) as u64).read_to_end(&mut buf)?;
        let last = buf.len() < CHUNK + 4;
        let n = if last { buf.len() } else { CHUNK };
        let mut i = 0;
        while i < n {
            // Yazı sürmüyorken yazı başlatamayacak baytlar hızla geçilir.
            if run.1.is_empty() && wide.iter().all(|w| w.1.is_empty()) {
                let skip = buf[i..n].iter().position(|b| *b >= 0x20 || *b == b'\t');
                i = skip.map_or(n, |k| i + k);
                if i >= n {
                    break;
                }
            }
            let at = base + i as u64;
            let b = buf[i];
            // UTF-16LE: yalnızca Latin harfleri; sıfır baytlı çiftler.
            let p = (at % 2) as usize;
            if (0x20..0x7f).contains(&b) && buf.get(i + 1) == Some(&0) {
                if wide[p].1.is_empty() {
                    wide[p].0 = at;
                }
                wide[p].1.push(b as char);
            } else {
                end(&mut wide[p], true, &mut out);
            }
            let len = match b {
                0..0x80 => 1,
                0xc2..0xe0 => 2,
                0xe0..0xf0 => 3,
                0xf0..0xf5 => 4,
                _ => 0,
            };
            let c = buf
                .get(i..i + len)
                .and_then(|s| std::str::from_utf8(s).ok())
                .and_then(|s| s.chars().next());
            match c.filter(|c| ok(*c)) {
                Some(c) => {
                    if run.1.is_empty() {
                        run.0 = at;
                    }
                    if run.1.len() < 4096 {
                        run.1.push(c);
                    }
                    // Çok baytlı harfin kalanı UTF-16 olamaz.
                    if len > 1 {
                        for w in &mut wide {
                            end(w, true, &mut out);
                        }
                    }
                    i += len;
                }
                None => {
                    end(&mut run, false, &mut out);
                    i += 1;
                }
            }
            if out.len() >= MAX_STRINGS {
                out.sort_by_key(|s| s.at);
                return Ok((out, true));
            }
        }
        if last {
            break;
        }
        buf.drain(..i);
        base += i as u64;
    }
    end(&mut run, false, &mut out);
    for w in &mut wide {
        end(w, true, &mut out);
    }
    out.sort_by_key(|s| s.at);
    Ok((out, false))
}

// ---- program bilgisi ----

/// Bilgi görünümünün bir satırı.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// Bölüm başlığı.
    Head(String),
    /// Ad ve değer.
    Pair(String, String),
    /// Ad, ayrıntı ve dosyadaki yeri.
    Place(String, String, Option<u64>),
}

/// Boyutu okunur yazar.
pub fn size(n: u64) -> String {
    let mut v = n as f64;
    for u in ["B", "KB", "MB", "GB"] {
        if v < 1024.0 || u == "GB" {
            return if u == "B" { format!("{n} B") } else { format!("{v:.1} {u}") };
        }
        v /= 1024.0;
    }
    unreachable!()
}

/// İlk baytlardan dosya türü.
fn magic(b: &[u8]) -> &'static str {
    /// Bilinen dosya türlerinin ilk baytları.
    const M: &[(&[u8], &str)] = &[
        (b"\x7fELF", "ELF"),
        (b"MZ", "PE / DOS"),
        (b"\xcf\xfa\xed\xfe", "Mach-O 64"),
        (b"\xce\xfa\xed\xfe", "Mach-O 32"),
        (b"\xca\xfe\xba\xbe", "Mach-O universal / Java class"),
        (b"PK\x03\x04", "ZIP (apk, jar, docx…)"),
        (b"\x1f\x8b", "gzip"),
        (b"\xfd7zXZ", "xz"),
        (b"\x28\xb5\x2f\xfd", "zstd"),
        (b"BZh", "bzip2"),
        (b"7z\xbc\xaf\x27\x1c", "7-Zip"),
        (b"Rar!", "RAR"),
        (b"SQLite format 3", "SQLite"),
        (b"%PDF", "PDF"),
        (b"\x89PNG", "PNG"),
        (b"\xff\xd8\xff", "JPEG"),
        (b"GIF8", "GIF"),
        (b"RIFF", "RIFF (wav, webp, avi)"),
        (b"OggS", "Ogg"),
        (b"fLaC", "FLAC"),
        (b"ID3", "MP3"),
        (b"\0asm", "WebAssembly"),
        (b"GDPC", "Godot PCK"),
        (b"UF2\n", "UF2"),
        (b"dex\n", "Android DEX"),
        (b"\0\0\x01\0", "ICO"),
    ];
    M.iter().find(|m| b.starts_with(m.0)).map_or("", |m| m.1)
}

/// Boyut, tür; programsa mimari, kitaplıklar, bölümler ve semboller. Bozuk dosyada okunabildiği kadarı döner.
pub fn info(path: &Path) -> Vec<Row> {
    let pair = |a: &str, b: String| Row::Pair(a.into(), b);
    let mut out = Vec::new();
    let Ok(mut file) = File::open(path) else { return out };
    let len = file.metadata().map_or(0, |m| m.len());
    let mut head = Vec::new();
    let _ = (&mut file).take(64).read_to_end(&mut head);
    let kind = match magic(&head) {
        "" => s!("tanınmadı", "unknown"),
        k => k,
    };
    out.push(pair(s!("Boyut", "Size"), format!("{} ({len})", size(len))));
    out.push(pair(s!("Tür", "Type"), kind.into()));
    // Bozuk dosyanın çözümleyicide yol açacağı çökme editöre ulaşmaz.
    crate::preview::GUARDED.set(true);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let cache = ReadCache::new(file);
        program(&cache)
    }));
    crate::preview::GUARDED.set(false);
    if let Ok(v) = r {
        out.extend(v);
    }
    out
}

/// Program dosyasının üst bilgisini, kütüphanelerini, bölümlerini ve sembollerini listeler.
fn program<'d, R: ReadRef<'d>>(data: R) -> Vec<Row> {
    let mut out = Vec::new();
    let Ok(o) = object::File::parse(data) else { return out };
    let pair = |a: &str, b: String| Row::Pair(a.into(), b);
    out.push(pair(
        s!("Mimari", "Architecture"),
        format!(
            "{:?}, {} bit, {:?}",
            o.architecture(),
            if o.is_64() { 64 } else { 32 },
            o.endianness()
        ),
    ));
    out.push(pair(s!("Kullanım", "Kind"), format!("{:?}", o.kind())));
    let sections: Vec<_> = o
        .sections()
        .map(|x| {
            let name = String::from_utf8_lossy(x.name_bytes().unwrap_or_default()).into_owned();
            (name, x.address(), x.size(), x.file_range())
        })
        .collect();
    let place = |addr: u64| {
        sections.iter().find_map(|x| {
            let (off, size) = x.3?;
            (addr >= x.1 && addr - x.1 < size).then(|| off + (addr - x.1))
        })
    };
    if o.entry() != 0 {
        // Mach-O girişi adres değil, dosyadaki yer olarak yazar.
        let mach = o.format() == object::BinaryFormat::MachO;
        let at = place(o.entry()).or(mach.then(|| o.entry()));
        out.push(Row::Place(
            s!("Giriş adresi", "Entry point").into(),
            format!("0x{:x}", o.entry()),
            at,
        ));
    }
    let mut libs = needed(data);
    if libs.is_empty() {
        for i in o.imports().into_iter().flatten().flatten() {
            let l = String::from_utf8_lossy(i.library()).into_owned();
            if !l.is_empty() && !libs.iter().any(|x| x.eq_ignore_ascii_case(&l)) {
                libs.push(l);
            }
        }
    }
    if !libs.is_empty() {
        out.push(Row::Head(f!("Bağlı kütüphaneler ({})", "Linked libraries ({})", libs.len())));
        out.extend(libs.into_iter().map(|l| Row::Place(l, String::new(), None)));
    }
    if !sections.is_empty() {
        out.push(Row::Head(f!("Bölümler ({})", "Sections ({})", sections.len())));
        out.extend(sections.iter().map(|x| {
            Row::Place(x.0.clone(), format!("0x{:x} · {}", x.1, size(x.2)), x.3.map(|r| r.0))
        }));
    }
    let mut syms: Vec<(u64, String, u64)> = o
        .symbols()
        .chain(o.dynamic_symbols())
        .filter(|x| x.is_definition())
        .take(MAX_SYMBOLS)
        .map(|x| {
            let name = String::from_utf8_lossy(x.name_bytes().unwrap_or_default()).into_owned();
            (x.address(), name, x.size())
        })
        .filter(|x| !x.1.is_empty())
        .collect();
    syms.sort();
    syms.dedup();
    if !syms.is_empty() {
        out.push(Row::Head(f!("Semboller ({})", "Symbols ({})", syms.len())));
        out.extend(syms.into_iter().map(|(a, n, z)| {
            let z = if z > 0 { format!(" · {}", size(z)) } else { String::new() };
            Row::Place(n, format!("0x{a:x}{z}"), place(a))
        }));
    }
    out
}

/// ELF'in `DT_NEEDED` kayıtları.
fn needed<'d, R: ReadRef<'d>>(data: R) -> Vec<String> {
    /// 32 ve 64 bit için ortak okuyucu.
    fn read<'d, H: FileHeader<Endian = Endianness>, R: ReadRef<'d>>(
        data: R,
    ) -> object::Result<Vec<String>> {
        let h = H::parse(data)?;
        let e = h.endian()?;
        let sections = h.sections(e, data)?;
        let mut out = Vec::new();
        if let Some((dynamic, link)) = sections.dynamic(e, data)? {
            let strings = sections.strings(e, data, link)?;
            for d in dynamic {
                if d.tag(e) == object::elf::DT_NEEDED {
                    out.push(String::from_utf8_lossy(d.string(e, strings)?).into_owned());
                }
            }
        }
        Ok(out)
    }
    read::<object::elf::FileHeader64<Endianness>, R>(data)
        .or_else(|_| read::<object::elf::FileHeader32<Endianness>, R>(data))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baytları geçici dosyaya yazar.
    fn tmp(b: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.bin");
        std::fs::write(&p, b).unwrap();
        (d, p)
    }

    /// Değiştirme, geri alma, yineleme ve kaydetme.
    #[test]
    fn edit_undo_save() {
        let (_d, p) = tmp(b"\0ABCDEF");
        let mut h = HexFile::open(&p).unwrap();
        assert_eq!((h.len, h.byte(1), h.byte(7)), (7, Some(b'A'), None));
        // İki basamak tek adımdır.
        h.set(1, 0x50, false);
        h.set(1, 0x5a, true);
        h.set(2, b'Y', false);
        h.set(99, 1, false);
        assert_eq!((h.dirty(), h.read(0, 100)), (2, b"\0ZYCDEF".to_vec()));
        assert_eq!((h.undo(), h.undo(), h.undo()), (Some(2), Some(1), None));
        assert_eq!((h.dirty(), h.byte(1)), (0, Some(b'A')));
        assert_eq!((h.redo(), h.redo(), h.redo()), (Some(1), Some(2), None));
        h.set(5, 0, false);
        assert_eq!(h.save(false), Ok(3));
        assert_eq!(std::fs::read(&p).unwrap(), b"\0ZYCD\0F");
        assert!(h.dirty() == 0 && !h.changed_outside() && h.byte(5) == Some(0));
        // Dışarıdan değişen dosyanın üstüne sormadan yazılmaz.
        h.set(0, 9, false);
        std::fs::write(&p, b"\0bambaska").unwrap();
        assert!(h.changed_outside());
        assert_eq!(h.save(false), Err(SaveError::Changed));
        assert_eq!(std::fs::read(&p).unwrap(), b"\0bambaska");
        h.reload().unwrap();
        assert_eq!((h.len, h.dirty()), (9, 0));
        // Kısalmış dosyaya zorla yazınca boyu değişmez.
        h.set(0, b'x', false);
        h.set(8, b'x', false);
        std::fs::write(&p, b"\0abc").unwrap();
        assert_eq!((h.save(true), std::fs::read(&p).unwrap()), (Ok(1), b"xabc".to_vec()));
        assert_eq!((h.len, h.dirty()), (4, 0));
        assert!(HexFile::open(Path::new("/yok/x")).is_err());
        let (_d, p) = tmp(b"");
        let mut h = HexFile::open(&p).unwrap();
        assert_eq!((h.byte(0), h.find(b"a", 0, true)), (None, None));
    }

    /// Parça sınırındaki eşleşme bulunur, adres yazımları çözülür.
    #[test]
    fn search_and_address() {
        // Eşleşme parça sınırına denk gelir.
        let mut b = vec![0u8; 3 * PAGE as usize];
        let edge = PAGE as usize - 2;
        b[edge..edge + 4].copy_from_slice(b"iGne");
        b[10..14].copy_from_slice(b"iGne");
        let (_d, p) = tmp(&b);
        let mut h = HexFile::open(&p).unwrap();
        let (e, n) = (edge as u64, needle("iGne"));
        assert_eq!(
            (h.find(&n, 0, true), h.find(&n, 11, true), h.find(&n, e + 1, true)),
            (Some(10), Some(e), Some(10))
        );
        assert_eq!((h.find(&n, e, false), h.find(&n, 10, false)), (Some(10), Some(e)));
        // Kaydedilmemiş bayt da aranır.
        h.set(e, b'x', false);
        assert_eq!(h.twin().unwrap().find(&n, 11, true), Some(10));
        assert_eq!(
            (needle("7f 45"), needle("7f4"), needle("ab")),
            (vec![0x7f, 0x45], b"7f4".to_vec(), vec![0xab])
        );
        assert_eq!(
            (address("0x1F"), address("1fh"), address(" 31 "), address("zz")),
            (Some(31), Some(31), Some(31), None)
        );
    }

    /// UTF-8 ve UTF-16 metinler bulunur.
    #[test]
    fn text_strings() {
        let mut b = b"\0\x01merhaba dunya\0abc\0".to_vec();
        b.extend("Işık şişe".as_bytes());
        b.push(0xff);
        let at = b.len() as u64;
        b.extend("GenisYazi".encode_utf16().flat_map(u16::to_le_bytes));
        b.extend([0, 0, 7]);
        let (_d, p) = tmp(&b);
        let (v, more) = strings(&p).unwrap();
        let v: Vec<_> = v.iter().map(|s| (s.at, &*s.text, s.wide)).collect();
        assert_eq!(
            v,
            [(2, "merhaba dunya", false), (20, "Işık şişe", false), (at, "GenisYazi", true)]
        );
        assert!(!more);
        // Parça sınırını aşan yazı bölünmez.
        let mut b = vec![0u8; (1 << 20) - 6];
        b.extend("sınırdaki uzun yazı".as_bytes());
        let (_d, p) = tmp(&b);
        let v = strings(&p).unwrap().0;
        assert_eq!((v.len(), &*v[0].text), (1, "sınırdaki uzun yazı"));
    }

    /// Testin kendi programının bilgileri okunur.
    #[test]
    fn program_info() {
        // Testin kendisi her sistemde gerçek bir programdır (ELF, PE ya da Mach-O).
        let exe = std::env::current_exe().unwrap();
        assert!(is_binary(&exe));
        let v = info(&exe);
        let head = |h: &str| v.iter().any(|r| matches!(r, Row::Head(s) if s.starts_with(h)));
        assert!(head("Bölümler") && head("Bağlı kütüphaneler"), "{:?}", &v[..v.len().min(12)]);
        let text = |r: &Row| matches!(r, Row::Place(n, _, Some(o)) if n.contains("text") && *o > 0);
        assert!(v.iter().any(text));
        // Kesilmiş ve bozulmuş dosyalar çökertmez.
        let b = std::fs::read(&exe).unwrap();
        let b = &b[..b.len().min(300_000)];
        let mut n = 7u64;
        for i in 0..150 {
            let mut c = b[..(b.len() * (i % 10 + 1) / 10)].to_vec();
            for _ in 0..40 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let k =
                    (n >> 20) as usize % c.len().min(if i % 2 == 0 { 1024 } else { usize::MAX });
                c[k] = (n >> 50) as u8;
            }
            let (_d, p) = tmp(&c);
            assert!(info(&p).len() >= 2);
        }
        let (_d, p) = tmp(b"PK\x03\x04\0\0");
        assert_eq!(info(&p)[1], Row::Pair("Tür".into(), "ZIP (apk, jar, docx…)".into()));
        assert_eq!(
            (size(5), size(1536), size(3 << 30)),
            ("5 B".into(), "1.5 KB".into(), "3.0 GB".into())
        );
    }
}
