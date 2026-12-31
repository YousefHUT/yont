//! Assembly'nin arayüzü: işlemci seçimi, yazmaçlar, yığın ve makine kodu görünümü.

use super::debug::Status;
use super::overlay::{Ask as Question, Item, Kind as List, Overlay, Picker};
use super::panels::RowItem;
use super::viewer::{Line, Source, Viewer};
use super::{Act, App, Focus, Level, Tab};
use crate::asm::{self, Arch};
use crate::dap::Ask;
use crate::keymap::Command;
use crate::s;
use crate::theme::Theme;
use ratatui::style::{Modifier, Style};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;

/// Durum çubuğunda gösterilen işlemci; belge değişmedikçe yeniden aranmaz.
#[derive(Default)]
pub struct Seen {
    /// Belgenin kimliği ve sürümü.
    key: (u64, u64),
    /// Bulunan işlemciler, en olasısı başta.
    list: Vec<&'static Arch>,
}

/// Bir yazmaç.
#[derive(Debug, Clone, PartialEq)]
pub struct Reg {
    /// Adı.
    pub name: String,
    /// Onaltılık değeri.
    value: String,
    /// Onluk değeri ya da açık bayraklar.
    note: String,
    /// Son duruştan beri değişti.
    changed: bool,
}

/// Makine kodunun bir komutu.
#[derive(Debug, Clone, PartialEq)]
pub struct Ins {
    /// Adresi.
    address: String,
    /// Baytları.
    bytes: String,
    /// Komut.
    text: String,
    /// Kaynaktaki satır; bilinmiyorsa `None`.
    line: Option<u64>,
}

/// Duruşta işlemciden okunanlar.
#[derive(Default)]
pub struct Machine {
    /// Assembly programı: yazmaçlar hep açıktır ve adımlar komut komuttur.
    pub raw: bool,
    /// Öykünücüye bağlanıldı; ilk duruş programın başıdır.
    pub enter: bool,
    /// Breakpoint yoksa programın ilk komutunda beklenir.
    pub hold: bool,
    /// Program öykünücüde, yont'un terminalinde çalışıyor.
    pub remote: bool,
    /// Adres genişliği; bilinmiyorsa 0 ve bilgisayarınki sayılır.
    pub bits: u8,
    /// Yazmaçlar bölümü açık.
    pub open: bool,
    /// Yazmaçlar.
    regs: Vec<Reg>,
    /// Yığının başı: adres ve değer.
    stack: Vec<(String, String)>,
    /// Durulan komutun adresi.
    pub pc: String,
    /// Gösterilen makine kodu.
    code: Vec<Ins>,
    /// Adreslere konmuş breakpoint'ler.
    addresses: BTreeSet<String>,
}

/// Adresi sayıya çevirir.
fn number(s: &str) -> Option<u64> {
    u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// gdb'nin `info registers` çıktısı. MIPS'te adlar ve değerler alt alta satırlardadır.
fn registers(text: &str) -> Vec<Reg> {
    let mut out = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let hex = |w: &str| w.len() >= 8 && w.chars().all(|c| c.is_ascii_hexdigit());
    for l in text.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let Some(first) = w.first() else { continue };
        let row = if first.starts_with('R') && !names.is_empty() { &w[1..] } else { &w[..] };
        if !names.is_empty() && !row.is_empty() && row.iter().all(|x| hex(x)) {
            for (n, v) in names.drain(..).zip(row) {
                let reg = Reg {
                    name: n.into(),
                    value: format!("0x{v}"),
                    note: String::new(),
                    changed: false,
                };
                out.push(reg);
            }
        } else if w.len() >= 2 && w[1].starts_with("0x") {
            // Büyük harfli adlar ARM'ın yüzlerce sistem yazmacıdır.
            if first.chars().any(|c| c.is_ascii_lowercase()) || matches!(*first, "SREG" | "SP") {
                let rest = l[l.find(w[1]).unwrap_or(0) + w[1].len()..].trim();
                let note = if rest == w[1] { "" } else { rest };
                out.push(Reg {
                    name: (*first).into(),
                    value: w[1].into(),
                    note: note.into(),
                    changed: false,
                });
            }
        } else if w.iter().all(|x| !hex(x)) {
            names = w;
        }
    }
    for r in &mut out {
        // ARM'ın durum yazmacındaki bayraklar da adıyla yazılır.
        if let Some(n) = number(&r.value).filter(|_| r.name == "cpsr") {
            let on: String = "NZCV"
                .chars()
                .enumerate()
                .filter(|(i, _)| n >> (31 - i) & 1 == 1)
                .map(|x| x.1)
                .collect();
            r.note = format!("[ {on} ]");
        }
        r.note = r.note.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    out
}

/// gdb'nin `x/16xw` çıktısı: her satırda adres ve değerler.
fn memory(text: &str, size: u64) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for l in text.lines() {
        let Some((at, rest)) = l.split_once(':') else { continue };
        let Some(at) = at.split_whitespace().next().and_then(number) else { continue };
        for (i, v) in rest.split_whitespace().enumerate() {
            out.push((format!("{:#x}", at + i as u64 * size), v.to_string()));
        }
    }
    out
}

/// Base64 metnin baytları.
fn base64(s: &str) -> Vec<u8> {
    let abc = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for v in s.bytes().filter_map(|b| abc.iter().position(|x| *x == b)) {
        (acc, bits) = (acc << 6 | v as u32, bits + 6);
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// Görünümün boş satırı.
fn row(spans: Vec<(String, Style)>) -> Line {
    Line { spans, bg: None, hunk: None, at: None, act: None }
}

impl Machine {
    /// Yığındaki bir değerin bayt sayısı.
    fn word(&self) -> u64 {
        if self.bits == 32 { 4 } else { 8 }
    }
}

impl App {
    /// Etkin assembly dosyasının işlemcileri; assembly değilse boş.
    pub fn asm_seen(&mut self) -> Vec<&'static Arch> {
        let Some(d) = self.current_doc() else { return Vec::new() };
        let (ext, key) = (d.d.ext(), (d.d.id, d.d.buffer.version()));
        if !asm::is_asm(&ext) || ext == "wat" {
            return Vec::new();
        }
        if self.asm.key != key || self.asm.list.is_empty() {
            let text = self.current_doc().map(|d| d.d.buffer.text()).unwrap_or_default();
            self.asm = Seen { key, list: asm::detect(&ext, &text) };
        }
        let mut list = self.asm.list.clone();
        let own = self.current_path().and_then(|p| self.asm_chosen(&p));
        if let Some(a) = own.and_then(|id| asm::by_id(&id)) {
            list.retain(|x| x.id != a.id);
            list.insert(0, a);
        }
        list
    }

    /// Dosya için seçilmiş işlemcinin kısa adı.
    pub fn asm_chosen(&self, p: &Path) -> Option<String> {
        self.state.asm.get(p).cloned()
    }

    /// Durum çubuğundan açılan işlemci listesi; olası olanlar başta.
    pub fn asm_menu(&mut self) {
        let list = self.asm_seen();
        let Some(cur) = list.first().map(|a| a.id.clone()) else { return };
        let rest = asm::all().iter().filter(|a| !list.iter().any(|x| x.id == a.id));
        let all: Vec<&Arch> = list.iter().copied().chain(rest).collect();
        let items = all
            .into_iter()
            .map(|a| {
                let how = match (a.board.is_empty(), a.native()) {
                    (false, _) => s!("kart öykünücüsü", "board emulator"),
                    (_, true) => s!("bu bilgisayar", "this computer"),
                    _ => s!("öykünücü", "emulator"),
                };
                let mark = if a.id == cur { "✓" } else { " " };
                Item::new(format!("{mark} {}", a.name), how, Act::AsmArch(a.id.clone()))
            })
            .collect();
        let mut p = Picker::list(s!("İşlemci", "Processor"), items);
        p.kind = List::List;
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Dosyanın işlemcisini seçer ve hatırlar.
    pub fn asm_set(&mut self, id: String) {
        let Some(p) = self.current_path() else { return };
        self.state.update(|s| {
            // Önceki işlemcinin hatırlanan komutu artık geçerli değildir.
            s.runs.remove(&p);
            s.debugs.remove(&p);
            s.asm.insert(p, id);
        });
    }

    // ---- duruş ----

    /// Durulunca işlemcinin durumunu ister.
    pub fn machine_read(&mut self) {
        let view = self.code_tab().is_some();
        let Some(d) = self.debug.session.as_mut().filter(|d| d.name == "gdb") else { return };
        let Some(frame) = d.frame_id() else { return };
        let repl = |e: &str| json!({"expression": e, "context": "repl", "frameId": frame});
        if d.machine.raw || d.machine.open {
            d.client.ask(Ask::Regs, "evaluate", repl("info registers"));
            let unit = if d.machine.word() == 8 { "g" } else { "w" };
            d.client.ask(Ask::Stack2, "evaluate", repl(&format!("x/16x{unit} $sp")));
        }
        if view || d.machine.raw && !d.has_source() {
            let known = d.machine.code.iter().any(|i| number(&i.address) == number(&d.machine.pc));
            if known {
                self.code_draw();
            } else {
                d.client.ask(Ask::Symbol, "evaluate", repl("info symbol $pc"));
            }
        }
    }

    /// Yazmaçların yanıtı.
    pub fn machine_regs(&mut self, b: &Value) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let mut new = registers(b["result"].as_str().unwrap_or(""));
        for r in &mut new {
            let old = d.machine.regs.iter().find(|o| o.name == r.name);
            r.changed = old.is_some_and(|o| o.value != r.value);
        }
        d.machine.regs = new;
    }

    /// Yığının yanıtı; okunamıyorsa bölüm görünmez.
    pub fn machine_stack(&mut self, b: Option<&Value>) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let size = d.machine.word();
        d.machine.stack =
            b.map_or(Vec::new(), |b| memory(b["result"].as_str().unwrap_or(""), size));
    }

    /// Durulan yerin hangi fonksiyonun içinde olduğu geldi; makine kodu onun başından istenir.
    pub fn machine_symbol(&mut self, b: Option<&Value>) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let text = b.and_then(|b| b["result"].as_str()).unwrap_or("");
        // `ad + 12 in section .text`
        let back = text.split(" in section").next().and_then(|t| t.rsplit_once(" + "));
        let back = back.and_then(|(_, n)| n.trim().parse::<u64>().ok()).filter(|n| *n < 4000);
        let start = number(&d.machine.pc).map(|pc| pc - back.unwrap_or(0).min(pc));
        let Some(start) = start else { return };
        let args = json!({
            "memoryReference": format!("{start:#x}"), "instructionCount": 200 + back.unwrap_or(0) / 2
        });
        d.client.ask(Ask::Code, "disassemble", args);
    }

    /// Makine kodu geldi: görünüm açılır ya da yenilenir.
    pub fn machine_code(&mut self, b: &Value) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let all = b["instructions"].as_array().into_iter().flatten();
        d.machine.code = all
            .map(|i| Ins {
                address: text(&i["address"]),
                bytes: text(&i["instructionBytes"]).replace(' ', ""),
                text: text(&i["instruction"]).split_whitespace().collect::<Vec<_>>().join(" "),
                line: i["line"].as_u64(),
            })
            .collect();
        // Satır bilgisi olan programda son satırdan sonrası kod değildir.
        if let Some(n) = d.machine.code.iter().rposition(|i| i.line.is_some()) {
            d.machine.code.truncate(n + 1);
        }
        self.code_draw();
    }

    // ---- makine kodu görünümü ----

    /// Görünümün bölmesi ve sekmesi.
    fn code_tab(&self) -> Option<(usize, usize)> {
        self.panes.iter().enumerate().find_map(|(k, p)| {
            let i = p
                .tabs
                .iter()
                .position(|t| matches!(t, Tab::View(v) if v.source == Source::Code))?;
            Some((k, i))
        })
    }

    /// Görünüm açık ve klavye onda.
    pub fn code_focused(&self) -> bool {
        matches!(self.tab(), Some(Tab::View(v)) if v.source == Source::Code)
    }

    /// Makine kodunu açar; program durmamışsa bir şey göstermez.
    pub fn code_open(&mut self) {
        let gdb = self.debug.session.as_ref().is_some_and(|d| d.name == "gdb");
        if !gdb || !self.debug_stopped() {
            return self.say(
                Level::Info,
                s!(
                    "Önce programı bir breakpoint'te durdur",
                    "Stop the program at a breakpoint first"
                ),
            );
        }
        if self.code_tab().is_none() {
            let mut v = Viewer::text(s!("Makine kodu", "Machine code").into(), "", &self.theme);
            v.source = Source::Code;
            self.push_tab(Tab::View(Box::new(v)));
        }
        if let Some((k, i)) = self.code_tab() {
            (self.pane, self.panes[k].active, self.focus) = (k, i, Focus::Editor);
        }
        self.machine_read();
    }

    /// Satırları oturumdaki koddan yeniden kurar ve durulan komutu görünür yapar.
    fn code_draw(&mut self) {
        if self.code_tab().is_none() {
            self.code_open();
        }
        let (t, Some((k, i))) = (self.theme, self.code_tab()) else { return };
        let Some(d) = self.debug.session.as_ref() else { return };
        let pc = number(&d.machine.pc);
        let wide = d.machine.code.iter().map(|i| i.bytes.len()).max().unwrap_or(0).min(22);
        let mut here = 0;
        let lines: Vec<Line> = d
            .machine
            .code
            .iter()
            .enumerate()
            .map(|(n, x)| {
                let on = number(&x.address) == pc;
                if on {
                    here = n;
                }
                code_line(x, on, d.machine.addresses.contains(&x.address), wide, &t)
            })
            .collect();
        let h = self.panes[k].area.height.max(4) as usize;
        if let Some(Tab::View(v)) = self.panes[k].tabs.get_mut(i) {
            v.lines = lines;
            v.sel = here;
            if here < v.scroll || here + 2 >= v.scroll + h {
                v.scroll = here.saturating_sub(h / 3);
            }
        }
    }

    /// Oturum bitince görünüm kapanır.
    pub fn code_close(&mut self) {
        if let Some((k, i)) = self.code_tab() {
            let p = &mut self.panes[k];
            p.tabs.remove(i);
            if p.active > i || p.active >= p.tabs.len() {
                p.active = p.active.saturating_sub(1);
            }
            self.tidy_panes();
        }
    }

    /// Seçili komutun adresine breakpoint koyar ya da kaldırır.
    pub fn code_breakpoint(&mut self, address: Option<String>) {
        let line = match self.tab() {
            Some(Tab::View(v)) => v.sel,
            _ => 0,
        };
        let Some(d) = self.debug.session.as_mut() else { return };
        let Some(a) = address.or_else(|| Some(d.machine.code.get(line)?.address.clone())) else {
            return;
        };
        if !d.machine.addresses.remove(&a) {
            d.machine.addresses.insert(a);
        }
        let list: Vec<Value> =
            d.machine.addresses.iter().map(|a| json!({"instructionReference": a})).collect();
        d.client.ask(Ask::Other, "setInstructionBreakpoints", json!({"breakpoints": list}));
        self.code_draw();
        let p = &mut self.panes[self.pane];
        if let Some(Tab::View(v)) = p.tabs.get_mut(p.active) {
            v.sel = line;
        }
    }

    /// Yazmacın yeni değerini sorar.
    pub fn reg_ask(&mut self, name: String) {
        let Some(d) = self.debug.session.as_ref() else { return };
        let old = d.machine.regs.iter().find(|r| r.name == name).map(|r| r.value.clone());
        let hint = s!("Onluk ya da 0x ile onaltılık", "Decimal, or hexadecimal with 0x");
        self.prompt(&name, &old.unwrap_or_default(), Question::Register(name.clone()), hint);
    }

    /// Yazmacı değiştirir ve değerleri yeniden okur.
    pub fn reg_set(&mut self, name: &str, value: &str) {
        let digits = value.trim().trim_start_matches('-');
        let hex =
            digits.strip_prefix("0x").is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
        // Değer doğrudan gdb'ye gider; yalnızca sayı kabul edilir.
        if digits.is_empty() || !hex && !digits.chars().all(|c| c.is_ascii_digit()) {
            return self.say(Level::Bad, s!("Bir sayı yaz", "Enter a number"));
        }
        let Some(d) = self.debug.session.as_mut().filter(|d| d.status == Status::Stopped) else {
            return;
        };
        let set = format!("set ${name} = {}", value.trim());
        let args = json!({"expression": set, "context": "repl", "frameId": d.frame_id()});
        d.client.ask(Ask::Other, "evaluate", args);
        self.machine_read();
    }

    /// Belleğin bakılacak adresini sorar.
    pub fn memory_ask(&mut self) {
        let sp =
            self.debug.session.as_ref().and_then(|d| d.machine.stack.first().map(|s| s.0.clone()));
        let hint = s!("Adres, ör. 0x4000", "An address, e.g. 0x4000");
        self.prompt(
            s!("Belleğe bak", "View memory"),
            &sp.unwrap_or_default(),
            Question::Memory,
            hint,
        );
    }

    /// Adresteki 1 KB'ı ister.
    pub fn memory_read(&mut self, at: &str) {
        let Some(n) = number(at.trim()) else {
            return self.say(Level::Bad, s!("Geçerli bir adres yaz", "Enter a valid address"));
        };
        let Some(d) = self.debug.session.as_mut().filter(|d| d.status == Status::Stopped) else {
            return;
        };
        let args = json!({"memoryReference": format!("{n:#x}"), "count": 1024});
        d.client.ask(Ask::Memory, "readMemory", args);
    }

    /// Okunan belleği salt okunur sekmede gösterir.
    pub fn memory_show(&mut self, b: &Value) {
        let at = b["address"].as_str().and_then(number).unwrap_or(0);
        let bytes = base64(b["data"].as_str().unwrap_or(""));
        let text: Vec<String> = bytes
            .chunks(16)
            .enumerate()
            .map(|(i, c)| {
                let hex: String = c.iter().map(|b| format!("{b:02x} ")).collect();
                let show = |b: &u8| if (32..127).contains(b) { *b as char } else { '·' };
                let chars: String = c.iter().map(show).collect();
                format!("{:016x}  {hex:<48} {chars}", at + i as u64 * 16)
            })
            .collect();
        let title = format!("{} {at:#x}", s!("Bellek", "Memory"));
        let v = Viewer::text(title, &text.join("\n"), &self.theme);
        self.push_tab(Tab::View(Box::new(v)));
        self.focus = Focus::Editor;
    }

    // ---- panel ----

    /// Paneldeki yazmaç, yığın ve makine kodu satırları.
    pub fn machine_rows(&self, v: &mut Vec<RowItem>) {
        let t = &self.theme;
        let Some(d) = self.debug.session.as_ref() else { return };
        if d.name != "gdb" || d.status != Status::Stopped {
            return;
        }
        let head = |s: &str, act: Option<Act>| RowItem {
            left: vec![(s.into(), Style::new().fg(t.accent).add_modifier(Modifier::BOLD))],
            act,
            ..Default::default()
        };
        let m = &d.machine;
        let open = m.raw || m.open;
        let sign = if open { "▾ " } else { "▸ " };
        let mut title =
            head(&format!("{sign}{}", s!("Yazmaçlar", "Registers")), Some(Act::DebugRegs));
        title.right = vec![(
            format!(" {} ", s!("Makine kodu", "Machine code")),
            Style::new().fg(t.sub).bg(t.raised),
            Act::Cmd(Command::MachineCode),
        )];
        v.push(title);
        if !open {
            return;
        }
        for r in &m.regs {
            let st = Style::new().fg(if r.changed { t.yellow } else { t.fg });
            v.push(RowItem {
                left: vec![
                    (format!("  {:<6} ", r.name), Style::new().fg(t.blue)),
                    (r.value.clone(), if r.changed { st.add_modifier(Modifier::BOLD) } else { st }),
                    (format!("  {}", r.note), Style::new().fg(t.dim)),
                ],
                act: Some(Act::DebugReg(r.name.clone())),
                ..Default::default()
            });
        }
        if !m.stack.is_empty() {
            v.push(head(s!("Yığın", "Stack"), Some(Act::DebugMemory)));
        }
        for (i, (at, x)) in m.stack.iter().enumerate() {
            v.push(RowItem {
                left: vec![
                    (if i == 0 { "▸ " } else { "  " }.into(), Style::new().fg(t.yellow)),
                    (format!("+{:<4}", i as u64 * m.word()), Style::new().fg(t.faint)),
                    (short(x), Style::new().fg(t.fg)),
                ],
                act: Some(Act::CopyText(format!("{at}: {x}"))),
                ..Default::default()
            });
        }
    }
}

/// Değerin baştaki sıfırları atılmış hâli; dar panele sığar.
fn short(x: &str) -> String {
    let d = x.trim_start_matches("0x").trim_start_matches('0');
    format!("0x{}", if d.is_empty() { "0" } else { d })
}

/// Makine kodunun bir satırı: işaret, adres, baytlar, komut ve kaynak satırı.
fn code_line(x: &Ins, on: bool, stop: bool, wide: usize, t: &Theme) -> Line {
    let (name, rest) = x.text.split_once(' ').unwrap_or((&x.text, ""));
    let mark = match (on, stop) {
        (true, _) => ("▶ ", t.yellow),
        (_, true) => ("● ", t.red),
        _ => ("  ", t.dim),
    };
    let bytes: String = x.bytes.chars().take(wide).collect();
    let mut l = row(vec![
        (mark.0.into(), Style::new().fg(mark.1)),
        (format!("{}  ", x.address), Style::new().fg(t.faint)),
        (format!("{bytes:<wide$}  "), Style::new().fg(t.dim)),
        (format!("{name:<8}"), Style::new().fg(t.blue)),
        (rest.into(), Style::new().fg(t.fg)),
        (x.line.map(|l| format!("   :{l}")).unwrap_or_default(), Style::new().fg(t.faint)),
    ]);
    l.bg = on.then_some(t.raised);
    l.act = Some(Act::CodeStop(x.address.clone()));
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gdb'nin iki ayrı yazmaç biçimi, yığın ve bellek yanıtı okunur.
    #[test]
    fn reads_gdb() {
        let r = registers(
            "rax            0x5                 5\neflags         0x246               [ PF ZF IF ]\nrip            0x401005            0x401005 <_start+5>\nID_MMFR0       0x10101105          269\ncpsr           0x60000010          1610612752\n",
        );
        let v: Vec<String> =
            r.iter().map(|r| format!("{} {} {}", r.name, r.value, r.note)).collect();
        assert_eq!(
            v,
            [
                "rax 0x5 5",
                "eflags 0x246 [ PF ZF IF ]",
                "rip 0x401005 0x401005 <_start+5>",
                "cpsr 0x60000010 [ ZC ]"
            ]
        );
        let m = registers(
            "          zero       at\n R0   00000000 0000000c \n            sr       pc\n      24000010 00020150 \n",
        );
        let v: Vec<String> = m.iter().map(|r| format!("{}={}", r.name, r.value)).collect();
        assert_eq!(v, ["zero=0x00000000", "at=0x0000000c", "sr=0x24000010", "pc=0x00020150"]);
        let s = memory("0x7ffe10:\t0x0000000000000001\t0x00007fff\n0x7ffe20 <x+4>:\t0x2\n", 8);
        assert_eq!(s[1], ("0x7ffe18".into(), "0x00007fff".into()));
        assert_eq!(s[2].0, "0x7ffe20");
        assert_eq!(base64("kwjQBXMAAAA="), [0x93, 0x08, 0xd0, 0x05, 0x73, 0, 0, 0]);
    }
}
