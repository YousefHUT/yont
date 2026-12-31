//! Vim kipleri: tuşları çözer ve metin tamponuna uygular. Arayüzü bilmez; ondan istediklerini `Out` ile söyler.

use crate::text::buffer::{Buffer, Caret};
use crate::text::indent;
use crate::text::words::{self, Class};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;
use std::ops::Range;

/// Düzenleme kipi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Tuşlar komuttur.
    #[default]
    Normal,
    /// Tuşlar yazıdır.
    Insert,
    /// Karakter karakter seçim.
    Visual,
    /// Satır satır seçim.
    VisualLine,
}

impl Mode {
    /// Durum satırında yazan ad; Vim'deki gibi her dilde aynıdır.
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Visual => "VISUAL",
            Self::VisualLine => "V-LINE",
        }
    }

    /// Seçim kiplerinden biri.
    pub fn visual(self) -> bool {
        matches!(self, Self::Visual | Self::VisualLine)
    }
}

/// Motorun arayüzden istediği iş.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Tuş işlendi.
    Done,
    /// Tuş Vim'e ait değil; yont'un kendi komutu çalışır.
    Pass,
    /// Seçili satırlar yoruma çevrilir ya da yorumdan çıkarılır.
    Comment,
    /// Seçili satırların girintisi düzeltilir.
    Reindent,
    /// Arama satırı açılır; `true` geriye doğru arar.
    Find(bool),
    /// Sonraki sonuca gidilir; `false` ters yönde.
    Next(bool),
    /// Sözcük aranır; `false` geriye doğru.
    Star(String, bool),
    /// Komut satırı, verilen metinle açılır.
    Ex(String),
    /// Görünüm kayar: `z` imleç ortada, `t` üstte, `b` altta.
    Scroll(char),
    /// Salt okunur belge değiştirilmek istendi.
    ReadOnly,
}

/// İmleç hareketi.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Motion {
    /// `h`
    Left,
    /// `l`
    Right,
    /// `j`
    Down,
    /// `k`
    Up,
    /// Enter: alt satırın ilk harfi.
    NextLine,
    /// `w`, `W`
    Word(bool),
    /// `b`, `B`
    Back(bool),
    /// `e`, `E`
    End(bool),
    /// `ge`, `gE`
    BackEnd(bool),
    /// `0`
    Zero,
    /// `^`
    First,
    /// `$`
    Last,
    /// `gg`
    Top,
    /// `G`
    Bottom,
    /// `f F t T`: aranan harf, harfin önünde dur, geriye.
    Find(char, bool, bool),
    /// `;` ve `,`: son harf araması, ters yönde mi.
    Again(bool),
    /// `{`
    ParaUp,
    /// `}`
    ParaDown,
    /// `%`
    Match,
    /// Yarım ya da tam sayfa: (aşağı, tam).
    Page(bool, bool),
}

/// İşlemin uygulanacağı yer.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    /// Hareketin geçtiği metin.
    Motion(Motion),
    /// Metin nesnesi: çevresiyle birlikte mi, türü.
    Object(bool, char),
    /// Bulunulan satır (`dd`).
    Line,
}

/// Çözülmüş komut.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cmd {
    /// İşlem ve yeri. İşlemler: `d c y > < =`, `u U ~` harf büyüklüğü, `/` yorum.
    Op(char, Target),
    /// Yalnızca hareket.
    Move(Motion),
    /// Tek tuşluk iş.
    Act(char),
    /// `g` ile başlayan tek iş.
    G(char),
    /// `r` ile yazılacak harf.
    Replace(char),
    /// `z` ile görünüm kaydırma.
    Z(char),
}

/// Tuş çözmenin sonucu.
#[derive(Debug, PartialEq)]
enum Parse {
    /// Komut tamamlanmadı.
    More,
    /// Böyle bir komut yok.
    Bad,
    /// Yazmaç, sayı ve komut.
    Ok(Option<char>, Option<usize>, Cmd),
}

/// `.` ile yinelenecek değişiklik.
#[derive(Debug, Clone)]
struct Change {
    /// Kullanılan yazmaç.
    reg: Option<char>,
    /// Yazılan sayı.
    count: Option<usize>,
    /// Komut.
    cmd: Cmd,
    /// Seçim üzerinde yapıldıysa satır sayısı, son satırdaki karakter sayısı ve satır kipi.
    area: Option<(usize, usize, bool)>,
    /// Ardından yazılan metin.
    text: String,
}

/// Süren yazma.
#[derive(Debug, Clone)]
struct Typing {
    /// Başladığı yer.
    start: usize,
    /// Başlarken metnin uzunluğu.
    len: usize,
    /// Geri alma geçmişindeki işaret.
    mark: usize,
    /// Yazılanın kaç kez yineleneceği.
    count: usize,
}

/// Yazmaç: metin ve satır satır mı kopyalandığı.
type Register = (String, bool);

/// Vim durumunun tamamı.
#[derive(Debug, Default)]
pub struct Vim {
    /// Geçerli kip.
    pub mode: Mode,
    /// Belge değiştirilemez.
    pub read_only: bool,
    /// Bir sayfadaki satır sayısı.
    pub page: usize,
    /// Yapıştırmadan önce okunan pano; yazmaçtan farklıysa o kullanılır.
    pub clip: Option<String>,
    /// Panoya gidecek yeni metin.
    pub yanked: Option<String>,
    /// Tamamlanmamış komutun tuşları.
    keys: Vec<char>,
    /// Seçimin sabit ucu.
    anchor: usize,
    /// Seçimin hareketli ucu; imleç burada çizilir.
    head: usize,
    /// Tampona yazılan son seçim; başka biri değiştirdiyse yeniden okunur.
    shown: Option<Caret>,
    /// Yukarı ve aşağı giderken korunan sütun.
    goal: Option<usize>,
    /// Son `f F t T` araması.
    found: Option<Motion>,
    /// Yazmaçlar; `"` adsız olandır.
    registers: HashMap<char, Register>,
    /// Son değişiklik.
    last: Option<Change>,
    /// Süren yazma.
    typing: Option<Typing>,
    /// Son komut gidecek yer bulamadı; Vim'in uyarı sesi verdiği durum.
    failed: bool,
}

/// Satırın ilk karakterinin yeri.
fn line_start(b: &Buffer, line: usize) -> usize {
    b.pos_at(line, 0)
}

/// Satır sonu işaretinin yeri.
fn line_end(b: &Buffer, line: usize) -> usize {
    line_start(b, line) + words::line_len(b.rope(), line)
}

/// Satırdaki ilk boş olmayan karakter.
fn first_char(b: &Buffer, line: usize) -> usize {
    line_start(b, line) + indent::leading(&b.line(line)).chars().count()
}

/// Konumun satırı.
fn line_of(b: &Buffer, pos: usize) -> usize {
    b.line_col(pos).0
}

/// Normal kipte imlecin durabileceği en yakın yer: satır sonu işaretinin üstünde durulmaz.
fn clamp(b: &Buffer, pos: usize) -> usize {
    let pos = pos.min(b.rope().len_chars());
    let l = line_of(b, pos);
    let (a, z) = (line_start(b, l), line_end(b, l));
    if pos >= z && z > a { words::prev_grapheme(b.rope(), z) } else { pos }
}

/// Hareketlerin gördüğü sözcük türü; `big` boşluk dışındaki her şeyi tek tür sayar.
fn class(b: &Buffer, pos: usize, big: bool) -> Class {
    match b.rope().get_char(pos).map_or(Class::Space, words::class) {
        Class::Punct if big => Class::Word,
        c => c,
    }
}

/// Konum boş bir satırda; `w` ve `b` orada durur.
fn blank_line(b: &Buffer, pos: usize) -> bool {
    let l = line_of(b, pos);
    line_start(b, l) == line_end(b, l)
}

/// Bir açılış parantezinin eşi, kapanışsa açılışı.
fn matching(b: &Buffer, pos: usize) -> Option<usize> {
    /// Parantez türleri.
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    let c = b.rope().get_char(pos)?;
    let (open, close) = PAIRS.into_iter().find(|p| p.0 == c || p.1 == c)?;
    let mut depth = 0;
    let mut step = |x: char| {
        depth += i32::from(x == c) - i32::from(x == if c == open { close } else { open });
        depth == 0
    };
    if c == open {
        b.rope().chars_at(pos).position(&mut step).map(|i| pos + i)
    } else {
        let mut p = pos + 1;
        while p > 0 {
            p -= 1;
            if step(b.rope().char(p)) {
                return Some(p);
            }
        }
        None
    }
}

/// Konumu saran parantez çifti.
fn enclosing(b: &Buffer, pos: usize, open: char, close: char) -> Option<(usize, usize)> {
    let r = b.rope();
    let mut depth = 0;
    let mut p = pos.min(r.len_chars().checked_sub(1)?);
    loop {
        let c = r.char(p);
        if c == open {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else if c == close && p != pos {
            depth += 1;
        }
        p = p.checked_sub(1)?;
    }
    Some((p, matching_of(b, p, open, close)?))
}

/// `at` yerinde açılan parantezin kapandığı yer.
fn matching_of(b: &Buffer, at: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    let end = b.rope().chars_at(at).position(|c| {
        depth += i32::from(c == open) - i32::from(c == close);
        depth == 0
    })?;
    Some(at + end)
}

/// Metin nesnesinin aralığı ve satır satır olup olmadığı.
fn object(b: &Buffer, pos: usize, around: bool, kind: char) -> Option<(Range<usize>, bool)> {
    let r = b.rope();
    let line = line_of(b, pos);
    let (a, z) = (line_start(b, line), line_end(b, line));
    match kind {
        'w' | 'W' => {
            let big = kind == 'W';
            if a == z {
                return Some((a..a, false));
            }
            let run = |p: usize| {
                let k = class(b, p, big);
                let s = (a..p).rev().take_while(|i| class(b, *i, big) == k).last().unwrap_or(p);
                let e = (p..z).take_while(|i| class(b, *i, big) == k).last().unwrap_or(p) + 1;
                s..e
            };
            let mut w = run(pos.min(z - 1));
            if around {
                let space = |p: usize| class(b, p, big) == Class::Space;
                if space(w.start) {
                    // Boşluğun üstündeyken sonraki sözcük de alınır.
                    if w.end < z {
                        w.end = run(w.end).end;
                    }
                } else if w.end < z && space(w.end) {
                    w.end = run(w.end).end;
                } else if w.start > a && space(w.start - 1) {
                    // Satır başındaki girinti sözcüğe ait değildir.
                    let s = run(w.start - 1).start;
                    w.start = if s > a { s } else { w.start };
                }
            }
            Some((w, false))
        }
        '"' | '\'' | '`' => {
            let mut marks = Vec::new();
            let mut p = a;
            while p < z {
                match r.char(p) {
                    '\\' => p += 1,
                    c if c == kind => marks.push(p),
                    _ => {}
                }
                p += 1;
            }
            // İmleç içindeyse o çift, değilse satırdaki sonraki çift.
            let q = marks.as_chunks::<2>().0.iter().find(|q| q[1] >= pos)?;
            if !around {
                return Some((q[0] + 1..q[1], false));
            }
            let mut end = q[1] + 1;
            while end < z && r.char(end).is_whitespace() {
                end += 1;
            }
            let mut start = q[0];
            // Ardında boşluk yoksa öndeki alınır.
            while end == q[1] + 1 && start > a && r.char(start - 1).is_whitespace() {
                start -= 1;
            }
            Some((start..end, false))
        }
        '(' | ')' | 'b' | '{' | '}' | 'B' | '[' | ']' | '<' | '>' => {
            let (o, c) = match kind {
                '(' | ')' | 'b' => ('(', ')'),
                '{' | '}' | 'B' => ('{', '}'),
                '[' | ']' => ('[', ']'),
                _ => ('<', '>'),
            };
            let (s, e) = enclosing(b, pos, o, c).or_else(|| {
                // İçinde değilse sonraki parantez.
                let s = pos + r.chars_at(pos.min(r.len_chars())).position(|x| x == o)?;
                Some((s, matching_of(b, s, o, c)?))
            })?;
            if around {
                return Some((s..e + 1, false));
            }
            // Parantezler kendi satırlarındaysa içerideki satırların tamamı alınır.
            let (first, last) = (line_of(b, s) + 1, line_of(b, e));
            if last > first && line_end(b, first - 1) == s + 1 && first_char(b, last) == e {
                return Some((line_start(b, first)..line_end(b, last - 1), true));
            }
            Some((s + 1..e, false))
        }
        'p' => {
            let empty = |l: usize| b.line(l).trim().is_empty();
            let n = b.len_lines();
            let same = empty(line);
            let first = (0..line).rev().take_while(|l| empty(*l) == same).last().unwrap_or(line);
            let mut last = (line..n).take_while(|l| empty(*l) == same).last().unwrap_or(line);
            let mut first = first;
            if around {
                match (last + 1..n).take_while(|l| empty(*l) != same).last() {
                    Some(l) => last = l,
                    // Ardında boş satır yoksa öndekiler alınır.
                    None => {
                        let up = (0..first).rev().take_while(|l| empty(*l) != same).last();
                        first = up.unwrap_or(first);
                    }
                }
            }
            Some((line_start(b, first)..line_end(b, last), true))
        }
        _ => None,
    }
}

/// Tuş dizisini çözer. `visual` seçim varken geçerli komutları seçer.
fn parse(keys: &[char], visual: bool) -> Parse {
    let mut i = 0;
    let mut reg = None;
    let number = |i: &mut usize| -> Option<usize> {
        let from = *i;
        while keys.get(*i).is_some_and(|c| c.is_ascii_digit() && (*i > from || *c != '0')) {
            *i += 1;
        }
        // Çok büyük sayı bilgisayarı kilitlemesin.
        let s: String = keys[from..*i].iter().collect();
        (!s.is_empty()).then(|| s.parse().unwrap_or(usize::MAX).min(100_000))
    };
    if keys.first() == Some(&'"') {
        match keys.get(1) {
            None => return Parse::More,
            Some(c) if c.is_ascii_alphabetic() || "_+*\"".contains(*c) => reg = Some(*c),
            Some(_) => return Parse::Bad,
        }
        i = 2;
    }
    let count = number(&mut i);
    let Some(&c) = keys.get(i) else { return Parse::More };
    let next = keys.get(i + 1).copied();
    let ok = |c| Parse::Ok(reg, count, c);
    // Tek karakterle biten komutlar.
    if matches!(c, 'r' | 'z') {
        return match next {
            None => Parse::More,
            Some(n) if c == 'r' => ok(Cmd::Replace(n)),
            Some(n @ ('z' | 't' | 'b')) => ok(Cmd::Z(n)),
            Some(_) => Parse::Bad,
        };
    }
    let op = match (c, next) {
        ('d' | 'c' | 'y' | '>' | '<' | '=', _) => Some((c, 1)),
        ('g', Some('u')) => Some(('u', 2)),
        ('g', Some('U')) => Some(('U', 2)),
        ('g', Some('~')) => Some(('~', 2)),
        ('g', Some('c')) => Some(('/', 2)),
        _ => None,
    };
    if visual {
        if let Some((o, _)) = op {
            return ok(Cmd::Op(o, Target::Line));
        }
        if matches!(c, 'i' | 'a') {
            return match next {
                None => Parse::More,
                Some(k) => ok(Cmd::Op('v', Target::Object(c == 'a', k))),
            };
        }
        if matches!(c, 'x' | 'X' | 's' | 'S' | 'u' | 'U' | '~' | 'o' | 'D' | 'C' | 'Y' | 'R') {
            return ok(Cmd::Act(c));
        }
    }
    if let Some((o, n)) = op {
        i += n;
        // `2d3w` altı sözcük siler.
        let inner = number(&mut i);
        let count = match (count, inner) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(1).saturating_mul(b.unwrap_or(1)).min(100_000)),
        };
        let Some(&t) = keys.get(i) else { return Parse::More };
        let own = if n == 2 { keys[i - 1] } else { c };
        // `gUU` ve `gUgU` aynı işi yapar.
        let double = t == own || n == 2 && t == 'g' && keys.get(i + 1) == Some(&own);
        if double {
            return Parse::Ok(reg, count, Cmd::Op(o, Target::Line));
        }
        if matches!(t, 'i' | 'a') {
            return match keys.get(i + 1) {
                None => Parse::More,
                Some(k) => Parse::Ok(reg, count, Cmd::Op(o, Target::Object(t == 'a', *k))),
            };
        }
        return match motion(&keys[i..]) {
            Ok(Some(m)) => Parse::Ok(reg, count, Cmd::Op(o, Target::Motion(m))),
            Ok(None) => Parse::More,
            Err(()) => Parse::Bad,
        };
    }
    match motion(&keys[i..]) {
        Ok(Some(m)) => return ok(Cmd::Move(m)),
        Ok(None) => return Parse::More,
        Err(()) => {}
    }
    match (c, next) {
        ('g', Some(n @ ('v' | 'J'))) => ok(Cmd::G(n)),
        ('Z', None) => Parse::More,
        ('Z', Some(n @ ('Z' | 'Q'))) => ok(Cmd::Z(n)),
        ('g' | 'Z', _) => Parse::Bad,
        _ if "iaIAoOsSxXDCYJ~pPuvV.nN*#:/?".contains(c) || c == '\x12' => ok(Cmd::Act(c)),
        _ => Parse::Bad,
    }
}

/// Dizinin başındaki hareket. `Ok(None)` daha tuş bekler, `Err` hareket değildir.
fn motion(keys: &[char]) -> Result<Option<Motion>, ()> {
    use Motion::*;
    let next = keys.get(1).copied();
    Ok(Some(match keys[0] {
        'h' | '\x08' => Left,
        'l' | ' ' => Right,
        'j' => Down,
        'k' => Up,
        '\n' | '+' => NextLine,
        'w' => Word(false),
        'W' => Word(true),
        'b' => Back(false),
        'B' => Back(true),
        'e' => End(false),
        'E' => End(true),
        '0' => Zero,
        '^' | '_' => First,
        '$' => Last,
        'G' => Bottom,
        ';' => Again(false),
        ',' => Again(true),
        '{' => ParaUp,
        '}' => ParaDown,
        '%' => Match,
        '\x04' => Page(true, false),
        '\x15' => Page(false, false),
        '\x0e' => Page(true, true),
        '\x10' => Page(false, true),
        c @ ('f' | 'F' | 't' | 'T') => match next {
            None => return Ok(None),
            Some(x) => Find(x, c.eq_ignore_ascii_case(&'t'), c.is_uppercase()),
        },
        'g' => match next {
            None => return Ok(None),
            Some('g') => Top,
            Some('e') => BackEnd(false),
            Some('E') => BackEnd(true),
            Some(_) => return Err(()),
        },
        _ => return Err(()),
    }))
}

/// İşlemin uygulanacağı metin.
struct Area {
    /// Karakter aralığı; satır kipinde son satır sonu dahil değildir.
    range: Range<usize>,
    /// Satırların tamamı.
    lines: bool,
    /// Metin silinmiyorsa imlecin kalacağı yer.
    cursor: usize,
}

/// Hareketin vardığı yer ve işlemde nasıl sayılacağı.
struct Reach {
    /// Varılan konum.
    to: usize,
    /// Varılan karakter de alınır.
    inclusive: bool,
    /// Satırların tamamı alınır.
    lines: bool,
}

impl Vim {
    /// Tamamlanmamış komut; durum satırında görünür.
    pub fn pending(&self) -> String {
        self.keys.iter().filter(|c| !c.is_control()).collect()
    }

    /// İmlecin çizileceği yer; yazarken tamponun imlecidir.
    pub fn cursor(&self, b: &Buffer) -> usize {
        match self.mode {
            Mode::Insert => b.primary().head,
            Mode::Normal => clamp(b, b.primary().range().start),
            _ => self.head.min(b.rope().len_chars()),
        }
    }

    /// Başka belgeye geçince ya da belge dışarıdan değişince: yarım kalan her şey bırakılır.
    pub fn reset(&mut self) {
        self.keys.clear();
        (self.mode, self.typing, self.goal, self.shown) = (Mode::Normal, None, None, None);
    }

    /// Tuşu işler.
    pub fn key(&mut self, b: &mut Buffer, k: &KeyEvent) -> Out {
        self.sync(b);
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        // Windows'ta AltGr, Ctrl+Alt olarak gelir; `{ [ ~` böyle yazılır.
        let altgr = ctrl && k.modifiers.contains(KeyModifiers::ALT);
        if self.mode == Mode::Insert {
            if k.code == KeyCode::Esc && plain {
                self.leave_insert(b);
                return Out::Done;
            }
            return Out::Pass;
        }
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        let c = match k.code {
            KeyCode::Char(c) if plain || altgr => c,
            KeyCode::Char('d') if ctrl => '\x04',
            KeyCode::Char('u') if ctrl => '\x15',
            KeyCode::Char('r') if ctrl => '\x12',
            KeyCode::Esc if plain => {
                let busy = !self.keys.is_empty() || self.mode.visual();
                self.keys.clear();
                if self.mode.visual() {
                    self.enter_normal(b, self.head);
                }
                return if busy { Out::Done } else { Out::Pass };
            }
            // Normal kipte Tab metni değiştirmez.
            KeyCode::Tab | KeyCode::BackTab if plain => return Out::Done,
            _ if !plain || shift => return Out::Pass,
            KeyCode::Left => 'h',
            KeyCode::Right => 'l',
            KeyCode::Up => 'k',
            KeyCode::Down => 'j',
            KeyCode::Home => '0',
            KeyCode::End => '$',
            KeyCode::PageDown => '\x0e',
            KeyCode::PageUp => '\x10',
            KeyCode::Enter => '\n',
            KeyCode::Backspace => '\x08',
            KeyCode::Delete => 'x',
            _ => return Out::Pass,
        };
        self.keys.push(c);
        self.failed = false;
        match parse(&self.keys, self.mode.visual()) {
            Parse::More => Out::Done,
            Parse::Bad => {
                self.failed = true;
                self.keys.clear();
                Out::Done
            }
            Parse::Ok(reg, count, cmd) => {
                self.keys.clear();
                self.run(b, reg, count, cmd)
            }
        }
    }

    /// Fare ya da yont komutu imleci değiştirdiyse kipi ona uydurur.
    fn sync(&mut self, b: &mut Buffer) {
        if self.mode == Mode::Insert {
            return;
        }
        if b.carets().len() > 1 {
            let p = b.primary();
            b.set_carets(vec![p]);
        }
        let p = b.primary();
        if self.mode.visual()
            && self.shown.is_some_and(|s| (s.head, s.anchor) == (p.head, p.anchor))
        {
            return;
        }
        if p.has_selection() {
            let r = p.range();
            let last = words::prev_grapheme(b.rope(), r.end);
            (self.anchor, self.head) =
                if p.head >= p.anchor { (r.start, last) } else { (last, r.start) };
            self.mode = Mode::Visual;
        } else {
            self.mode = Mode::Normal;
            let at = clamp(b, p.head);
            if at != p.head {
                b.set_caret(at, false);
            }
        }
    }

    /// Seçimi tampona yazar.
    fn show(&mut self, b: &mut Buffer) {
        let len = b.rope().len_chars();
        (self.anchor, self.head) = (self.anchor.min(len), self.head.min(len));
        let (lo, hi) = (self.anchor.min(self.head), self.anchor.max(self.head));
        let r = if self.mode == Mode::VisualLine {
            line_start(b, line_of(b, lo))..(line_end(b, line_of(b, hi)) + 1).min(len)
        } else {
            lo..words::next_grapheme(b.rope(), hi)
        };
        let c = if self.head >= self.anchor {
            Caret { head: r.end, anchor: r.start, goal: None }
        } else {
            Caret { head: r.start, anchor: r.end, goal: None }
        };
        b.set_carets(vec![c]);
        self.shown = Some(b.primary());
    }

    /// Normal kipe geçer, imleci verilen yere koyar.
    fn enter_normal(&mut self, b: &mut Buffer, pos: usize) {
        self.mode = Mode::Normal;
        self.shown = None;
        b.set_caret(clamp(b, pos), false);
    }

    /// Seçimin ucunu arama sonucuna taşır.
    pub fn extend(&mut self, b: &mut Buffer, pos: usize) {
        self.head = pos;
        self.show(b);
    }

    /// Arama gibi bir iş metin seçtiyse imleci seçimin başına alır.
    pub fn collapse(&mut self, b: &mut Buffer) {
        let at = b.primary().range().start;
        if self.mode != Mode::Insert {
            self.enter_normal(b, at);
        }
    }

    /// Yazma kipine geçer; `mark` işin başındaki geri alma işaretidir.
    fn enter_insert(&mut self, b: &mut Buffer, mark: usize, count: usize) {
        self.mode = Mode::Insert;
        self.shown = None;
        let (start, len) = (b.primary().head, b.rope().len_chars());
        self.typing = Some(Typing { start, len, mark, count });
    }

    /// Esc: yazılanı `.` için saklar ve tek geri alma adımı yapar.
    fn leave_insert(&mut self, b: &mut Buffer) {
        let mut head = b.primary().head;
        if b.carets().len() > 1 {
            b.set_carets(vec![b.primary()]);
        }
        if let Some(t) = self.typing.take() {
            let grown = b.rope().len_chars().saturating_sub(t.len);
            let end = (t.start + grown).min(b.rope().len_chars());
            let text = b.rope().slice(t.start.min(end)..end).to_string();
            if grown > 0 {
                for _ in 1..t.count.min(1000) {
                    b.set_caret(head, false);
                    b.insert(&text);
                    head = b.primary().head;
                }
            }
            // Yalnızca kendiliğinden girintilenmiş boş satır temizlenir.
            let l = line_of(b, head);
            let r = line_start(b, l)..line_end(b, l);
            if grown == 0 && !r.is_empty() && b.line(l).trim().is_empty() && head == r.end {
                b.replace_range(r.clone(), "");
                head = r.start;
            }
            if let Some(c) = &mut self.last {
                c.text = text;
            }
            b.join_undo(t.mark);
        }
        self.mode = Mode::Normal;
        let l = line_of(b, head);
        let at = if head > line_start(b, l) { words::prev_grapheme(b.rope(), head) } else { head };
        b.set_caret(at, false);
        self.goal = None;
    }

    /// Hareketin vardığı yer; gidecek yer yoksa `None`.
    fn reach(
        &mut self,
        b: &Buffer,
        m: Motion,
        count: Option<usize>,
        pos: usize,
        op: bool,
    ) -> Option<Reach> {
        let r = self.find_reach(b, m, count, pos, op);
        self.failed = r.is_none();
        r
    }

    /// Hareketi hesaplar. `op` bir işlemle birlikte kullanıldığını söyler.
    fn find_reach(
        &mut self,
        b: &Buffer,
        m: Motion,
        count: Option<usize>,
        pos: usize,
        op: bool,
    ) -> Option<Reach> {
        let n = count.unwrap_or(1);
        let r = b.rope();
        let len = r.len_chars();
        let line = line_of(b, pos);
        let last = b.len_lines() - 1;
        let (a, z) = (line_start(b, line), line_end(b, line));
        let at = |to| Some(Reach { to, inclusive: false, lines: false });
        let on = |to| Some(Reach { to, inclusive: true, lines: false });
        let mut keep = None;
        let out = match m {
            Motion::Left => {
                let mut p = pos;
                for _ in 0..n {
                    p = if p > a { words::prev_grapheme(r, p) } else { break };
                }
                at(p)
            }
            Motion::Right => {
                let mut p = pos;
                for _ in 0..n {
                    p = if p < z { words::next_grapheme(r, p) } else { break };
                }
                at(p)
            }
            Motion::Down | Motion::Up | Motion::Page(..) => {
                let step = match m {
                    Motion::Page(_, full) => {
                        let h = self.page.max(2);
                        if full { h * n } else { count.unwrap_or(h / 2) }
                    }
                    _ => n,
                };
                let down = matches!(m, Motion::Down | Motion::Page(true, _));
                let to = if down { (line + step).min(last) } else { line.saturating_sub(step) };
                // Son satırda `j` ve `dj` hiçbir şey yapmaz.
                if to == line {
                    return None;
                }
                let tab = b.indent.width;
                let col =
                    self.goal.unwrap_or_else(|| words::visual_col(&b.line(line), pos - a, tab));
                keep = Some(col);
                let c = if col == usize::MAX {
                    words::line_len(r, to)
                } else {
                    words::char_at_col(&b.line(to), col, tab)
                };
                let page = matches!(m, Motion::Page(..));
                let to = if page { first_char(b, to) } else { line_start(b, to) + c };
                Some(Reach { to, inclusive: false, lines: true })
            }
            Motion::NextLine => {
                let to = first_char(b, (line + n).min(last));
                Some(Reach { to, inclusive: false, lines: true })
            }
            Motion::Top | Motion::Bottom => {
                let to = match (m, count) {
                    (_, Some(n)) => (n.max(1) - 1).min(last),
                    (Motion::Top, _) => 0,
                    // Sondaki satır sonu, ayrı bir satır sayılmaz.
                    _ if last > 0 && line_start(b, last) == len => last - 1,
                    _ => last,
                };
                Some(Reach { to: first_char(b, to), inclusive: false, lines: true })
            }
            Motion::Zero => at(a),
            Motion::First => at(first_char(b, line)),
            Motion::Last => {
                keep = Some(usize::MAX);
                at(line_end(b, (line + n - 1).min(last)))
            }
            Motion::Word(big) => {
                let mut p = pos;
                for i in 0..n {
                    let from = p;
                    let k = class(b, p, big);
                    while p < len && k != Class::Space && class(b, p, big) == k {
                        p += 1;
                    }
                    while p < len && class(b, p, big) == Class::Space {
                        p += 1;
                        if p < len && blank_line(b, p) {
                            break;
                        }
                    }
                    // `dw` satırın son sözcüğünde alt satıra taşmaz.
                    if op && i + 1 == n && line_of(b, p) > line_of(b, from) {
                        p = line_end(b, line_of(b, from));
                    }
                }
                at(p)
            }
            Motion::Back(big) => {
                if pos == 0 {
                    return None;
                }
                let mut p = pos;
                for _ in 0..n {
                    while p > 0 && class(b, p - 1, big) == Class::Space {
                        p -= 1;
                        if blank_line(b, p) {
                            break;
                        }
                    }
                    if p == 0 || blank_line(b, p) && p != pos {
                        continue;
                    }
                    let k = class(b, p - 1, big);
                    while p > 0 && k != Class::Space && class(b, p - 1, big) == k {
                        p -= 1;
                    }
                }
                at(p)
            }
            Motion::End(big) => {
                let mut p = pos;
                for _ in 0..n {
                    let mut q = p + 1;
                    while q < len && class(b, q, big) == Class::Space {
                        q += 1;
                    }
                    if q >= len {
                        break;
                    }
                    let k = class(b, q, big);
                    while q + 1 < len && class(b, q + 1, big) == k {
                        q += 1;
                    }
                    p = q;
                }
                on(p)
            }
            Motion::BackEnd(big) => {
                if pos == 0 {
                    return None;
                }
                let mut p = pos;
                for _ in 0..n {
                    let k = class(b, p, big);
                    while p > 0 && k != Class::Space && class(b, p, big) == k {
                        p -= 1;
                    }
                    // Boş satır da bir sözcüktür.
                    if p == pos && p > 0 && blank_line(b, p) {
                        p -= 1;
                    }
                    while p > 0 && class(b, p, big) == Class::Space && !blank_line(b, p) {
                        p -= 1;
                    }
                }
                on(p)
            }
            Motion::Find(c, till, back) => {
                self.found = Some(m);
                let to = find_char(b, pos, (a, z), c, till, back, n, false)?;
                if back { at(to) } else { on(to) }
            }
            Motion::Again(rev) => {
                let Some(Motion::Find(c, till, back)) = self.found else { return None };
                let back = back != rev;
                let to = find_char(b, pos, (a, z), c, till, back, n, true)?;
                if back { at(to) } else { on(to) }
            }
            Motion::ParaUp | Motion::ParaDown => {
                let empty = |l: usize| line_start(b, l) == line_end(b, l);
                let mut l = line;
                for _ in 0..n {
                    if m == Motion::ParaDown {
                        while l < last && empty(l) {
                            l += 1;
                        }
                        while l < last && !empty(l) {
                            l += 1;
                        }
                    } else {
                        while l > 0 && empty(l) {
                            l -= 1;
                        }
                        while l > 0 && !empty(l) {
                            l -= 1;
                        }
                    }
                }
                let end = m == Motion::ParaDown && !empty(l);
                let to = if end { line_end(b, l) } else { line_start(b, l) };
                at(to)
            }
            Motion::Match => {
                let from = (pos..z).find(|p| "()[]{}".contains(r.char(*p)))?;
                on(matching(b, from)?)
            }
        };
        self.goal = keep;
        out
    }

    /// Komutu çalıştırır.
    fn run(&mut self, b: &mut Buffer, reg: Option<char>, count: Option<usize>, cmd: Cmd) -> Out {
        let visual = self.mode.visual();
        let edits = match cmd {
            Cmd::Op(o, _) => !matches!(o, 'y' | 'v'),
            Cmd::Act(c) => !"yYvVonN*#:/?".contains(c) || c == 'o' && !visual,
            Cmd::Replace(_) => true,
            Cmd::G(c) => c == 'J',
            Cmd::Move(_) | Cmd::Z(_) => false,
        };
        if edits && self.read_only {
            if visual {
                self.enter_normal(b, self.head);
            }
            return Out::ReadOnly;
        }
        // Geri alma, yineleme ve `.` kendileri yinelenmez.
        let repeats = edits && !matches!(cmd, Cmd::Act('u' | '.' | '\x12'));
        if repeats {
            let area = visual.then(|| {
                let r = b.primary().range();
                let end = words::prev_grapheme(b.rope(), r.end).max(r.start);
                let ((l1, c1), (l2, c2)) = (b.line_col(r.start), b.line_col(end));
                (l2 - l1, if l1 == l2 { c2 - c1 } else { c2 }, self.mode == Mode::VisualLine)
            });
            self.last = Some(Change { reg, count, cmd, area, text: String::new() });
        }
        match cmd {
            Cmd::Move(m) => {
                let from = if visual { self.head } else { b.primary().head };
                let Some(r) = self.reach(b, m, count, from, false) else { return Out::Done };
                // Seçerken satır sonu işaretinin üstüne de gidilir.
                let to = if visual { r.to } else { clamp(b, r.to) };
                let short =
                    matches!(m, Motion::Left | Motion::Right | Motion::End(_) | Motion::Word(_));
                self.failed = short && to == from;
                if visual {
                    self.head = to;
                    self.show(b);
                } else {
                    b.set_caret(to, false);
                }
                Out::Done
            }
            Cmd::Z(c @ ('Z' | 'Q')) => Out::Ex(if c == 'Z' { "\nwq" } else { "\nq!" }.into()),
            Cmd::Z(c) => Out::Scroll(c),
            Cmd::Op('v', Target::Object(around, k)) => {
                let found = object(b, self.head, around, k).filter(|o| !o.0.is_empty());
                self.failed = found.is_none();
                if let Some((r, lines)) = found {
                    // Büyüyen seçim: seçili alan zaten varsa ona eklenir.
                    let single = self.anchor == self.head;
                    self.anchor = if single { r.start } else { self.anchor.min(r.start) };
                    self.head = words::prev_grapheme(b.rope(), r.end);
                    if lines {
                        self.mode = Mode::VisualLine;
                    }
                    self.show(b);
                }
                Out::Done
            }
            Cmd::Op(o, t) => {
                let pos = if visual { self.head } else { b.primary().head };
                let a = if visual {
                    let lines = self.mode == Mode::VisualLine;
                    let cursor = self.anchor.min(self.head);
                    Area { range: b.primary().range(), lines, cursor }
                } else {
                    match self.range(b, o, t, count, pos) {
                        Some(a) => a,
                        None => return Out::Done,
                    }
                };
                self.operate(b, reg, o, a, count.filter(|_| visual))
            }
            Cmd::Replace(c) => {
                let c = if c == '\n' { "\n".to_string() } else { c.to_string() };
                let r = if visual {
                    b.primary().range()
                } else {
                    let p = b.primary().head;
                    let mut e = p;
                    let z = line_end(b, line_of(b, p));
                    for _ in 0..count.unwrap_or(1) {
                        if e >= z {
                            return Out::Done;
                        }
                        e = words::next_grapheme(b.rope(), e);
                    }
                    p..e
                };
                let old = b.rope().slice(r.clone()).to_string();
                use unicode_segmentation::UnicodeSegmentation;
                let new: String = if c == "\n" {
                    c
                } else {
                    old.graphemes(true).map(|g| if g == "\n" { g } else { c.as_str() }).collect()
                };
                let n = new.chars().count();
                b.replace_range(r.clone(), &new);
                self.enter_normal(b, if visual { r.start } else { r.start + n - 1 });
                Out::Done
            }
            Cmd::G('J') => self.join(b, count, false),
            Cmd::G(_) => {
                // `gv` son seçimi geri getirir.
                self.mode = Mode::Visual;
                self.show(b);
                Out::Done
            }
            Cmd::Act(c) => self.act(b, reg, count, c),
        }
    }

    /// Normal kipte işlemin aralığı.
    fn range(
        &mut self,
        b: &Buffer,
        o: char,
        t: Target,
        count: Option<usize>,
        pos: usize,
    ) -> Option<Area> {
        let line = line_of(b, pos);
        let area = |range, lines, cursor| Some(Area { range, lines, cursor });
        match t {
            Target::Line => {
                let n = count.unwrap_or(1);
                // Vim gibi: son satırda `2dd` hiçbir şey yapmaz.
                if n > 1 && line + 1 == b.len_lines() {
                    self.failed = true;
                    return None;
                }
                let last = (line + n - 1).min(b.len_lines() - 1);
                // Harf büyüklüğü değişince imleç, girintinin sağındaysa yazının başına gelir.
                let case = matches!(o, 'u' | 'U' | '~');
                let cursor = if case { pos.min(first_char(b, line)) } else { pos };
                area(line_start(b, line)..line_end(b, last), true, cursor)
            }
            Target::Object(around, k) => {
                let o = object(b, pos, around, k);
                self.failed = o.is_none();
                let (r, lines) = o?;
                area(r.clone(), lines, r.start)
            }
            Target::Motion(m) => {
                // `cw` sözcüğün ardındaki boşluğu silmez.
                let m = match m {
                    Motion::Word(big) if o == 'c' && class(b, pos, big) != Class::Space => {
                        let k = class(b, pos, big);
                        let end = class(b, pos + 1, big) != k;
                        if end && count.is_none() {
                            return area(pos..words::next_grapheme(b.rope(), pos), false, pos);
                        }
                        // Sözcüğün son harfindeyken `e` sonrakine atlar; bir eksik gidilir.
                        if end {
                            let n = count.unwrap_or(1).saturating_sub(1).max(1);
                            let r = self.reach(b, Motion::End(big), Some(n), pos, true)?;
                            return area(pos..words::next_grapheme(b.rope(), r.to), false, pos);
                        }
                        Motion::End(big)
                    }
                    m => m,
                };
                let word = matches!(m, Motion::Word(_));
                // Boş satırda `dw` ve `yw` satırın kendisini alır.
                if word && matches!(o, 'd' | 'y') && count.is_none() && blank_line(b, pos) {
                    return area(pos..pos, true, pos);
                }
                let r = self.reach(b, m, count, pos, true)?;
                let (lo, hi) = (pos.min(r.to), pos.max(r.to));
                let whole = |a: usize, z: usize| line_start(b, a)..line_end(b, z);
                let (l1, l2) = (line_of(b, lo), line_of(b, hi));
                if r.lines {
                    return area(whole(l1, l2), true, lo);
                }
                let mut hi = if r.inclusive && hi < line_end(b, l2) {
                    words::next_grapheme(b.rope(), hi)
                } else {
                    hi
                };
                // Satır başında biten hareket önceki satırın sonunda bitmiş sayılır.
                if !r.inclusive && !word && l2 > l1 && hi == line_start(b, l2) {
                    hi = line_end(b, l2 - 1);
                    if lo <= first_char(b, l1) {
                        return area(whole(l1, l2 - 1), true, lo);
                    }
                }
                // Girinti ve yorum her zaman satırların tamamına uygulanır.
                if matches!(o, '>' | '<' | '=' | '/') {
                    return area(whole(l1, line_of(b, hi)), true, lo);
                }
                // Birkaç satırı baştan sona kapsayan silme, satırların kendisini de siler.
                let rest = b.rope().slice(hi..line_end(b, l2)).chars().all(char::is_whitespace);
                if o == 'd' && l2 > l1 && lo <= first_char(b, l1) && rest {
                    return area(whole(l1, l2), true, lo);
                }
                if hi == lo && o != 'c' {
                    return None;
                }
                area(lo..hi, false, lo)
            }
        }
    }

    /// Metni yazmaca koyar; adsız yazmaç panoya da gider.
    fn yank(&mut self, reg: Option<char>, text: String, lines: bool) {
        match reg {
            Some('_') => return,
            // Büyük harf yazmaca ekler.
            Some(c) if c.is_ascii_uppercase() => {
                let r = self.registers.entry(c.to_ascii_lowercase()).or_default();
                r.0 += &text;
                r.1 |= lines;
                return;
            }
            Some(c) if c.is_ascii_lowercase() => {
                self.registers.insert(c, (text, lines));
                return;
            }
            _ => {}
        }
        self.yanked = Some(text.clone());
        self.registers.insert('"', (text, lines));
    }

    /// İşlemi alana uygular. `times` seçim varken girinti adımı sayısıdır.
    fn operate(
        &mut self,
        b: &mut Buffer,
        reg: Option<char>,
        o: char,
        a: Area,
        times: Option<usize>,
    ) -> Out {
        let Area { range: r, lines, cursor } = a;
        let len = b.rope().len_chars();
        let first = line_of(b, r.start);
        // Satır kipinde seçim sonraki satırın başında biter.
        let was = std::mem::replace(&mut self.mode, Mode::Normal);
        let over = was == Mode::VisualLine && r.end > r.start && b.rope().char(r.end - 1) == '\n';
        let end = if over { r.end - 1 } else { r.end };
        let last = line_of(b, end);
        self.shown = None;
        if matches!(o, 'd' | 'c' | 'y') {
            let mut t = b.rope().slice(r.start..end).to_string();
            if lines {
                t.push('\n');
            }
            self.yank(reg, t, lines);
        }
        match o {
            'y' => self.enter_normal(b, cursor),
            'd' if lines => {
                // Son satır silinirken önündeki satır sonu da gider.
                let cut = if end < len { r.start..end + 1 } else { r.start.saturating_sub(1)..end };
                b.replace_range(cut, "");
                let l = first.min(b.len_lines() - 1);
                // Dosya sonundaki boş satırda kalınmaz.
                let l = if l > 0 && line_start(b, l) == b.rope().len_chars() && end < len {
                    l - 1
                } else {
                    l
                };
                self.enter_normal(b, first_char(b, l));
            }
            'd' => {
                b.replace_range(r.clone(), "");
                self.enter_normal(b, r.start);
            }
            'c' => {
                let mark = b.undo_mark();
                let from = if lines { first_char(b, first).min(end) } else { r.start };
                if end > from {
                    b.replace_range(from..end, "");
                }
                b.set_caret(from, false);
                self.enter_insert(b, mark, 1);
            }
            '>' | '<' => {
                let n = times.unwrap_or(1);
                let edits = (first..=last)
                    .filter(|l| line_start(b, *l) < line_end(b, *l))
                    .map(|l| {
                        let text = b.line(l);
                        let ws = indent::leading(&text);
                        let w = b.indent.width * n;
                        let cols = indent::columns(ws, b.indent.width);
                        let cols = if o == '>' { cols + w } else { cols.saturating_sub(w) };
                        let s = line_start(b, l);
                        (s..s + ws.chars().count(), b.indent.make(cols))
                    })
                    .collect();
                b.replace_many(edits);
                self.enter_normal(b, first_char(b, first));
            }
            '=' | '/' => {
                b.select(line_start(b, first)..line_end(b, last));
                return if o == '=' { Out::Reindent } else { Out::Comment };
            }
            _ => {
                let old = b.rope().slice(r.start..end).to_string();
                let new: String = match o {
                    'u' => old.to_lowercase(),
                    'U' => old.to_uppercase(),
                    _ => old.chars().flat_map(swap_case).collect(),
                };
                if new != old {
                    b.replace_range(r.start..end, &new);
                }
                self.enter_normal(b, cursor);
            }
        }
        Out::Done
    }

    /// Satırları birleştirir; `space` araya boşluk koyar.
    fn join(&mut self, b: &mut Buffer, count: Option<usize>, space: bool) -> Out {
        let (first, n) = if self.mode.visual() {
            let r = b.primary().range();
            let l = line_of(b, r.start);
            (l, (line_of(b, words::prev_grapheme(b.rope(), r.end)) - l).max(1))
        } else {
            (line_of(b, b.primary().head), count.unwrap_or(2).max(2) - 1)
        };
        let mut edits = Vec::new();
        let mut at = b.primary().range().start;
        // Birleşen satırın şimdiye kadarki son karakteri.
        let mut end = b.line(first).chars().last();
        for l in first..(first + n).min(b.len_lines() - 1) {
            let (e, s) = (line_end(b, l), first_char(b, l + 1));
            let next = b.rope().get_char(s);
            let ends = matches!(end, None | Some(' ' | '\t'));
            let gap = space && !ends && !matches!(next, None | Some('\n' | ')'));
            end = b.line(l + 1).trim_start().chars().last().or(end);
            let removed: usize =
                edits.iter().map(|(r, t): &(Range<usize>, String)| r.len() - t.len()).sum();
            at = e - removed;
            let s = if space { s } else { e + 1 };
            edits.push((e..s, if gap { " ".into() } else { String::new() }));
        }
        if !edits.is_empty() {
            b.replace_many(edits);
        }
        self.enter_normal(b, at);
        Out::Done
    }

    /// Yazmacı imlecin yanına ya da seçimin yerine koyar.
    fn put(&mut self, b: &mut Buffer, reg: Option<char>, count: Option<usize>, before: bool) {
        let own = self.registers.get(&reg.unwrap_or('"').to_ascii_lowercase()).cloned();
        let clip = self.clip.take().map(|c| c.replace("\r\n", "\n")).filter(|c| !c.is_empty());
        let named = reg.is_some_and(|c| c.is_ascii_alphabetic());
        let (text, lines) = match (own, clip) {
            (Some(r), _) if named => r,
            // Başka bir programda kopyalanan metin yazmaçtan yenidir.
            (Some(r), Some(c)) if r.0 != c => (c.clone(), c.ends_with('\n')),
            (None, Some(c)) if !named => (c.clone(), c.ends_with('\n')),
            (Some(r), _) => r,
            _ => return,
        };
        let n = count.unwrap_or(1).min(10_000);
        if self.mode.visual() {
            let whole = self.mode == Mode::VisualLine;
            let r = b.primary().range();
            let nl = r.end > r.start && b.rope().char(r.end - 1) == '\n';
            let end = if whole && nl { r.end - 1 } else { r.end };
            let mut old = b.rope().slice(r.start..end).to_string();
            if whole {
                old.push('\n');
            }
            let body = text.strip_suffix('\n').filter(|_| lines).unwrap_or(&text);
            let new = match (lines, whole) {
                (true, false) => format!("\n{}\n", vec![body; n].join("\n")),
                (true, true) => vec![body; n].join("\n"),
                _ => text.repeat(n),
            };
            b.replace_range(r.start..end, &new);
            // Seçimin yerine konunca eski metin yazmaca geçer.
            self.yank(None, old, whole);
            let at = r.start + usize::from(lines && !whole);
            let to = match text.contains('\n') {
                _ if lines || whole => first_char(b, line_of(b, at)),
                true => at,
                false => words::prev_grapheme(b.rope(), b.primary().head),
            };
            return self.enter_normal(b, to);
        }
        let pos = b.primary().head;
        let l = line_of(b, pos);
        if lines {
            let body = text.strip_suffix('\n').unwrap_or(&text);
            let all = vec![body; n].join("\n");
            if before {
                let s = line_start(b, l);
                b.replace_range(s..s, &(all + "\n"));
                self.enter_normal(b, first_char(b, l));
            } else {
                let e = line_end(b, l);
                b.replace_range(e..e, &format!("\n{all}"));
                self.enter_normal(b, first_char(b, l + 1));
            }
        } else {
            let at = if before || pos == line_end(b, l) {
                pos
            } else {
                words::next_grapheme(b.rope(), pos)
            };
            b.replace_range(at..at, &text.repeat(n));
            let end = b.primary().head;
            // Çok satırlı metinde imleç başta, tek satırda sonda kalır.
            let to = if text.contains('\n') { at } else { words::prev_grapheme(b.rope(), end) };
            self.enter_normal(b, to);
        }
    }

    /// Tek tuşluk işler.
    fn act(&mut self, b: &mut Buffer, reg: Option<char>, count: Option<usize>, c: char) -> Out {
        let visual = self.mode.visual();
        let n = count.unwrap_or(1);
        let pos = if visual { self.head } else { b.primary().head };
        let line = line_of(b, pos);
        let op = |v: &mut Self, b: &mut Buffer, o: char, t: Motion| match v.range(
            b,
            o,
            Target::Motion(t),
            count,
            pos,
        ) {
            Some(a) => v.operate(b, reg, o, a, None),
            None => Out::Done,
        };
        if visual {
            let r = b.primary().range();
            let whole = self.mode == Mode::VisualLine;
            // Büyük harfler seçimi satırlara tamamlar.
            let all = line_start(b, line_of(b, r.start))
                ..line_end(b, line_of(b, words::prev_grapheme(b.rope(), r.end).max(r.start)));
            let cursor = self.anchor.min(self.head);
            let own = Area { range: r.clone(), lines: whole, cursor };
            let all = Area { range: all, lines: true, cursor };
            return match c {
                'x' => self.operate(b, reg, 'd', own, None),
                's' => self.operate(b, reg, 'c', own, None),
                'X' | 'D' => self.operate(b, reg, 'd', all, None),
                'S' | 'C' | 'R' => self.operate(b, reg, 'c', all, None),
                'Y' => self.operate(b, reg, 'y', all, None),
                'u' | 'U' | '~' => self.operate(b, reg, c, own, None),
                'o' => {
                    std::mem::swap(&mut self.anchor, &mut self.head);
                    self.show(b);
                    Out::Done
                }
                'J' => self.join(b, count, true),
                'p' | 'P' => {
                    self.put(b, reg, count, false);
                    Out::Done
                }
                'v' | 'V' => {
                    let m = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                    if self.mode == m {
                        self.enter_normal(b, self.head);
                    } else {
                        self.mode = m;
                        self.show(b);
                    }
                    Out::Done
                }
                ':' => Out::Ex("'<,'>".into()),
                'n' | 'N' => Out::Next(c == 'n'),
                '/' | '?' => Out::Find(c == '?'),
                'I' | 'A' => {
                    let at = if c == 'I' { r.start } else { r.end };
                    self.enter_normal(b, at);
                    b.set_caret(at, false);
                    let mark = b.undo_mark();
                    self.enter_insert(b, mark, 1);
                    Out::Done
                }
                _ => Out::Done,
            };
        }
        let mark = b.undo_mark();
        match c {
            'i' | 'a' | 'I' | 'A' => {
                let z = line_end(b, line);
                let at = match c {
                    'i' => pos,
                    'a' if pos < z => words::next_grapheme(b.rope(), pos),
                    'I' => first_char(b, line),
                    _ => z,
                };
                b.set_caret(at, false);
                self.enter_insert(b, mark, n);
            }
            'o' => {
                b.set_caret(line_end(b, line), false);
                b.newline();
                self.enter_insert(b, mark, 1);
            }
            'O' => {
                let text = b.line(line);
                let ws = indent::leading(&text);
                let s = line_start(b, line);
                b.replace_range(s..s, &format!("{ws}\n"));
                b.set_caret(s + ws.chars().count(), false);
                self.enter_insert(b, mark, 1);
            }
            's' => return op(self, b, 'c', Motion::Right),
            'S' => {
                let last = (line + n - 1).min(b.len_lines() - 1);
                let range = line_start(b, line)..line_end(b, last);
                return self.operate(b, reg, 'c', Area { range, lines: true, cursor: pos }, None);
            }
            'x' => return op(self, b, 'd', Motion::Right),
            'X' => return op(self, b, 'd', Motion::Left),
            'D' => return op(self, b, 'd', Motion::Last),
            'C' => return op(self, b, 'c', Motion::Last),
            'Y' => {
                let last = (line + n - 1).min(b.len_lines() - 1);
                let range = line_start(b, line)..line_end(b, last);
                return self.operate(b, reg, 'y', Area { range, lines: true, cursor: pos }, None);
            }
            '~' => {
                let mut e = pos;
                for _ in 0..n {
                    e = if e < line_end(b, line) { words::next_grapheme(b.rope(), e) } else { e };
                }
                let new: String = b.rope().slice(pos..e).chars().flat_map(swap_case).collect();
                b.replace_range(pos..e, &new);
                let to = b.primary().head;
                self.enter_normal(b, to);
            }
            'J' => return self.join(b, count, true),
            'p' | 'P' => self.put(b, reg, count, c == 'P'),
            'u' | '\x12' => {
                for _ in 0..n {
                    if !(if c == 'u' { b.undo() } else { b.redo() }) {
                        break;
                    }
                }
                let redone = b.last_edit().filter(|_| c != 'u');
                let at = redone.unwrap_or(b.primary().range().start);
                self.enter_normal(b, at);
            }
            'v' | 'V' => {
                self.mode = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                (self.anchor, self.head) = (pos, pos);
                self.show(b);
            }
            '.' => return self.again(b, count),
            'n' | 'N' => return Out::Next(c == 'n'),
            '*' | '#' => {
                let z = line_end(b, line);
                let Some(p) = (pos..z).find(|p| class(b, *p, false) == Class::Word) else {
                    return Out::Done;
                };
                let (s, e) = words::word_at(b.rope(), p);
                return Out::Star(b.rope().slice(s..e).to_string(), c == '*');
            }
            ':' => return Out::Ex(count.map_or(String::new(), |n| format!(".,.+{}", n - 1))),
            '/' | '?' => return Out::Find(c == '?'),
            _ => {}
        }
        Out::Done
    }

    /// `.`: son değişikliği imlecin yerinde yineler.
    fn again(&mut self, b: &mut Buffer, count: Option<usize>) -> Out {
        let Some(mut c) = self.last.clone() else { return Out::Done };
        c.count = count.or(c.count);
        if let Some((lines, chars, whole)) = c.area {
            let pos = b.primary().head;
            let (l, col) = b.line_col(pos);
            let last = (l + lines).min(b.len_lines() - 1);
            let end = if lines == 0 { col + chars } else { chars };
            self.mode = if whole { Mode::VisualLine } else { Mode::Visual };
            (self.anchor, self.head) = (pos, clamp(b, b.pos_at(last, end)));
            self.show(b);
        }
        let out = self.run(b, c.reg, c.count, c.cmd);
        if self.mode == Mode::Insert {
            // `3ix` sayısı komutta durur; metin burada bir kez yazılır, Esc çoğaltır.
            if !c.text.is_empty() {
                b.insert(&c.text);
            }
            self.leave_insert(b);
        }
        self.last = Some(c);
        out
    }
}

/// Harfin büyüğünü küçüğe, küçüğünü büyüğe çevirir.
fn swap_case(c: char) -> Vec<char> {
    if c.is_uppercase() { c.to_lowercase().collect() } else { c.to_uppercase().collect() }
}

/// Satırda `n`. eşleşen harfin yeri; `again` ise `t` bitişik eşi atlar.
#[allow(clippy::too_many_arguments)]
fn find_char(
    b: &Buffer,
    pos: usize,
    (a, z): (usize, usize),
    c: char,
    till: bool,
    back: bool,
    n: usize,
    again: bool,
) -> Option<usize> {
    let r = b.rope();
    let skip = usize::from(till && again);
    if back {
        let hit = (a..pos.saturating_sub(skip)).rev().filter(|p| r.char(*p) == c).nth(n - 1)?;
        Some(if till { hit + 1 } else { hit })
    } else {
        let hit = (pos + 1 + skip..z).filter(|p| r.char(*p) == c).nth(n - 1)?;
        Some(if till { hit - 1 } else { hit })
    }
}

/// `:` komutu.
#[derive(Debug, Clone, PartialEq)]
pub enum Ex {
    /// Satıra gider; sıfırdan başlar.
    Line(usize),
    /// Kaydeder: (hepsini, zorla, yeni yol).
    Write(bool, bool, Option<String>),
    /// Kapatır: (hepsini, zorla, önce kaydet).
    Quit(bool, bool, bool),
    /// Dosya açar.
    Edit(String),
    /// Editörü böler.
    Split,
    /// Sonraki ya da önceki sekme.
    Tab(bool),
    /// Arama vurgusunu kaldırır.
    NoHighlight,
    /// Satır aralığında değiştirir.
    Substitute {
        /// İlk ve son satır.
        lines: (usize, usize),
        /// Rust düzenli ifadesi.
        pattern: String,
        /// Yerine konacak metin; gruplar `${1}` biçimindedir.
        with: String,
        /// Satırdaki bütün eşleşmeler.
        all: bool,
    },
}

/// Satır aralığının bir ucunu okur; kalan metni döndürür.
fn address(s: &str, at: (usize, usize, (usize, usize))) -> Option<(usize, &str)> {
    let (line, last, seen) = at;
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (mut n, mut r) = if let Some(r) = s.strip_prefix("'<") {
        (seen.0, r)
    } else if let Some(r) = s.strip_prefix("'>") {
        (seen.1, r)
    } else if let Some(r) = s.strip_prefix('.') {
        (line, r)
    } else if let Some(r) = s.strip_prefix('$') {
        (last, r)
    } else if s.starts_with(['+', '-']) {
        (line, s)
    } else {
        let d = digits(s);
        (s[..d].parse::<usize>().ok()?.max(1) - 1, &s[d..])
    };
    while let Some(c) = r.chars().next().filter(|c| matches!(c, '+' | '-')) {
        let d = digits(&r[1..]);
        let k = r[1..1 + d].parse().unwrap_or(1);
        n = if c == '+' { n + k } else { n.saturating_sub(k) };
        r = &r[1 + d..];
    }
    Some((n.min(last), r))
}

/// Komut satırını çözer. `at`: imlecin satırı, son satır ve son seçimin satırları.
pub fn ex(text: &str, at: (usize, usize, (usize, usize))) -> Result<Ex, String> {
    let bad = || crate::f!("Bilinmeyen komut: {}", "Unknown command: {}", text.trim());
    let mut s = text.trim().trim_start_matches(':').trim_start();
    let mut range = None;
    if let Some(r) = s.strip_prefix('%') {
        (range, s) = (Some((0, at.1)), r);
    } else if let Some((a, r)) = address(s, at) {
        (range, s) = (Some((a, a)), r);
        if let Some((b, r)) = r.strip_prefix(',').and_then(|r| address(r, at)) {
            (range, s) = (Some((a.min(b), a.max(b))), r);
        }
    }
    let s = s.trim_start();
    if s.is_empty() {
        return range.map(|r| Ex::Line(r.1)).ok_or_else(bad);
    }
    let n = s.len() - s.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
    let (name, rest) = s.split_at(n);
    if matches!(name, "s" | "substitute") {
        return substitute(rest, range.unwrap_or((at.0, at.0))).ok_or_else(bad);
    }
    let (force, rest) = rest.strip_prefix('!').map_or((false, rest), |r| (true, r));
    let arg = Some(rest.trim().to_string()).filter(|a| !a.is_empty());
    Ok(match name {
        "w" | "write" => Ex::Write(false, force, arg),
        "wa" | "wall" => Ex::Write(true, force, None),
        "q" | "quit" | "bd" | "bdelete" | "close" => Ex::Quit(false, force, false),
        "wq" | "x" | "xit" => Ex::Quit(false, force, true),
        "qa" | "qall" | "quitall" => Ex::Quit(true, force, false),
        "wqa" | "wqall" | "xa" | "xall" => Ex::Quit(true, force, true),
        "e" | "edit" | "tabe" | "tabedit" | "tabnew" => Ex::Edit(arg.ok_or_else(bad)?),
        "sp" | "split" | "vs" | "vsp" | "vsplit" => Ex::Split,
        "bn" | "bnext" | "tabn" | "tabnext" => Ex::Tab(true),
        "bp" | "bprevious" | "bN" | "tabp" | "tabprevious" => Ex::Tab(false),
        "noh" | "nohlsearch" => Ex::NoHighlight,
        _ => return Err(bad()),
    })
}

/// `s/aranan/yeni/seçenek` kısmını çözer.
fn substitute(s: &str, lines: (usize, usize)) -> Option<Ex> {
    let sep =
        s.chars().next().filter(|c| !c.is_alphanumeric() && !c.is_whitespace() && *c != '\\')?;
    let mut parts = vec![String::new()];
    let mut it = s[sep.len_utf8()..].chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            let n = it.next()?;
            if n != sep {
                parts.last_mut()?.push('\\');
            }
            parts.last_mut()?.push(n);
        } else if c == sep && parts.len() < 3 {
            parts.push(String::new());
        } else {
            parts.last_mut()?.push(c);
        }
    }
    parts.resize(3, String::new());
    let [from, to, flags] = <[String; 3]>::try_from(parts).ok()?;
    if from.is_empty() || !flags.trim().chars().all(|c| "giI&e".contains(c)) {
        return None;
    }
    // Vim'de `( ) + ? | { }` düz karakterdir, ters bölüyle özel olur; Rust'ta tersidir.
    let mut pattern = String::from(if flags.contains('i') { "(?i)" } else { "" });
    let mut it = from.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next()? {
                n @ ('(' | ')' | '+' | '|' | '{' | '}') => pattern.push(n),
                '=' | '?' => pattern.push('?'),
                '<' | '>' => pattern += r"\b",
                n => pattern.extend(['\\', n]),
            },
            '(' | ')' | '+' | '?' | '|' | '{' | '}' => pattern.extend(['\\', c]),
            c => pattern.push(c),
        }
    }
    let mut with = String::new();
    let mut it = to.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next()? {
                n if n.is_ascii_digit() => with += &format!("${{{n}}}"),
                'r' | 'n' => with.push('\n'),
                't' => with.push('\t'),
                n => with.push(n),
            },
            '&' => with += "${0}",
            '$' => with += "$$",
            c => with.push(c),
        }
    }
    Some(Ex::Substitute { lines, pattern, with, all: flags.contains('g') })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` imlecin yeridir. Tuşlarda `<esc>`, `<cr>`, `<c-r>` gibi adlar kullanılır.
    fn play(v: &mut Vim, b: &mut Buffer, keys: &str) -> Out {
        feed(v, b, keys, false)
    }

    /// Tuşları gönderir; `strict` ise ilk başarısız komutta durur.
    fn feed(v: &mut Vim, b: &mut Buffer, keys: &str, strict: bool) -> Out {
        let mut out = Out::Done;
        let mut rest = keys;
        while let Some(c) = rest.chars().next() {
            let named =
                rest.strip_prefix('<').and_then(|r| r.split_once('>')).filter(|(n, _)| n.len() > 1);
            let k = match named {
                Some((n, r)) => {
                    rest = r;
                    let ctrl = n.strip_prefix("c-").and_then(|c| c.chars().next());
                    match (n, ctrl) {
                        (_, Some(c)) => KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
                        ("esc", _) => KeyEvent::from(KeyCode::Esc),
                        ("cr", _) => KeyEvent::from(KeyCode::Enter),
                        ("bs", _) => KeyEvent::from(KeyCode::Backspace),
                        ("down", _) => KeyEvent::from(KeyCode::Down),
                        _ => panic!("{n}"),
                    }
                }
                None => {
                    rest = &rest[c.len_utf8()..];
                    KeyEvent::from(KeyCode::Char(c))
                }
            };
            out = v.key(b, &k);
            if strict && v.failed {
                break;
            }
            // Yazma kipinde arayüz ne yapıyorsa o.
            if out == Out::Pass && v.mode == Mode::Insert {
                match k.code {
                    KeyCode::Char(c) => b.type_char(c, true),
                    KeyCode::Enter => b.newline(),
                    KeyCode::Backspace => b.backspace(),
                    _ => {}
                }
            }
            if let Some(t) = v.yanked.take() {
                v.clip = Some(t);
            }
        }
        out
    }

    /// Metni tuşlardan geçirir ve imleciyle gösterir.
    fn go(text: &str, keys: &str) -> String {
        let at = text.chars().position(|c| c == '|').unwrap();
        let mut b = Buffer::from_text(&text.replacen('|', "", 1));
        b.indent = indent::Indent { tabs: false, width: 4 };
        b.set_caret(at, false);
        let mut v = Vim { page: 10, ..Default::default() };
        play(&mut v, &mut b, keys);
        let mut s: Vec<char> = b.text().chars().collect();
        s.insert(v.cursor(&b), '|');
        s.into_iter().collect()
    }

    /// Başlangıç, tuşlar ve beklenen sonuç.
    fn all(rows: &[(&str, &str, &str)]) {
        for (a, k, z) in rows {
            assert_eq!(go(a, k), *z, "{a:?} {k}");
        }
    }

    /// Hareketler Vim'deki yerlerine gider.
    #[test]
    fn motions() {
        all(&[
            ("|abc\ndef", "llll", "ab|c\ndef"),
            ("ab|c", "hhhh", "|abc"),
            ("|uzun satır\nab\nuzun satır", "$jj", "uzun satır\nab\nuzun satı|r"),
            ("uzun| satır\nab\nuzun satır", "jj", "uzun satır\nab\nuzun| satır"),
            ("|foo.bar baz", "w", "foo|.bar baz"),
            ("|foo.bar baz", "W", "foo.bar |baz"),
            ("|a b\n\nc", "ww", "a b\n|\nc"),
            ("|a b\n\nc", "www", "a b\n\n|c"),
            ("foo bar |baz", "bb", "|foo bar baz"),
            ("|foo bar", "ee", "foo ba|r"),
            ("foo bar| baz", "ge", "foo ba|r baz"),
            ("foo b|ar", "ge", "fo|o bar"),
            ("    a|b", "0", "|    ab"),
            ("    ab|c", "^", "    |abc"),
            ("|a\nb\nc\n", "G", "a\nb\n|c\n"),
            ("|a\nb\nc\n", "2G", "a\n|b\nc\n"),
            ("a\nb\n|c\n", "gg", "|a\nb\nc\n"),
            ("|a(b, c)", "f,", "a(b|, c)"),
            ("|a,b,c", "t,;", "a,|b,c"),
            ("|a,b,c", "f,;,", "a|,b,c"),
            ("a,b,|c", "2F,", "a|,b,c"),
            ("|a\nb\n\nc\nd", "}", "a\nb\n|\nc\nd"),
            ("a\nb\n\nc\n|d", "{", "a\nb\n|\nc\nd"),
            ("x|x f(a, (b))", "%", "xx f(a, (b)|)"),
            ("xx f(a, (b)|)", "%", "xx f|(a, (b))"),
            ("|1\n2\n3\n4\n5\n6\n7\n8", "<c-d>", "1\n2\n3\n4\n5\n|6\n7\n8"),
            ("|a\n  b", "<cr>", "a\n  |b"),
            ("|a👩‍💻b", "ll", "a👩‍💻|b"),
        ]);
    }

    /// İşlemler hareket, sayı ve metin nesneleriyle.
    #[test]
    fn operators() {
        all(&[
            ("|foo bar baz", "dw", "|bar baz"),
            ("|foo bar baz", "2dw", "|baz"),
            ("|a b c d e f g", "2d3w", "|g"),
            ("foo |bar\nbaz", "dw", "foo| \nbaz"),
            ("|foo bar", "de", "| bar"),
            ("foo bar |baz", "db", "foo |baz"),
            ("foo |bar baz", "d$", "foo| "),
            ("foo |bar", "D", "foo| "),
            ("a\n|b\nc", "dd", "a\n|c"),
            ("a\nb\n|c", "dd", "a\n|b"),
            ("a\nb\n|c\n", "dd", "a\n|b\n"),
            ("|a\nb\nc\nd", "d2j", "|d"),
            ("|a\nb\nc", "3dd", "|"),
            ("a\nb|\nc", "dgg", "|c"),
            ("|a\nb\n\nc", "d}", "|\nc"),
            ("x|(a, b)y", "d%", "x|y"),
            ("|foo(bar)", "dt(", "|(bar)"),
            ("|foo bar", "cwyeni<esc>", "yen|i bar"),
            ("fo|o bar", "cwX<esc>", "fo|X bar"),
            ("|foo bar baz", "c2wX<esc>", "|X baz"),
            ("    fo|o\nx", "ccyeni<esc>", "    yen|i\nx"),
            ("a |foo b", "diw", "a | b"),
            ("a f|oo b", "daw", "a |b"),
            ("a f|oo", "daw", "|a"),
            ("f(\"a |b\", c)", "ci\"yeni<esc>", "f(\"yen|i\", c)"),
            ("|x = \"a b\"", "di\"", "x = \"|\""),
            ("f(a, (b|), c)", "di(", "f(a, (|), c)"),
            ("f(a, |b)", "da(", "|f"),
            ("fn a() {\n    x;\n    y|;\n}\n", "di{", "fn a() {\n|}\n"),
            ("a [b, |c]", "yi[$p", "a [b, c]b, |c"),
            ("a\n\nb\n|c\n\nd", "dip", "a\n\n|\nd"),
            ("a\n\nb\n|c\n\nd", "dap", "a\n\n|d"),
            ("|foo", "gUw", "|FOO"),
            ("|FOO bar", "guu", "|foo bar"),
            ("|a\nb", ">j", "    |a\n    b"),
            ("|a\n  b", ">>", "    |a\n  b"),
            ("      |a", "<<", "  |a"),
            ("|abc", "x", "|bc"),
            ("ab|c", "x", "a|b"),
            ("a|bc", "X", "|bc"),
            ("|abc", "2sX<esc>", "|Xc"),
            ("|abc", "rx", "|xbc"),
            ("|abc", "2rx", "x|xc"),
            ("|abc", "9rx", "|abc"),
            ("|aBc", "3~", "Ab|C"),
            ("|a\n    b\nc", "J", "a| b\nc"),
            ("|a\nb\nc", "3J", "a b| c"),
            ("|a\n  b", "gJ", "a|  b"),
        ]);
    }

    /// Kopyalama ve yapıştırma, yazmaçlar.
    #[test]
    fn registers() {
        all(&[
            ("|a\nb", "yyp", "a\n|a\nb"),
            ("a\n|b", "yyP", "a\n|b\nb"),
            ("|a\nb", "yyjp", "a\nb\n|a"),
            ("|foo bar", "yiwwP", "foo fo|obar"),
            ("|ab", "ylp", "a|ab"),
            ("|ab", "yl3p", "aaa|ab"),
            ("|ab", "xp", "b|a"),
            ("|a\nb\nc", "ddp", "b\n|a\nc"),
            ("|bir iki", "\"ayiww\"_diw\"aP", "birbi|r "),
            ("|bir iki", "yiww\"_diwP", "birbi|r "),
            ("|bir iki", "yiwwviwp", "bir bi|r"),
            ("|a\nb", "\"ayyj\"Ayy\"ap", "a\nb\n|a\nb"),
        ]);
        // Başka programda kopyalanan metin yazmacın önüne geçer.
        let mut b = Buffer::from_text("a");
        let mut v = Vim::default();
        play(&mut v, &mut b, "yy");
        v.clip = Some("dış".into());
        play(&mut v, &mut b, "p");
        assert_eq!(b.text(), "adış");
    }

    /// Yazma kipi, geri alma ve `.`.
    #[test]
    fn insert_undo_repeat() {
        all(&[
            ("|ab", "iX<esc>", "|Xab"),
            ("|ab", "aX<esc>", "a|Xb"),
            ("  a|b", "IX<esc>", "  |Xab"),
            ("|ab", "AX<esc>", "ab|X"),
            ("|ab", "3ix<esc>", "xx|xab"),
            ("    a|b\nc", "oX<esc>", "    ab\n    |X\nc"),
            ("    a|b", "OX<esc>", "    |X\n    ab"),
            ("    a|b", "o<esc>", "    ab\n|"),
            ("|ab", "ibir iki<esc>u", "|ab"),
            ("|ab", "ibir<esc>aiki<esc>u", "bir|ab"),
            ("|ab", "ibir<esc>u<c-r>", "|birab"),
            ("|a b c", "dw..", "|"),
            ("|a b c", "cwX<esc>w.", "X |X c"),
            ("|a\nb", "Ax<esc>j.", "ax\nb|x"),
            ("|a\nb\nc\nd", "ddj.", "b\n|d"),
            ("|a\nb\nc\nd", "Vjd.", "|"),
            ("|abcdef", "vld.", "|ef"),
            ("|a\nb", "ox<cr>y<esc>j.", "a\nx\ny\nb\nx\n|y"),
            ("|", "if(<esc>", "f|()"),
        ]);
    }

    /// Görsel kipler.
    #[test]
    fn visual() {
        all(&[
            ("|foo bar", "ved", "| bar"),
            ("foo ba|r", "vbd", "foo| "),
            ("|a\nb\nc", "Vjd", "|c"),
            ("a\n|b", "Vyp", "a\nb\n|b"),
            ("|a\nb\nc", "VjJ", "a| b\nc"),
            ("|abc def", "veU", "|ABC def"),
            ("|abc def", "vecX<esc>", "|X def"),
            ("f(a, |b)", "vi(d", "f(|)"),
            ("a |bb c", "viwrx", "a |xx c"),
            ("|a\nb", "Vj>", "    |a\n    b"),
            ("a|bcd", "vlohd", "|d"),
            ("|abc", "v<esc>x", "|bc"),
            ("a|bc", "v$d", "|a"),
        ]);
        // Fareyle seçim yapılınca da seçim kipine girilir.
        let mut b = Buffer::from_text("abcdef");
        let mut v = Vim::default();
        b.select(1..4);
        play(&mut v, &mut b, "d");
        assert_eq!((b.text().as_str(), v.mode), ("aef", Mode::Normal));
    }

    /// Arayüze bırakılan işler ve salt okunur belge.
    #[test]
    fn requests() {
        let ask = |keys: &str| {
            let mut b = Buffer::from_text("foo bar\nbaz\n");
            play(&mut Vim::default(), &mut b, keys)
        };
        assert_eq!(ask("/"), Out::Find(false));
        assert_eq!(ask("N"), Out::Next(false));
        assert_eq!(ask("w*"), Out::Star("bar".into(), true));
        assert_eq!(ask(":"), Out::Ex("".into()));
        assert_eq!(ask("V:"), Out::Ex("'<,'>".into()));
        assert_eq!(ask("gcc"), Out::Comment);
        assert_eq!(ask("=="), Out::Reindent);
        assert_eq!(ask("zz"), Out::Scroll('z'));
        assert_eq!(ask("<c-s>"), Out::Pass);
        assert_eq!(ask("<esc>"), Out::Pass);
        assert_eq!(ask("2d<esc>"), Out::Done);
        let mut b = Buffer::from_text("foo");
        let mut v = Vim { read_only: true, ..Default::default() };
        assert_eq!(play(&mut v, &mut b, "x"), Out::ReadOnly);
        assert_eq!((play(&mut v, &mut b, "yy"), b.text().as_str()), (Out::Done, "foo"));
    }

    /// `:` komutları.
    #[test]
    fn commands() {
        let x = |s: &str| ex(s, (4, 9, (2, 3)));
        assert_eq!(x("w"), Ok(Ex::Write(false, false, None)));
        assert_eq!(x("w yeni ad.txt"), Ok(Ex::Write(false, false, Some("yeni ad.txt".into()))));
        assert_eq!(x("wq"), Ok(Ex::Quit(false, false, true)));
        assert_eq!(x("qa!"), Ok(Ex::Quit(true, true, false)));
        assert_eq!((x("7"), x("$"), x("99")), (Ok(Ex::Line(6)), Ok(Ex::Line(9)), Ok(Ex::Line(9))));
        assert!(x("").is_err() && x("olmayan").is_err() && x("e").is_err());
        let s = |l, p: &str, w: &str, all| {
            Ok(Ex::Substitute { lines: l, pattern: p.into(), with: w.into(), all })
        };
        assert_eq!(x("s/a/b"), s((4, 4), "a", "b", false));
        assert_eq!(x("%s/a(/b$/g"), s((0, 9), r"a\(", "b$$", true));
        assert_eq!(x(r"'<,'>s#\(a\)/#[\1&]#gi"), s((2, 3), "(?i)(a)/", "[${1}${0}]", true));
        assert_eq!(x(".,+2s/x//"), s((4, 6), "x", "", false));
        assert!(x("s/").is_err());
    }

    /// Rastgele tuşlar hiçbir durumda çökme yaratmaz ve geri alınabilir.
    #[test]
    fn random_keys_do_not_crash() {
        let keys: Vec<char> =
            "hjklwWbBeE0^$GgfFtT;,{}%dcy><=~uUiaIAoOsSxXDCYJpPvVrR.\"_1239()[] \"'nzZ"
                .chars()
                .collect();
        let mut seed = 7u64;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for text in ["", "\n", "fn a(b) {\n    şey(👩‍💻, \"x y\");\n}\n\nson", "\n\n  \n\tx"]
        {
            for _ in 0..60 {
                let mut b = Buffer::from_text(text);
                let mut v = Vim { page: 5, ..Default::default() };
                for _ in 0..80 {
                    let k = keys[rnd(keys.len())].to_string();
                    play(&mut v, &mut b, if rnd(9) == 0 { "<esc>" } else { &k });
                    assert!(v.cursor(&b) <= b.rope().len_chars());
                    // Büyüyen metin denemeyi yavaşlatmasın.
                    if b.rope().len_chars() > 5000 {
                        break;
                    }
                }
                play(&mut v, &mut b, "<esc><esc>");
                while b.undo() {}
                assert_eq!(b.text(), text);
            }
        }
    }

    /// Binlerce kısa komutu gerçek Vim'le karşılaştırır. Vim sürümüne bağlı olduğu için elle çalıştırılır:
    /// `cargo test --lib against_real_vim -- --ignored`.
    #[test]
    #[ignore]
    fn against_real_vim() {
        let texts = [
            "foo.bar(baz, \"q w\")  end\n\n    if (a[1]) {\n        x = y;\n        call(z);\n    }\nson satir",
            "a b\n\n\n  c d\ne",
            "bir",
        ];
        let motions = [
            "h", "l", "j", "k", "w", "W", "b", "B", "e", "E", "ge", "gE", "0", "^", "$", "gg", "G",
            "2G", "fa", "ta", "F(", "T(", "{", "}", "%", "2w", "3e", "2b", "2j", "2k", "f(;",
            "t(;", "f(,",
        ];
        let objects =
            ["iw", "aw", "iW", "aW", "i\"", "a\"", "i(", "a(", "i{", "a{", "i[", "a[", "ip", "ap"];
        let single = [
            "x",
            "3x",
            "X",
            "2X",
            "D",
            "dd",
            "2dd",
            "yyp",
            "yyP",
            "ywP",
            "yw$p",
            "yjp",
            "J",
            "gJ",
            "~",
            "3~",
            "rz",
            "2rz",
            "guu",
            "gUU",
            "g~~",
            "ix\x1b",
            "ax\x1b",
            "Ix\x1b",
            "Ax\x1b",
            "3ix\x1b",
            "sx\x1b",
            "Sx\x1b",
            "Cx\x1b",
            "ccx\x1b",
            "Ox\x1b",
            "ddp",
            "xp",
            ">>",
            "<<",
            ">j",
            "x.",
            "ix\x1bl.",
            "Ax\x1bj.",
            "cwx\x1bw.",
            "viwd",
            "vjd",
            "Vd",
            "Vjd",
            "vey$p",
            "v$d",
            "vld",
            "Vyp",
            "VjJ",
            "viwU",
            "vjy",
            "Vj>",
            "yiwviwp",
            "yyviwp",
            "yiwVp",
            "yyVp",
            "vap~",
            "vi(d",
            "va{d",
            "vwrx",
            "\x04",
            "\x15",
        ];
        let mut cmds: Vec<String> = motions.iter().map(|m| m.to_string()).collect();
        for m in motions.iter().chain(&objects) {
            cmds.extend(["d", "y", "gU", ">"].map(|o| format!("{o}{m}")));
            cmds.push(format!("c{m}x\x1b"));
            cmds.push(format!("y{m}P"));
        }
        cmds.extend(single.iter().map(|s| s.to_string()));
        let (mut cases, mut own) = (Vec::new(), Vec::new());
        for t in texts {
            for (at, _) in t
                .char_indices()
                .filter(|(i, c)| *c != '\n' || *i == 0 || t.as_bytes()[i - 1] == b'\n')
            {
                for k in &cmds {
                    let (line, _) = Buffer::from_text(t).line_col(at);
                    let empty = t.split('\n').nth(line) == Some("");
                    let twice = k.len() > 2 && (k.contains(';') || k.contains(','));
                    // Bilinen farklar: boş satırdaki sözcük nesnesi ve `c2w` alt satıra taşar, boş
                    // aralıkta `gU` bir harf çevirir.
                    let word =
                        empty && ["iw", "aw", "iW", "aW", "2w"].iter().any(|o| k.contains(o));
                    // Metnin son harfinde Vim harekete uyarı verip kalan tuşları atar.
                    let end = at + 1 == t.len() && matches!(k.as_str(), "vey$p" | "vwrx");
                    if twice || word || end || matches!(k.as_str(), "gU0" | "gU^" | "gUh" | "gU{") {
                        continue;
                    }
                    let mut b = Buffer::from_text(t);
                    b.indent = indent::Indent { tabs: false, width: 4 };
                    b.set_caret(at, false);
                    let mut v = Vim { page: 10, ..Default::default() };
                    let keys = k
                        .replace('\x1b', "<esc>")
                        .replace('\x12', "<c-r>")
                        .replace('\x04', "<c-d>")
                        .replace('\x15', "<c-u>");
                    feed(&mut v, &mut b, &keys, true);
                    let (l, c) = b.line_col(v.cursor(&b));
                    let (line, col) = Buffer::from_text(t).line_col(at);
                    cases.push(serde_json::json!([
                        t.split('\n').collect::<Vec<_>>(),
                        line + 1,
                        col + 1,
                        k
                    ]));
                    own.push(serde_json::json!([b.text(), l + 1, c + 1]));
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        let (i, o, s) = (d.path().join("i"), d.path().join("o"), d.path().join("s.vim"));
        std::fs::write(&i, serde_json::to_string(&cases).unwrap()).unwrap();
        let script = format!(
            "set nocp sw=4 et ai sol nojs noeol scroll=5 ul=1000\nlet out = []\nfor c in json_decode(readfile('{}')[0])\n  let u=&ul\n  set ul=-1\n  silent %d _\n  call setline(1, c[0])\n  let &ul=u\n  let @\" = ''\n  call cursor(c[1], c[2])\n  set scroll=5\n  try\n    silent exe 'normal! ' . c[3]\n  catch\n  endtry\n  call add(out, [join(getline(1, '$'), \"\\n\"), line('.'), col('.')])\nendfor\ncall writefile([json_encode(out)], '{}')\nqa!\n",
            i.display(),
            o.display()
        );
        std::fs::write(&s, script).unwrap();
        let st = std::process::Command::new("vim")
            .args(["-u", "NONE", "-i", "NONE", "-N", "-n", "-es", "-S"])
            .arg(&s)
            .status();
        assert!(st.is_ok(), "vim kurulu değil");
        let real: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(&o).unwrap()).unwrap();
        assert_eq!(real.len(), own.len());
        let mut bad = std::collections::BTreeMap::<String, Vec<String>>::new();
        for ((c, a), z) in cases.iter().zip(&own).zip(&real) {
            // Boş satırda sütun 1 sayılır; ikisi de aynıdır.
            if a != z {
                bad.entry(c[3].to_string())
                    .or_default()
                    .push(format!("{}:{}\n   yont {a}\n   vim  {z}", c[1], c[2]));
            }
        }
        let n: usize = bad.values().map(Vec::len).sum();
        println!("{} denemede {n} fark", own.len());
        for (k, v) in &bad {
            println!("{k} ({}) {}", v.len(), v[0]);
        }
        assert!(bad.is_empty());
    }
}
