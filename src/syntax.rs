//! Arka planda artımlı renklendirme.
//!
//! İşçi, her belge için 64 satırda bir çözümleme durumu saklar. Düzenlemeden sonra en yakın
//! durumdan başlar ve yalnızca ekrana gereken yere kadar ilerler.

use crate::document::ext_of;
use crate::theme::Theme as Look;
use crate::{Msg, Tx};
use ratatui::style::{Color, Modifier};
use ropey::Rope;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use syntect::highlighting::{
    FontStyle, HighlightState, Highlighter as Hl, RangedHighlightIterator, Theme,
};
use syntect::parsing::{
    ParseState, ScopeStack, SyntaxDefinition, SyntaxReference, SyntaxSet, SyntaxSetBuilder,
};

/// Aynı biçimdeki yan yana karakterler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// Karakter sayısı.
    pub len: usize,
    /// Yazı rengi.
    pub fg: Color,
    /// Kalın, italik gibi biçimler.
    pub mods: Modifier,
}
/// Bir satırın renk parçaları.
pub type Spans = Arc<[Span]>;

/// Bundan büyük metin renklendirilmez.
pub const MAX_BYTES: usize = 5 << 20;
/// Bundan uzun satır renklendirilmez.
pub const MAX_LINE: usize = 10_000;
/// Kaç satırda bir çözümleyici durumunun saklandığı.
const STEP: usize = 64;

/// yont ile gelen dil kuralları.
pub fn set() -> &'static SyntaxSet {
    /// yont ile gelen kurallar.
    static S: OnceLock<SyntaxSet> = OnceLock::new();
    S.get_or_init(two_face::syntax::extra_newlines)
}

/// Dil paketlerinin renklendirmeleri: uzantılar ve kendi kümesi.
type User = Vec<(Vec<String>, &'static SyntaxSet)>;
/// Kullanıcının dil paketlerinden gelen kurallar.
static USER: RwLock<User> = RwLock::new(Vec::new());

/// Paketlerin `.sublime-syntax` dosyalarını yükler; okunamayanları bildirir.
/// Kümeler program sonuna kadar bellekte kalır, çünkü açık belgeler onlara bağlıdır.
pub fn set_user(list: Vec<(Vec<String>, String, String)>) -> Vec<String> {
    /// Bir kez yüklenmiş kullanıcı kuralları; yeniden yüklemede bellek büyümez.
    static KEPT: Mutex<Vec<(String, &'static SyntaxSet)>> = Mutex::new(Vec::new());
    let (mut out, mut bad) = (User::new(), Vec::new());
    for (exts, text, name) in list {
        let mut kept = KEPT.lock().unwrap();
        let old = kept.iter().find(|k| k.0 == text).map(|k| k.1);
        let set = old.or_else(|| match SyntaxDefinition::load_from_str(&text, true, None) {
            Ok(d) => {
                let mut b = SyntaxSetBuilder::new();
                b.add(d);
                let s: &'static SyntaxSet = Box::leak(Box::new(b.build()));
                kept.push((text.clone(), s));
                Some(s)
            }
            Err(e) => {
                bad.push(format!("{name}: {e}"));
                None
            }
        });
        out.extend(set.map(|s| (exts, s)));
    }
    *USER.write().unwrap() = out;
    bad
}

/// GNU yazımlı assembly'nin kuralı; hazır kümede yoktur.
fn asm_set() -> &'static SyntaxSet {
    /// Bir kez derlenmiş küme.
    static S: OnceLock<SyntaxSet> = OnceLock::new();
    S.get_or_init(|| {
        let text = include_str!("asm.sublime-syntax");
        let mut b = SyntaxSetBuilder::new();
        b.add(SyntaxDefinition::load_from_str(text, true, None).expect("asm.sublime-syntax"));
        b.build()
    })
}

/// Sözdiziminin ait olduğu küme.
fn set_of(syn: &SyntaxReference) -> &'static SyntaxSet {
    let user = USER.read().unwrap();
    user.iter()
        .map(|u| u.1)
        .chain([asm_set()])
        .find(|s| s.syntaxes().iter().any(|x| std::ptr::eq(x, syn)))
        .unwrap_or_else(set)
}

/// Kuralı adıyla bulur; kullanıcınınkiler önce gelir.
fn by_name(name: &str) -> Option<&'static SyntaxReference> {
    let user = USER.read().unwrap();
    user.iter()
        .find_map(|u| u.1.find_syntax_by_name(name))
        .or_else(|| asm_set().find_syntax_by_name(name))
        .or_else(|| set().find_syntax_by_name(name))
}

/// Temanın kod renkleri: hazır bir temadan ya da kendi paletinden.
fn theme(t: &Look) -> &'static Theme {
    /// Gömülü temalar.
    static T: OnceLock<two_face::theme::EmbeddedLazyThemeSet> = OnceLock::new();
    /// Paletlerden kurulanlar; aynı palet bellekte ikinci kez yer tutmaz.
    static OWN: Mutex<Vec<([Color; 10], &'static Theme)>> = Mutex::new(Vec::new());
    if let Some(name) = t.syntax {
        return T.get_or_init(two_face::theme::extra).get(name);
    }
    let key = [t.fg, t.dim, t.sub, t.accent, t.blue, t.teal, t.green, t.yellow, t.orange, t.red];
    let mut own = OWN.lock().unwrap();
    if let Some(x) = own.iter().find(|x| x.0 == key) {
        return x.1;
    }
    let made: &'static Theme = Box::leak(Box::new(from_palette(t)));
    own.push((key, made));
    made
}

/// Arayüz paletinden kod renkleri kurar; anahtar sözcükler vurgu rengindedir.
fn from_palette(t: &Look) -> Theme {
    use syntect::highlighting::{Color as Rgba, StyleModifier, ThemeItem, ThemeSettings};
    let rgb = |c: Color| match c {
        Color::Rgb(r, g, b) => Some(Rgba { r, g, b, a: 255 }),
        _ => None,
    };
    let item = |scope: &str, c: Color, font: FontStyle| ThemeItem {
        scope: scope.parse().expect("kapsam"),
        style: StyleModifier { foreground: rgb(c), background: None, font_style: Some(font) },
    };
    let (no, it, bold) = (FontStyle::empty(), FontStyle::ITALIC, FontStyle::BOLD);
    Theme {
        settings: ThemeSettings { foreground: rgb(t.fg), ..Default::default() },
        scopes: vec![
            item("punctuation, meta.brace", t.sub, no),
            item("keyword, storage", t.accent, no),
            item("keyword.operator", t.teal, no),
            item("string, markup.raw", t.green, no),
            item("constant, support.constant", t.orange, no),
            item("constant.character.escape, string.regexp", t.teal, no),
            item("entity.name.function, support.function, variable.function", t.blue, no),
            item("entity.name.type, entity.name.class, entity.name.struct", t.yellow, no),
            item("entity.name.enum, entity.name.trait, entity.name.interface", t.yellow, no),
            item("entity.name.namespace, entity.name.module", t.yellow, no),
            item("support.type, support.class, entity.other.inherited-class", t.yellow, no),
            item("variable.parameter", t.fg, it),
            item("variable.language, variable.annotation", t.red, no),
            item("meta.annotation, meta.decorator, meta.attribute", t.orange, no),
            item("entity.name.tag", t.red, no),
            item("entity.other.attribute-name", t.yellow, no),
            item("markup.heading, entity.name.section", t.accent, bold),
            item("markup.bold", t.orange, bold),
            item("markup.italic", t.orange, it),
            item("markup.underline.link", t.blue, no),
            item("markup.inserted", t.green, no),
            item("markup.deleted, invalid", t.red, no),
            item("comment, punctuation.definition.comment", t.dim, it),
        ],
        ..Default::default()
    }
}

/// Dosyanın kuralı; uzantısı yetmeyen dosyada metnine de bakılır.
pub fn syntax_of(path: Option<&Path>, text: &str) -> Option<&'static SyntaxReference> {
    // `.asm` hem x86'nın NASM yazımı hem RISC-V ve MIPS'in GNU yazımı için kullanılır.
    let gnu = |p: &Path| {
        let e = ext_of(p);
        e == "asm" && crate::asm::dialect(&e, text) == crate::asm::Dialect::Gnu
    };
    if path.is_some_and(gnu) {
        return asm_set().syntaxes().first();
    }
    syntax_for(path, text.split_inclusive('\n').next().unwrap_or(""))
}

/// Dosyanın kuralı: uzantıya, sonra ilk satıra bakılır.
pub fn syntax_for(path: Option<&Path>, first_line: &str) -> Option<&'static SyntaxReference> {
    if let Some(e) = path.map(ext_of) {
        let user = USER.read().unwrap();
        let hit = user
            .iter()
            .find(|u| u.0.iter().any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(&e)));
        if let Some(s) = hit.and_then(|u| u.1.syntaxes().first()) {
            return Some(s);
        }
    }
    let s = set();
    let by_ext = |e: &str| {
        let e = match e {
            "ino" | "pde" => "cpp",
            "shader" | "hlsl" | "cginc" | "wgsl" | "gdshader" => "glsl",
            "jsonc" | "json5" | "webmanifest" => "json",
            "mjs" | "cjs" => "js",
            "mts" | "cts" => "ts",
            "kts" => "kt",
            "markdown" => "md",
            "bashrc" | "zshrc" | "env" => "sh",
            "fasm" | "nasm" => "asm",
            "wat" => "lisp",
            "s" => return asm_set().syntaxes().first(),
            e => e,
        };
        s.find_syntax_by_extension(e).or_else(|| s.find_syntax_by_token(e))
    };
    path.and_then(|p| {
        let name = p.file_name()?.to_string_lossy().into_owned();
        s.find_syntax_by_extension(&name).or_else(|| by_ext(&ext_of(p)))
    })
    .or_else(|| s.find_syntax_by_first_line(first_line))
    .filter(|x| x.name != "Plain Text")
}

/// Markdown kod bloklarındaki dil adından.
pub fn syntax_by_token(t: &str) -> Option<&'static SyntaxReference> {
    syntax_for(Some(Path::new(&format!("x.{t}"))), "")
}

/// syntect rengini ekran rengine çevirir.
fn color(c: syntect::highlighting::Color) -> Color {
    Color::Rgb(c.r, c.g, c.b)
}

/// Satır başındaki çözümleyici durumu.
#[derive(Clone)]
struct St {
    /// Kuralın ait olduğu küme.
    set: &'static SyntaxSet,
    /// Dil çözümleyicisi.
    parse: ParseState,
    /// Renk durumu.
    hl: HighlightState,
}

impl St {
    /// Dosya başındaki durum.
    fn new(syn: &SyntaxReference, h: &Hl) -> Self {
        Self {
            set: set_of(syn),
            parse: ParseState::new(syn),
            hl: HighlightState::new(h, ScopeStack::new()),
        }
    }

    /// Satırı renklendirir ve durumu ilerletir.
    fn line(&mut self, line: &str, h: &Hl) -> Spans {
        if line.len() > MAX_LINE {
            return Arc::from([]);
        }
        let Ok(ops) = self.parse.parse_line(line, self.set) else { return Arc::from([]) };
        let mut out: Vec<Span> = Vec::new();
        for (style, text, _) in RangedHighlightIterator::new(&mut self.hl, &ops, line, h) {
            let len = text.trim_end_matches(['\n', '\r']).chars().count();
            if len == 0 {
                continue;
            }
            let mut mods = Modifier::empty();
            for (f, m) in [
                (FontStyle::BOLD, Modifier::BOLD),
                (FontStyle::ITALIC, Modifier::ITALIC),
                (FontStyle::UNDERLINE, Modifier::UNDERLINED),
            ] {
                if style.font_style.contains(f) {
                    mods |= m;
                }
            }
            let fg = color(style.foreground);
            match out.last_mut() {
                Some(l) if l.fg == fg && l.mods == mods => l.len += len,
                _ => out.push(Span { len, fg, mods }),
            }
        }
        out.into()
    }
}

/// Küçük metinler için eşzamanlı renklendirme (önizlemedeki kod blokları, fark görünümü).
pub fn highlight_text(text: &str, syn: &SyntaxReference, look: &Look) -> Vec<Spans> {
    let h = Hl::new(theme(look));
    let mut st = St::new(syn, &h);
    text.split_inclusive('\n').map(|l| st.line(l, &h)).collect()
}

/// Renklendirme iş parçacığına istek.
pub enum Req {
    /// Metin değişti.
    Update {
        /// Belgenin kimliği.
        doc: u64,
        /// Metnin sürümü.
        version: u64,
        /// Metin.
        rope: Rope,
        /// Kuralın adı.
        syntax: &'static str,
        /// İlk değişen satır.
        from: usize,
        /// Görünen satırlar.
        view: Range<usize>,
    },
    /// Görünüm kaydı.
    View {
        /// Belgenin kimliği.
        doc: u64,
        /// Görünen satırlar.
        view: Range<usize>,
    },
    /// Belge kapandı.
    Close(u64),
    /// Renk teması değişti.
    Theme(Look),
}

/// Bir belgenin renklendirme işi.
struct Job {
    /// Metnin sürümü.
    version: u64,
    /// Metin.
    rope: Rope,
    /// Kural.
    syntax: &'static SyntaxReference,
    /// `states[i]`, `i * STEP` numaralı satırın başındaki durumdur.
    states: Vec<St>,
    /// Baştan buraya kadar kesin renklendirildi.
    done: usize,
    /// Görünen satırlar; önce bunlar yapılır.
    view: Range<usize>,
    /// Yukarısı bitmeden, tahminle renklendirilen satırlar.
    guessed: Range<usize>,
}

/// Renklendirme iş parçacığına bağlantı.
pub struct Highlighter {
    /// İstek kuyruğu.
    tx: Sender<Req>,
}

impl Highlighter {
    /// İş parçacığını başlatır.
    pub fn spawn(out: Tx, look: Look) -> Self {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("highlight".into())
            .spawn(move || work(rx, out, look))
            .expect("iş parçacığı");
        Self { tx }
    }
    /// İstek gönderir.
    pub fn send(&self, r: Req) {
        let _ = self.tx.send(r);
    }
}

/// İstekleri alır, görünen satırlardan başlayarak renklendirir.
fn work(rx: Receiver<Req>, out: Tx, mut look: Look) {
    let mut jobs: HashMap<u64, Job> = HashMap::new();
    'main: loop {
        let busy = jobs.values().any(|j| j.done < j.view.end.min(j.rope.len_lines()));
        // İş yoksa beklenir; varsa yalnızca birikmiş istekler alınır.
        let mut next = if busy { rx.try_recv().ok() } else { rx.recv().ok().or_else(|| None) };
        if next.is_none() && !busy {
            return;
        }
        while let Some(r) = next {
            match r {
                Req::Update { doc, version, rope, syntax, from, view } => {
                    let Some(syn) = by_name(syntax) else { continue 'main };
                    let j = jobs.entry(doc).or_insert_with(|| Job {
                        version,
                        rope: rope.clone(),
                        syntax: syn,
                        states: Vec::new(),
                        done: 0,
                        view: 0..0,
                        guessed: 0..0,
                    });
                    if !std::ptr::eq(j.syntax, syn) {
                        j.states.clear();
                        j.syntax = syn;
                    }
                    j.states.truncate(from / STEP + 1);
                    j.done =
                        j.done.min(from / STEP * STEP).min(j.states.len().saturating_sub(1) * STEP);
                    (j.version, j.rope, j.view, j.guessed) = (version, rope, view, 0..0);
                }
                Req::View { doc, view } => {
                    if let Some(j) = jobs.get_mut(&doc) {
                        j.view = view;
                    }
                }
                Req::Close(d) => {
                    jobs.remove(&d);
                }
                Req::Theme(d) => {
                    look = d;
                    for j in jobs.values_mut() {
                        j.states.clear();
                        (j.done, j.guessed) = (0, 0..0);
                    }
                }
            }
            next = rx.try_recv().ok();
        }
        let h = Hl::new(theme(&look));
        for (&doc, j) in &mut jobs {
            let total = j.rope.len_lines();
            let end = j.view.end.min(total);
            if j.done >= end {
                continue;
            }
            // Uzak bir yere atlandıysa önce yaklaşık renk gösterilir, kesin sonuç ardından gelir.
            if j.view.start > j.done + 2000
                && !(j.guessed.start <= j.view.start && end <= j.guessed.end)
            {
                let first = j.view.start.saturating_sub(40);
                let mut st = St::new(j.syntax, &h);
                let lines =
                    (first..end).map(|l| st.line(&j.rope.line(l).to_string(), &h)).collect();
                j.guessed = first..end;
                let _ = out.send(Msg::Highlight { doc, version: j.version, first, lines });
            }
            if j.states.is_empty() {
                j.states.push(St::new(j.syntax, &h));
                j.done = 0;
            }
            let first = j.done;
            let mut st = j.states[first / STEP].clone();
            let stop = (first + STEP * 4).min(total);
            let mut lines = Vec::with_capacity(stop - first);
            for l in first..stop {
                if l > first && l % STEP == 0 {
                    j.states.truncate(l / STEP);
                    j.states.push(st.clone());
                }
                lines.push(st.line(&j.rope.line(l).to_string(), &h));
            }
            if stop % STEP == 0 {
                j.states.truncate(stop / STEP);
                j.states.push(st);
            }
            j.done = stop;
            // Son dilim yarım kaldıysa sonraki sefere baştan alınır; `done` hep bir durumun üstündedir.
            if out.send(Msg::Highlight { doc, version: j.version, first, lines }).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Metni, düzenlemelerle birlikte renklendirip sonucu bekler.
    fn all(text: &str, syn: &'static str, edits: &[(usize, &str)]) -> Vec<Spans> {
        let (tx, rx) = crate::test_channel();
        let h = Highlighter::spawn(tx, crate::theme::DARK);
        let mut rope = Rope::from_str(text);
        let n = |r: &Rope| 0..r.len_lines();
        h.send(Req::Update {
            doc: 1,
            version: 0,
            rope: rope.clone(),
            syntax: syn,
            from: 0,
            view: n(&rope),
        });
        let mut v = 0;
        let mut res: Vec<Spans> = Vec::new();
        let drain = |v: u64, total: usize, res: &mut Vec<Spans>| {
            res.resize(total, Arc::from([]));
            loop {
                let Ok(Msg::Highlight { version, first, lines, .. }) =
                    rx.recv_timeout(std::time::Duration::from_secs(20))
                else {
                    panic!("sonuç yok")
                };
                if version != v {
                    continue;
                }
                let end = first + lines.len();
                res[first..end].clone_from_slice(&lines);
                if end >= total {
                    return;
                }
            }
        };
        drain(0, rope.len_lines(), &mut res);
        for (line, s) in edits {
            v += 1;
            rope.insert(rope.line_to_char(*line), s);
            h.send(Req::Update {
                doc: 1,
                version: v,
                rope: rope.clone(),
                syntax: syn,
                from: *line,
                view: n(&rope),
            });
            drain(v, rope.len_lines(), &mut res);
        }
        res
    }

    /// Parça parça renklendirme, baştan renklendirmeyle aynıdır.
    #[test]
    fn incremental_matches_full_highlight() {
        let base: String =
            (0..400).map(|i| format!("fn f{i}() {{ let s = \"x\"; }} // y\n")).collect();
        let edits = [(300, "/* aç\n"), (130, "*/ let a = 1;\n"), (305, "kapa */\n")];
        let got = all(&base, "Rust", &edits);
        let mut r = Rope::from_str(&base);
        for (l, s) in edits {
            r.insert(r.line_to_char(l), s);
        }
        let want = highlight_text(
            &r.to_string(),
            set().find_syntax_by_name("Rust").unwrap(),
            &crate::theme::DARK,
        );
        assert_eq!(got[..want.len()], want[..]);
        assert!(want[0].len() > 3);
    }

    /// Sık kullanılan uzantı ve dosya adlarının kuralı vardır.
    #[test]
    fn languages() {
        for e in [
            "rs", "ino", "shader", "py", "ts", "tsx", "go", "gd", "dart", "kt", "cs", "md", "toml",
            "yaml", "fish", "vue", "zig", "lua",
        ] {
            assert!(syntax_for(Some(Path::new(&format!("a.{e}"))), "").is_some(), "{e}");
        }
        for f in ["Dockerfile", "Makefile", "CMakeLists.txt", ".gitignore"] {
            assert!(syntax_for(Some(Path::new(f)), "").is_some(), "{f}");
        }
        assert_eq!(
            syntax_for(Some(Path::new("calis")), "#!/usr/bin/env python3\n").unwrap().name,
            "Python"
        );
        assert!(syntax_for(Some(Path::new("a.bilinmeyen")), "").is_none());
    }
}
