//! Hata ayıklama oturumu: breakpoint'ler, duraklar, değişkenler ve panel.

use super::overlay::{Item, Kind as List, Overlay, Picker};
use super::panels::RowItem;
use super::run::Saved;
use super::{Act, App, Focus, Level, Panel};
use crate::dap::{Ask, Client, Event};
use crate::debug::{self, Kind, Launch, Plan};
use crate::document::ext_of;
use crate::keymap::Command;
use crate::run::Env;
use crate::terminal::Terminal;
use crate::{f, s};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Modifier, Style};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Dosyalara göre breakpoint satırları, sıfırdan başlar.
pub type Breakpoints = BTreeMap<PathBuf, BTreeSet<usize>>;

/// Oturumun durumu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    /// Hata ayıklayıcı açılıyor.
    Starting,
    /// Program çalışıyor.
    Running,
    /// Program durdu; değişkenler okunabilir.
    Stopped,
}

/// Çağrı yığınındaki bir çağrı.
#[derive(Debug, Clone)]
struct Frame {
    /// Hata ayıklayıcının verdiği numara.
    id: i64,
    /// Fonksiyonun adı.
    name: String,
    /// Kaynak dosya; kitaplık kodunda bulunmayabilir.
    path: Option<PathBuf>,
    /// Satır, sıfırdan başlar.
    line: usize,
    /// Kütüphane sınıfının sunucudaki adresi.
    library: Option<String>,
    /// Komutun adresi; bilinmiyorsa boş.
    pc: String,
}

/// Değişken ağacının bir düğümü. İlk düzey `Locals` gibi gruplardır.
#[derive(Debug, Clone, Default)]
struct Var {
    /// Adı.
    name: String,
    /// Değeri.
    value: String,
    /// Türü; bilinmiyorsa boş.
    kind: String,
    /// İçini istemek için numara; içi yoksa 0.
    reference: i64,
    /// Okunmuş içi.
    inside: Option<Vec<Var>>,
    /// Açık gösteriliyor.
    open: bool,
}

/// Süren hata ayıklama.
pub struct Session {
    /// Hata ayıklayıcıyla bağlantı.
    pub client: Client,
    /// Hata ayıklayıcının adı; hatalarda gösterilir.
    pub name: &'static str,
    /// Bağlantılara göre başlatma isteği (`launch` ya da `attach`) ve argümanları.
    launch: HashMap<u64, (String, Value)>,
    /// Aynı programın öteki bağlantıları: js-debug her süreç için ayrı bağlantı ister.
    others: Vec<Client>,
    /// Biri dururken duran öteki süreçler; sürdürünce sırayla gösterilir.
    waiting: Vec<(u64, Value)>,
    /// Yeni bağlantıların kurulacağı kapı.
    pub port: Option<u16>,
    /// Hazırlık bitince terminalde başlatılacak program.
    after: Option<debug::Start>,
    /// Java programının hata ayıklama kapısı.
    jdwp: Option<u16>,
    /// Program dururken sınıf değişti; sürdürülünce yeniden bağlanılacak.
    stale: bool,
    /// Bağlantı yenileniyor; eskisinden gelenler sayılmaz.
    moving: bool,
    /// Yeniden bağlanma denemeleri.
    tries: u8,
    /// Başlatma tarifi; Godot'ta açık düzenleyici uygun değilse yenisi denenir.
    plan: Plan,
    /// Kullanıcının açık Godot düzenleyicisi değil, yont'un açtığı kullanılıyor.
    own: bool,
    /// Durum.
    pub status: Status,
    /// Duruşun nedeni; hatada açıklaması.
    reason: String,
    /// Program bir hata yüzünden durdu.
    crashed: bool,
    /// Duran iş parçacığı.
    thread: i64,
    /// Çağrı yığını, en içteki başta.
    frames: Vec<Frame>,
    /// Seçili çağrı.
    frame: usize,
    /// Değişken ağacı.
    vars: Vec<Var>,
    /// Açık bırakılmış düğümlerin yolları; sonraki duruşta yine açılırlar.
    open: HashSet<String>,
    /// Hata ayıklayıcının kabul etmediği satırlar.
    refused: HashSet<(PathBuf, usize)>,
    /// Hata ayıklayıcının breakpoint numaraları ve ait oldukları satırlar.
    ids: HashMap<(u64, i64), (PathBuf, usize)>,
    /// Oturum bitince dönülecek panel ve kenar çubuğunun durumu.
    before: Option<(Panel, bool)>,
    /// Durdurma istendiyse zorla kapatma zamanı.
    kill_at: Option<Instant>,
    /// Programın bildirdiği çıkış kodu.
    exit: Option<u32>,
    /// İşlemcinin durumu.
    pub machine: super::asm::Machine,
}

impl Session {
    /// Seçili çağrının numarası.
    pub fn frame_id(&self) -> Option<i64> {
        self.frames.get(self.frame).map(|f| f.id)
    }

    /// Seçili çağrının kaynağı biliniyor.
    pub fn has_source(&self) -> bool {
        self.frames.get(self.frame).is_some_and(|f| f.path.is_some())
    }
}

/// Hata ayıklamanın oturumlar arasında kalan durumu.
#[derive(Default)]
pub struct DebugState {
    /// Süren oturum.
    pub session: Option<Session>,
    /// Son oturumun bittiği an.
    ended: Option<Instant>,
    /// Terminaldeki derleme bitince başlatılacak tarif.
    build: Option<Plan>,
    /// Hata ayıklayıcı inince başlatılacak tarif.
    install: Option<Plan>,
    /// Terminalde hata ayıklayıcıyı bekleyen Java programı ve kapısı.
    java: Option<(Plan, Option<u16>)>,
    /// Sıradaki çalıştırma hata ayıklayarak yapılacak.
    pub next: bool,
    /// Kapanmakta olan hata ayıklayıcılar; yont kapanırken beklenir.
    closing: Vec<std::thread::JoinHandle<()>>,
}

impl DebugState {
    /// Oturumu arka planda kapatır; süreçler beklenirken arayüz donmaz.
    fn close(&mut self, d: Session) {
        self.closing.retain(|h| !h.is_finished());
        self.closing.push(std::thread::spawn(move || drop(d)));
    }
}

impl Drop for DebugState {
    /// Başlattığımız hiçbir süreç yont'tan sonra açık kalmaz.
    fn drop(&mut self) {
        self.session = None;
        for h in self.closing.drain(..) {
            let _ = h.join();
        }
    }
}

/// Değişken düğümünün oturumlar arası adı.
fn key(vars: &[Var], path: &[usize]) -> String {
    let mut s = String::new();
    let mut v = vars;
    for i in path {
        let Some(x) = v.get(*i) else { break };
        s = format!("{s}/{}", x.name);
        v = x.inside.as_deref().unwrap_or(&[]);
    }
    s
}

/// Ağaçtaki düğüm.
fn node<'a>(vars: &'a mut [Var], path: &[usize]) -> Option<&'a mut Var> {
    let (i, rest) = path.split_first()?;
    let v = vars.get_mut(*i)?;
    if rest.is_empty() { Some(v) } else { node(v.inside.as_deref_mut()?, rest) }
}

/// Yanıttaki değişkenler.
fn read_vars(body: &Value, gdb: bool) -> Vec<Var> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let one = |v: &Value| Var {
        name: text(&v["name"]),
        value: text(&v["value"]),
        kind: text(&v["type"]),
        reference: v["variablesReference"].as_i64().unwrap_or(0),
        ..Default::default()
    };
    // Çok büyük listelerin yalnızca başı gösterilir.
    let all = body["variables"].as_array().into_iter().flatten();
    // gcc-go'nun adsız dönüş değerleri (`$ret0`) kaynakta yazmaz. Öteki dillerde bu bir değişken olabilir.
    let unnamed = |v: &Value| {
        let n = v["name"].as_str().and_then(|n| n.strip_prefix("$ret")).unwrap_or("");
        gdb && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
    };
    all.filter(|v| !unnamed(v)).take(1000).map(one).collect()
}

impl App {
    /// Hata ayıklama sürüyor.
    pub fn debugging(&self) -> bool {
        self.debug.session.is_some()
    }

    /// Program durmuş, değerleri okunabilir.
    pub fn debug_stopped(&self) -> bool {
        self.debug.session.as_ref().is_some_and(|d| d.status == Status::Stopped)
    }

    // ---- breakpoint'ler ----

    /// Satıra breakpoint koyar ya da kaldırır.
    pub fn toggle_breakpoint(&mut self, path: &Path, line: usize) {
        let set = self.breakpoints.entry(path.into()).or_default();
        if !set.remove(&line) {
            set.insert(line);
        }
        self.save_breakpoints(path);
        self.send_breakpoints(path, true);
    }

    /// Dosyanın breakpoint'lerini saklar; hiç kalmadıysa kaydını siler.
    fn save_breakpoints(&mut self, path: &Path) {
        let set = self.breakpoints.get(path).filter(|s| !s.is_empty()).cloned();
        if set.is_none() {
            self.breakpoints.remove(path);
        }
        let p = path.to_path_buf();
        self.state.update(|s| match set {
            Some(v) => {
                s.breakpoints.insert(p, v);
            }
            None => {
                s.breakpoints.remove(&p);
            }
        });
    }

    /// F9: imlecin satırı.
    pub fn breakpoint_here(&mut self) {
        if self.code_focused() {
            return self.code_breakpoint(None);
        }
        let Some(p) = self.current_path().filter(|p| debug::supports(&ext_of(p))) else {
            return self.say(
                Level::Info,
                s!("Bu dosya türünde hata ayıklanamıyor", "This file type cannot be debugged"),
            );
        };
        let Some(d) = self.current_doc() else { return };
        let line = d.d.buffer.line_col(d.d.buffer.primary().head).0;
        self.toggle_breakpoint(&p, line);
    }

    /// Satır eklenip silinince breakpoint'ler satırlarıyla birlikte kayar.
    pub fn shift_breakpoints(&mut self, path: &Path, c: crate::text::buffer::LineChange) {
        let Some(set) = self.breakpoints.get_mut(path) else { return };
        if c.added == c.removed {
            return;
        }
        *set = set
            .iter()
            .filter_map(|l| match *l {
                l if l <= c.line => Some(l),
                // Arada kalıp silinen satırların breakpoint'i gider; son satır yukarı kayar.
                l if l < c.line + c.removed && c.removed > c.added => None,
                l => Some((l + c.added).saturating_sub(c.removed)),
            })
            .collect();
    }

    /// Kaydırılmış breakpoint'leri dosya kaydedilince saklar ve hata ayıklayıcıya bildirir.
    pub fn breakpoints_saved(&mut self, path: &Path) {
        if self.breakpoints.contains_key(path) || self.state.breakpoints.contains_key(path) {
            self.save_breakpoints(path);
            self.send_breakpoints(path, true);
        }
    }

    /// Dosyanın breakpoint'lerini hata ayıklayıcıya gönderir; `all` ise bütün bağlantılara.
    fn send_breakpoints(&mut self, path: &Path, all: bool) {
        let lines: Vec<Value> = self
            .breakpoints
            .get(path)
            .into_iter()
            .flatten()
            .map(|l| json!({"line": l + 1}))
            .collect();
        let Some(d) = self.debug.session.as_mut().filter(|d| d.status != Status::Starting) else {
            return;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Kütüphane kaynağına konan breakpoint sınıfın adresiyle bildirilir.
        let library = crate::java::library_uri(path);
        let path_text = library.unwrap_or_else(|| path.to_string_lossy().into_owned());
        let args = json!({"source": {"path": path_text, "name": name}, "breakpoints": lines});
        for c in d.others.iter_mut().filter(|_| all) {
            c.ask(Ask::Breakpoints(path.into()), "setBreakpoints", args.clone());
        }
        d.client.ask(Ask::Breakpoints(path.into()), "setBreakpoints", args);
    }

    /// Hata ayıklayıcı breakpoint'i kodu olan başka bir satıra koyduysa işaret de oraya geçer.
    fn breakpoint_placed(&mut self, path: &Path, from: usize, v: &Value) {
        let Some(to) = v["line"].as_u64().map(|l| l.saturating_sub(1) as usize) else { return };
        // Kaydedilmemiş dosyada hata ayıklayıcının satır numaraları ekrandakini tutmaz.
        let dirty = self.docs.iter().any(|x| x.d.path.as_deref() == Some(path) && x.d.is_dirty());
        if to == from || dirty || v["verified"] != json!(true) {
            return;
        }
        let Some(set) = self.breakpoints.get_mut(path).filter(|s| s.contains(&from)) else {
            return;
        };
        set.remove(&from);
        set.insert(to);
        if let Some(d) = self.debug.session.as_mut() {
            for x in d.ids.values_mut().filter(|x| x.0 == path && x.1 == from) {
                x.1 = to;
            }
        }
        self.save_breakpoints(path);
    }

    /// Dosyanın kenar işaretleri, satıra göre sıralı: 0 breakpoint, 1 kabul edilmeyen breakpoint, 2
    /// durulan satır.
    pub fn debug_signs(&self, path: &Path) -> Vec<(usize, u8)> {
        let d = self.debug.session.as_ref();
        let mut v: Vec<(usize, u8)> = self
            .breakpoints
            .get(path)
            .into_iter()
            .flatten()
            .map(|l| (*l, u8::from(d.is_some_and(|d| d.refused.contains(&(path.into(), *l))))))
            .collect();
        let here = d.filter(|d| d.status == Status::Stopped).and_then(|d| d.frames.get(d.frame));
        if let Some(f) = here.filter(|f| f.path.as_deref() == Some(path)) {
            v.retain(|x| x.0 != f.line);
            v.push((f.line, 2));
            v.sort_unstable();
        }
        v
    }

    // ---- başlatma ----

    /// Ctrl+F5: hatırlanan seçimi hata ayıklayarak başlatır ya da seçtirir.
    pub fn debug_button(&mut self) {
        if self.debugging() {
            return self.debug_continue();
        }
        if self.far.link.is_some() {
            return self.say(
                Level::Info,
                s!(
                    "Bağlı klasörde hata ayıklama yok; sunucuya \"Uzakta yont çalıştır\" ile bağlan",
                    "No debugging in a mounted folder; connect with \"Run Yont there\" instead"
                ),
            );
        }
        let Some(t) = self.run_find() else { return };
        let old = self.state.debugs.get(&t.key).cloned();
        if let Some(mut s) = old.filter(|s| self.run_fits(&t, s)) {
            self.run_refresh(&mut s);
            return self.debug_ask(s);
        }
        let v: Vec<usize> = self.debug_choices(&t).collect();
        match v.as_slice() {
            [] => self.say(
                Level::Info,
                s!(
                    "Burada hata ayıklanabilecek bir program bulunamadı",
                    "Nothing here can be debugged"
                ),
            ),
            [i] => {
                self.run_target = Some(t);
                self.debug_choice(*i);
            }
            _ => {
                let file = self.current_path();
                let items = v
                    .iter()
                    .map(|i| {
                        let l = crate::run::label(&t.choices[*i], file.as_deref());
                        Item::new(l, "", Act::DebugChoice(*i))
                    })
                    .collect();
                self.run_target = Some(t);
                let mut p = Picker::list(s!("Hata ayıkla", "Debug"), items);
                p.kind = List::List;
                self.overlay = Some(Overlay::Pick(p));
            }
        }
    }

    /// Seçeneklerden hata ayıklanabilenlerin sıraları.
    pub fn debug_choices<'a>(
        &self,
        t: &'a crate::run::Target,
    ) -> impl Iterator<Item = usize> + use<'a> {
        let file = self.current_path();
        let here = self.far.link.is_none();
        t.choices.iter().enumerate().filter(move |_| here).filter_map(move |(i, c)| {
            debug::plan(&c.cmd, &c.tool, c.program.as_deref(), &c.dir, file.as_deref()).map(|_| i)
        })
    }

    /// Listeden seçileni hatırlar ve hata ayıklayarak başlatır.
    pub fn debug_choice(&mut self, i: usize) {
        let Some(t) = &self.run_target else { return };
        let Some(c) = t.choices.get(i).cloned() else { return };
        let key = t.key.clone();
        let s = Saved { cmd: c.cmd, tool: c.tool, program: c.program, dir: c.dir };
        let v = s.clone();
        self.state.update(|x| {
            x.debugs.insert(key, v);
        });
        self.debug_ask(s);
    }

    /// Kaydedilmemiş dosyaları sorup başlatır.
    fn debug_ask(&mut self, s: Saved) {
        self.run_ask(s, true);
    }

    /// Seçimi tarife çevirir ve dile göre hazırlığını yapar.
    pub fn debug_begin(&mut self, s: &Saved) {
        self.debug.next = false;
        let file = self.current_path();
        let plan = debug::plan(&s.cmd, &s.tool, s.program.as_deref(), &s.dir, file.as_deref());
        let Some(plan) = plan else {
            return self.say(
                Level::Bad,
                s!("Bu komut hata ayıklanamıyor", "This command cannot be debugged"),
            );
        };
        self.debug_start(plan);
    }

    /// Tarifi uygular: gerekirse derler, bağdaştırıcıyı bulur, oturumu açar.
    fn debug_start(&mut self, plan: Plan) {
        self.debug_close();
        if let Some(p) = debug::missing(&plan, &Env::system()) {
            return self.debug_ask_install(plan, Some(p));
        }
        match plan.kind.clone() {
            Kind::Python { exe, .. } => {
                let p = plan.clone();
                self.job(
                    move || debug::debugpy(&exe).and_then(|a| debug::python(&p, &a)),
                    move |a, l| match l {
                        Some(l) => a.debug_open(plan, l, false),
                        None => a.debug_ask_install(plan, None),
                    },
                );
            }
            Kind::Native { build, .. } => {
                let dir = plan.dir.clone();
                self.run_start(&build, &dir);
                self.debug.build = self.running.is_some().then_some(plan);
            }
            Kind::Asm { build, .. } => {
                if let Some(e) = crate::asm::missing(&build, &Env::system()) {
                    return self.tool_missing(&e, None);
                }
                let dir = plan.dir.clone();
                self.run_start(&build, &dir);
                self.debug.build = self.running.is_some().then_some(plan);
            }
            Kind::Dotnet { exe, target, .. } => {
                let dir = plan.dir.clone();
                self.run_start(&debug::dotnet_build(&exe, &target), &dir);
                self.debug.build = self.running.is_some().then_some(plan);
            }
            Kind::Java { .. } => self.java_start(plan),
            Kind::Ruby { .. } => {
                let p = plan.clone();
                match debug::ruby(&p) {
                    // Program hata ayıklayıcıyı kendi içinde açar; yont ona bağlanır.
                    Ok((start, l)) => match self.debug_program(&start, &plan.dir) {
                        Ok(()) => self.debug_open(plan, l, false),
                        Err(e) => self.say(Level::Bad, e),
                    },
                    Err(e) => self.say(Level::Bad, e),
                }
            }
            Kind::Php { .. } => {
                let (p, tool) = (plan.clone(), crate::fetch::PHP_DEBUG.installed());
                self.job(
                    move || debug::php(&p, tool, &Env::system()),
                    move |a, r| match r {
                        Ok((start, l)) => {
                            a.debug_open(plan, l, false);
                            if let Some(d) = a.debug.session.as_mut() {
                                d.after = Some(start);
                            }
                        }
                        Err(e) => a.say(Level::Bad, e),
                    },
                );
            }
            Kind::Js { .. } => match debug::js(&plan, &Env::system()) {
                Ok(l) => self.debug_open(plan, l, false),
                Err(e) => self.say(Level::Bad, e),
            },
            Kind::Godot { .. } => {
                // Açık düzenleyici varsa o kullanılır: iki düzenleyici aynı projeye yazmasın.
                let port = crate::godot::DAP_PORT;
                let open = crate::godot::listening(port);
                let near = if open { Some(port) } else { self.godot_dap(&plan) };
                if let Some(l) = debug::godot(&plan, near) {
                    self.debug_open(plan, l, !open);
                }
            }
        }
    }

    /// Derleme bitti: başarılıysa programı bulup başlatır.
    pub fn debug_built(&mut self, code: u32) {
        let Some(plan) = self.debug.build.take().filter(|_| code == 0) else { return };
        match plan.kind.clone() {
            Kind::Asm { arch, .. } => {
                let program = crate::asm::output(&arch);
                return self.debug_asm(plan, &arch, program, true);
            }
            Kind::Native { find: find @ debug::Find::Made(..), .. } => {
                let dir = plan.dir.clone();
                return self
                    .job(move || debug::locate(&find, &dir), move |a, p| a.debug_found(plan, p));
            }
            _ => {}
        }
        // Programın yazacağı terminal önceden açılır; hata ayıklayıcı ona yönlendirir.
        let tty = self.debug_console(&plan.dir);
        let p = plan.clone();
        let net = debug::netcoredbg(&Env::system());
        self.job(
            move || {
                let Kind::Native { find, .. } = &p.kind else {
                    return debug::dotnet(&p, net, tty.as_deref());
                };
                let program = debug::locate(find, &p.dir).ok_or_else(|| {
                    s!("derlenen program bulunamadı", "the built program was not found").to_string()
                })?;
                debug::native(&p, &program, tty.as_deref(), &Env::system())
            },
            move |a, r| match r {
                Ok(l) => a.debug_open(plan, l, false),
                Err(e) => {
                    a.console_end(1);
                    a.say(Level::Bad, e);
                }
            },
        );
    }

    /// Makefile'ın çıkardığı program bulundu. İşlemcisi başlığından okunur; başka işlemcininki öykünülür.
    fn debug_found(&mut self, plan: Plan, p: Option<PathBuf>) {
        let Some(p) = p else {
            let e = s!("derlenen program bulunamadı", "the built program was not found");
            return self.say(Level::Bad, e);
        };
        let ext = self.current_path().map(|p| ext_of(&p)).unwrap_or_default();
        let raw = crate::asm::is_asm(&ext);
        // Tabloda olmayan işlemciyi gdb'nin kendisi dener.
        let id = crate::asm::of_program(&p).map_or("x86-64", |a| a.id.as_str());
        self.debug_asm(plan, id, p, raw);
    }

    /// Derlenmiş programı doğrudan gdb ile başlatır; başka işlemcininki öykünücüde, yont'un terminalinde açılır.
    fn debug_asm(&mut self, plan: Plan, id: &str, program: PathBuf, raw: bool) {
        let Some(a) = crate::asm::by_id(id) else { return };
        // Hiç breakpoint yoksa program ilk komutunda bekler; kaynak satırı olmayan FASM da böyle gezilir.
        let hold = raw && !self.current_path().is_some_and(|p| self.breakpoints.contains_key(&p));
        let bits = a.bits.max(32);
        let (mut tty, mut socket) = (None, None);
        if a.native() && a.board.is_empty() {
            tty = self.debug_console(&plan.dir);
        } else {
            let s = debug::gdb_socket();
            let cmd = a.runner(&program, Some(&s));
            let run = format!("exec {cmd}");
            if let Some(e) = crate::asm::missing(&cmd, &Env::system()) {
                return self.tool_missing(&e, None);
            }
            let open = |a: &mut App| {
                a.debug_terminal(crate::terminal::sh(), &["-c", &run], &plan.dir, &[])
            };
            if let Err(e) = open(self) {
                return self.say(Level::Bad, e);
            }
            socket = Some(s);
        }
        let p = plan.clone();
        let far = socket.is_some();
        self.job(
            move || {
                let (tty, socket) = (tty.as_deref(), socket.as_deref());
                debug::asm(&p, &program, tty, socket, hold, &Env::system())
            },
            move |a, r| match r {
                Ok(l) => {
                    a.debug_open(plan, l, false);
                    if let Some(d) = a.debug.session.as_mut() {
                        let m = &mut d.machine;
                        (m.raw, m.enter, m.hold, m.remote) = (raw, far, hold, far);
                        m.bits = bits;
                    }
                }
                Err(e) => {
                    a.console_end(1);
                    a.say(Level::Bad, e);
                }
            },
        );
    }

    /// Hata ayıklayıcı yoksa indirmeyi sorar. `p` verilmezse `debugpy`'dir.
    fn debug_ask_install(&mut self, plan: Plan, p: Option<crate::fetch::Package>) {
        self.debug.install = Some(plan);
        let text = p.map(|p| {
            let name = p.title;
            let size = format!("{:.1}", p.total() as f64 / 1e6);
            let site = p.site();
            let text = f!(
                "Hata ayıklayıcı kurulu değil: {name}.\nİndirilsin mi ({site}, {size} MB)? yont'un önbelleğine kurulur,\nprojen değişmez.",
                "The debugger is not installed: {name}.\nDownload it from {site} ({size} MB)? It goes into Yont's cache;\nyour project stays as it is.";
                name, site, size
            );
            if !p.compiles() {
                return text;
            }
            let more = s!(
                "Kurulurken paketin C kodu derlenir; bunun için paketin kendi betiği çalışır.",
                "Installing it compiles C code, which runs the package's own build script."
            );
            format!("{text}\n{more}")
        });
        self.confirm(
            text.unwrap_or_else(|| s!(
                "Python hata ayıklayıcısı (debugpy, Microsoft) kurulu değil.\nPyPI'dan indirilsin mi? yont'un önbelleğine kurulur,\nprojen ve ortamın değişmez.",
                "The Python debugger (debugpy, Microsoft) is not installed.\nDownload it from PyPI? It goes into Yont's cache;\nyour project and environment stay as they are."
            ).into()),
            vec![
                (s!("İndir", "Download"), Act::DebugInstall),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Hata ayıklayıcıyı indirir, sonra bekleyen oturumu başlatır.
    pub fn debug_install(&mut self) {
        let Some(plan) = self.debug.install.take() else { return };
        let env = Env::system();
        let p = debug::missing(&plan, &env);
        let name = p.map_or("debugpy", |p| p.title);
        self.say(Level::Info, f!("{name} indiriliyor…", "Downloading {name}…"; name));
        let dir = p.map(|p| p.dir()).unwrap_or_default();
        let kind = plan.kind.clone();
        self.job(
            move || match (p, kind) {
                (Some(p), _) => p.install(&dir, &env),
                (None, Kind::Python { exe, .. }) => debug::install_debugpy(&exe, &env),
                _ => Ok(()),
            },
            move |a, r| match r {
                Ok(()) => a.debug_start(plan),
                Err(e) => a.say(Level::Bad, debug::failed(name, &e)),
            },
        );
    }

    /// Çıktının yazılacağı, içinde program olmayan terminal sekmesi; terminalin aygıt yolunu döndürür.
    fn debug_console(&mut self, dir: &Path) -> Option<PathBuf> {
        let idle: (&str, &[&str]) = if cfg!(windows) {
            ("cmd.exe", &["/C", "timeout /t -1 /nobreak >nul"])
        } else {
            (crate::terminal::sh(), &["-c", "trap '' INT; while :; do sleep 3600; done"])
        };
        self.debug_terminal(idle.0, idle.1, dir, &[]).ok()?;
        if let Some(r) = &mut self.running {
            r.idle = true;
        }
        self.terms.last().and_then(Terminal::tty)
    }

    /// Hata ayıklanan programın terminal sekmesini açar.
    fn debug_terminal(
        &mut self,
        program: &str,
        args: &[&str],
        dir: &Path,
        env: &[(String, OsString)],
    ) -> Result<(), String> {
        let title = format!("● {}", super::shell::name(dir));
        self.run_spawn(program, args, dir, env, title)?;
        if let Some(r) = &mut self.running {
            r.debug = true;
        }
        Ok(())
    }

    /// Java programını hata ayıklayıcıyı bekleyecek biçimde terminalde açar.
    fn java_start(&mut self, plan: Plan) {
        if let Some(why) = crate::java::unfit() {
            return self.say(Level::Bad, why);
        }
        self.lsp_reopen();
        if self.java_client(&plan.dir).is_none() {
            // Klasöre güven sorusu açılmış olabilir; yanıtlanınca yeniden denenir.
            if self.overlay.is_none() {
                let m = s!(
                    "Önce projeden bir Java dosyası aç; hata ayıklama tamamlama sunucusuyla çalışır",
                    "Open a Java file from the project first; debugging uses the completion server"
                );
                self.say(Level::Info, m);
            }
            return;
        }
        if let Kind::Java { args, gradle: true, .. } = &plan.kind {
            self.mixin_warn(&plan.dir, &args.join(" "));
        }
        // Yardımcı ilk kullanımda derlenir.
        let dir = plan.dir.clone();
        let make = move || crate::hotswap::prepare(&crate::java::tools(&dir).ok_or("JDK")?);
        self.job(make, move |a, swap| {
            let swap = swap.ok();
            let start = debug::java(&plan, swap.as_ref());
            match start.and_then(|s| a.debug_program(&s, &plan.dir)) {
                Ok(()) => {
                    a.hot_begin(swap);
                    a.debug.java = Some((plan, None));
                }
                Err(e) => a.say(Level::Bad, e),
            }
        });
    }

    /// Sınıf değişti: hata ayıklayıcı eski satırları hatırladığı için programa yeniden bağlanılır.
    /// Program duruyorsa sürdürülmesi beklenir; bağlantı kopunca program kendiliğinden sürer.
    pub fn java_changed(&mut self) {
        let Some(d) = self.debug.session.as_mut().filter(|d| d.jdwp.is_some()) else { return };
        match d.status {
            Status::Stopped => d.stale = true,
            Status::Running => self.java_reattach(),
            Status::Starting => {}
        }
    }

    /// Oturumu kapatmadan hata ayıklayıcının bağlantısını yeniler.
    fn java_reattach(&mut self) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let Some(port) = d.jdwp else { return };
        if !d.moving {
            d.client.ask(Ask::Other, "disconnect", json!({"terminateDebuggee": false}));
        }
        (d.moving, d.stale, d.status) = (true, false, Status::Starting);
        d.frames.clear();
        d.vars.clear();
        self.debug.java = Some((d.plan.clone(), Some(port)));
        let dir = d.plan.dir.clone();
        // Program, bağlantı kopunca kısa süre sonra yeniden dinlemeye başlar.
        self.job(
            || std::thread::sleep(Duration::from_millis(150)),
            move |a, ()| {
                if let Some(c) = a.java_client(&dir) {
                    c.debug_port();
                }
            },
        );
    }

    /// Kütüphane kaynağı geldi: durulan satır o dosyada işaretlenir.
    pub fn debug_library(&mut self, path: &Path) {
        let uri = crate::java::library_uri(path);
        let Some(d) = self.debug.session.as_mut().filter(|_| uri.is_some()) else { return };
        for f in d.frames.iter_mut().filter(|f| f.library == uri) {
            f.path = Some(path.to_path_buf());
        }
    }

    /// Projenin Java sunucusu.
    fn java_client(&mut self, dir: &Path) -> Option<&mut crate::lsp::Client> {
        let ours = |c: &&mut crate::lsp::Client| {
            c.name == "jdtls" && (dir.starts_with(&c.root) || c.root.starts_with(dir))
        };
        self.lsp.values_mut().find(ours)
    }

    /// Java projesi içe aktarıldı.
    pub fn java_loaded(&mut self) {
        self.java_tick();
    }

    /// Program kapısını yazınca ve sunucu hazır olunca hata ayıklayıcıyı ister.
    pub fn java_tick(&mut self) {
        let Some((plan, None)) = &self.debug.java else { return };
        let dir = plan.dir.clone();
        let Some(r) = self.running.as_ref().filter(|r| r.debug) else { return };
        let term = self.terms.iter().find(|t| t.id == r.term);
        let port = term.and_then(|t| debug::java_port(&t.screen().contents()));
        let Some(port) = port else { return };
        let Some(c) = self.java_client(&dir).filter(|c| c.loaded) else { return };
        c.debug_port();
        if let Some(j) = &mut self.debug.java {
            j.1 = Some(port);
        }
    }

    /// Hata ayıklayıcının kapısı geldi; bekleyen programa bağlanılır.
    pub fn java_attach(&mut self, adapter: Option<u16>) {
        let Some((plan, Some(port))) = self.debug.java.take() else { return };
        match adapter {
            Some(a) => {
                let l = debug::java_attach(&plan, a, port);
                let id = self.id();
                let moving = self.debug.session.as_mut().filter(|d| d.moving);
                let Some(d) = moving else {
                    self.debug_open(plan, l, false);
                    if let Some(d) = self.debug.session.as_mut() {
                        d.jdwp = Some(port);
                    }
                    return;
                };
                if let Ok(mut c) = Client::start(id, &l.adapter, self.tx.clone()) {
                    c.ask(Ask::Init, "initialize", debug::hello(l.name));
                    d.launch = HashMap::from([(id, ("attach".to_string(), l.args))]);
                    (d.client, d.moving) = (c, false);
                }
            }
            None => self.say(Level::Bad, debug::failed("java-debug", "")),
        }
    }

    /// Tamamlama için bu projede açılmış penceresiz Godot'un hata ayıklama kapısı.
    fn godot_dap(&self, plan: &Plan) -> Option<u16> {
        let Kind::Godot { exe } = &plan.kind else { return None };
        let same = |c: &&crate::lsp::Client| {
            c.ready && c.root == plan.dir && c.cmd.first().is_some_and(|p| Path::new(p) == exe)
        };
        let link = self.lsp.values().find(same)?.link?;
        (!link.shared).then_some(link.dap)
    }

    /// Hata ayıklanacak programı terminalde başlatır.
    fn debug_program(&mut self, start: &debug::Start, dir: &Path) -> Result<(), String> {
        let args: Vec<&str> = start.1.iter().map(String::as_str).collect();
        self.debug_terminal(&start.0, &args, dir, &start.2)
    }

    /// Bağlantıyı kurar ve tanışma isteğini gönderir.
    fn debug_open(&mut self, plan: Plan, l: Launch, own: bool) {
        // Python kendi terminalini ister, derlenmiş programınki açıktır; Godot'un çıktısına yer açılır.
        if matches!(plan.kind, Kind::Godot { .. }) {
            self.debug_console(&plan.dir);
        }
        let id = self.id();
        let mut client = match Client::start(id, &l.adapter, self.tx.clone()) {
            Ok(c) => c,
            Err(e) => {
                self.console_end(1);
                return self.say(Level::Bad, debug::failed(l.name, &e));
            }
        };
        client.ask(Ask::Init, "initialize", debug::hello(l.name));
        let how = if l.attach { "attach" } else { "launch" };
        self.debug.session = Some(Session {
            client,
            name: l.name,
            launch: HashMap::from([(id, (how.to_string(), l.args))]),
            others: Vec::new(),
            waiting: Vec::new(),
            port: l.adapter.port,
            after: None,
            jdwp: None,
            stale: false,
            moving: false,
            tries: 0,
            plan,
            own,
            status: Status::Starting,
            reason: String::new(),
            crashed: false,
            thread: 1,
            frames: Vec::new(),
            frame: 0,
            vars: Vec::new(),
            open: HashSet::new(),
            refused: HashSet::new(),
            ids: HashMap::new(),
            before: None,
            kill_at: None,
            exit: None,
            machine: Default::default(),
        });
    }

    // ---- mesajlar ----

    /// Hata ayıklayıcıdan gelen mesajı işler.
    pub fn dap_msg(&mut self, id: u64, m: Option<Value>) {
        let Some(d) = self.debug.session.as_mut() else { return };
        if d.client.id != id {
            return self.dap_other(id, m);
        }
        if d.moving {
            return;
        }
        let Some(m) = m else {
            // Ötekilerden biri sürüyorsa oturum onunla devam eder.
            if !d.others.is_empty() && d.kill_at.is_none() {
                return self.debug_leave();
            }
            // Ruby bağlantıyı programdan önce kapatır; çıkış kodu terminalden gelene kadar beklenir.
            if matches!(d.name, "rdbg" | "java-debug") && d.status != Status::Starting {
                d.kill_at.get_or_insert(Instant::now() + Duration::from_secs(5));
                return;
            }
            // Beklenmedik kopma: neden biliniyorsa söylenir.
            let (name, why) = (d.name, d.client.failure());
            let early = d.status == Status::Starting && d.kill_at.is_none();
            self.debug_end(1);
            if early {
                self.say(Level::Bad, debug::failed(name, &why));
            }
            return;
        };
        match d.client.handle(&m) {
            Some(Event::Reply(a, r)) => self.dap_reply(a, r),
            Some(Event::Event(n, b)) => self.dap_event(&n, &b),
            Some(Event::Request(seq, c, args)) => {
                let r = self.dap_request(&c, &args);
                if let Some(d) = &mut self.debug.session {
                    d.client.answer(seq, &c, r);
                }
            }
            None => {}
        }
    }

    /// Oturumun arkadaki bağlantılarından birinin mesajı.
    fn dap_other(&mut self, id: u64, m: Option<Value>) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let Some(i) = d.others.iter().position(|c| c.id == id) else { return };
        let Some(m) = m else {
            d.others.remove(i);
            return;
        };
        let name = m["event"].as_str().unwrap_or("");
        let front = match name {
            // Biri zaten durmuşsa yenisi sırasını bekler.
            "stopped" if d.status == Status::Stopped => {
                d.waiting.push((id, m["body"].clone()));
                return;
            }
            // Yeni süreç programın kendisidir; duraklatma ona gider.
            "stopped" | "initialized" => d.status != Status::Stopped,
            "continued" | "thread" | "exited" => return,
            "terminated" => {
                // Bağlantı kapanmadan süreç de kapanmaz.
                d.others.remove(i);
                d.waiting.retain(|w| w.0 != id);
                return;
            }
            _ => false,
        };
        // Mesaj işlenirken gönderen öne geçer; durmadıysa eski bağlantı geri gelir.
        std::mem::swap(&mut d.client, &mut d.others[i]);
        let status = d.status;
        self.dap_msg(id, Some(m));
        let Some(d) = self.debug.session.as_mut().filter(|_| !front) else { return };
        if status != Status::Starting {
            d.status = status;
            if let Some(o) = d.others.get_mut(i) {
                std::mem::swap(&mut d.client, o);
            }
        }
    }

    /// Öndeki bağlantı bitti; oturum kalanlardan biriyle sürer.
    fn debug_leave(&mut self) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let Some(next) = d.others.pop() else { return };
        let old = std::mem::replace(&mut d.client, next);
        d.waiting.retain(|w| w.0 != old.id);
        d.status = Status::Running;
        d.frames.clear();
        d.vars.clear();
        drop(old);
        self.debug_next_stop();
    }

    /// Sırada bekleyen duruş varsa onu gösterir.
    fn debug_next_stop(&mut self) {
        let Some(d) = self.debug.session.as_mut().filter(|d| !d.waiting.is_empty()) else { return };
        let (id, body) = d.waiting.remove(0);
        if let Some(i) = d.others.iter().position(|c| c.id == id) {
            std::mem::swap(&mut d.client, &mut d.others[i]);
        }
        self.dap_event("stopped", &body);
    }

    /// js-debug yeni bir süreç buldu: aynı kapıya onun için ikinci bir bağlantı açılır.
    fn dap_child(&mut self, a: &Value) -> Result<Value, String> {
        let id = self.id();
        let tx = self.tx.clone();
        let Some(d) = self.debug.session.as_mut() else { return Err("closed".into()) };
        let adapter = crate::dap::Adapter { port: d.port, ..Default::default() };
        let mut c = Client::start(id, &adapter, tx)?;
        c.ask(Ask::Init, "initialize", debug::hello(d.name));
        let how = a["request"].as_str().unwrap_or("launch").to_string();
        d.launch.insert(id, (how, a["configuration"].clone()));
        d.others.push(c);
        Ok(json!({}))
    }

    /// Hata ayıklayıcının istediği iş: programı bizim terminalimizde başlatmak ya da yeni bağlantı açmak.
    fn dap_request(&mut self, command: &str, a: &Value) -> Result<Value, String> {
        if command == "startDebugging" {
            return self.dap_child(a);
        }
        if command != "runInTerminal" {
            return Err("unsupported".into());
        }
        let list = a["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let list: Vec<&str> = list.collect();
        let Some((program, args)) = list.split_first() else { return Err("args".into()) };
        let env: Vec<(String, OsString)> = a["env"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into())))
            .collect();
        let dir = a["cwd"].as_str().filter(|d| !d.is_empty()).map_or(self.root.clone(), Into::into);
        self.debug_terminal(program, args, &dir, &env)?;
        Ok(json!({}))
    }

    /// Yanıtları oturuma işler.
    fn dap_reply(&mut self, a: Ask, r: Result<Value, String>) {
        let Some(d) = self.debug.session.as_mut() else { return };
        match (a, r) {
            (Ask::Init, Ok(_)) => {
                if let Some((how, args)) = d.launch.get(&d.client.id).cloned() {
                    d.client.ask(Ask::Launch, &how, args);
                }
            }
            (Ask::Launch, Err(e)) => {
                // Açık Godot düzenleyicisi başka bir projedeyse kendi düzenleyicimiz açılır.
                if matches!(d.plan.kind, Kind::Godot { .. }) && !d.own {
                    let plan = d.plan.clone();
                    self.debug_close();
                    let near = self.godot_dap(&plan);
                    if let Some(l) = debug::godot(&plan, near) {
                        self.debug_open(plan, l, true);
                    }
                    return;
                }
                // Yeniden bağlanırken program daha dinlemeye başlamamış olabilir.
                if d.jdwp.is_some() && d.tries < 20 {
                    d.tries += 1;
                    d.moving = true;
                    return self.java_reattach();
                }
                let name = d.name;
                self.debug_end(1);
                self.say(Level::Bad, debug::failed(name, &e));
            }
            (Ask::Init, Err(e)) => {
                let name = d.name;
                self.debug_end(1);
                self.say(Level::Bad, debug::failed(name, &e));
            }
            (Ask::Breakpoints(p), Ok(b)) => {
                d.refused.retain(|(x, _)| *x != p);
                let lines: Vec<usize> =
                    self.breakpoints.get(&p).into_iter().flatten().copied().collect();
                // Henüz yüklenmemiş kodun breakpoint'i "bekliyor" gelir; o reddedilmiş sayılmaz.
                let bad = |v: &Value| {
                    let text = v["message"].as_str().unwrap_or("");
                    let later = text.contains("pending") || text.contains("provisional");
                    v["verified"] == json!(false) && v["reason"] != json!("pending") && !later
                };
                let all = b["breakpoints"].as_array().into_iter().flatten();
                let no = lines
                    .iter()
                    .copied()
                    .zip(all)
                    .filter(|(_, v)| bad(v))
                    .map(|(l, _)| (p.clone(), l));
                d.refused.extend(no);
                let mut moved = Vec::new();
                for (l, v) in lines.iter().zip(b["breakpoints"].as_array().into_iter().flatten()) {
                    if let Some(id) = v["id"].as_i64() {
                        d.ids.insert((d.client.id, id), (p.clone(), *l));
                    }
                    moved.push((v.clone(), *l));
                }
                for (v, l) in moved {
                    self.breakpoint_placed(&p, l, &v);
                }
            }
            (Ask::Configured, _) => {
                let Some(start) = d.after.take() else { return };
                let dir = d.plan.dir.clone();
                if let Err(e) = self.debug_program(&start, &dir) {
                    self.debug_end(1);
                    self.say(Level::Bad, e);
                }
            }
            // Örneğin en dıştaki fonksiyonun dışına çıkılamaz; program olduğu yerde duruyordur.
            (Ask::Step, Err(e)) => {
                d.status = Status::Stopped;
                self.say(Level::Info, e);
            }
            (Ask::Regs, Ok(b)) => self.machine_regs(&b),
            (Ask::Stack2, r) => self.machine_stack(r.ok().as_ref()),
            (Ask::Symbol, r) => self.machine_symbol(r.ok().as_ref()),
            (Ask::Code, Ok(b)) => self.machine_code(&b),
            (Ask::Memory, Ok(b)) => self.memory_show(&b),
            (Ask::Memory, Err(e)) => self.say(Level::Bad, e),
            (Ask::Why, Ok(b)) => {
                let text = b["description"].as_str().or_else(|| b["exceptionId"].as_str());
                if let Some(t) = text.filter(|t| !t.is_empty() && d.crashed) {
                    d.reason = t.lines().next().unwrap_or(t).to_string();
                }
            }
            (Ask::Stack, Ok(b)) => self.debug_frames(&b),
            (Ask::Scopes, Ok(b)) => {
                let text = |v: &Value| v.as_str().unwrap_or("").to_string();
                let all = b["scopes"].as_array().into_iter().flatten();
                // gdb'nin yüzlerce satırlık yazmaç grubu yerine kendi bölümümüz gösterilir.
                let gdb = d.name == "gdb";
                d.vars = all
                    .filter(|v| !gdb || v["name"] != json!("Registers"))
                    .map(|v| {
                        let hint = text(&v["presentationHint"]);
                        let name = text(&v["name"]);
                        // İşlemci yazmaçları ve genel adlar istenince okunur.
                        let first = matches!(hint.as_str(), "locals" | "arguments" | "members")
                            || matches!(
                                name.as_str(),
                                "Locals" | "Local" | "Arguments" | "Local variables"
                            );
                        let open = d.open.contains(&format!("/{name}")) || first;
                        let reference = v["variablesReference"].as_i64().unwrap_or(0);
                        Var { name, reference, open, ..Default::default() }
                    })
                    .collect();
                let open: Vec<usize> = (0..d.vars.len()).filter(|i| d.vars[*i].open).collect();
                for i in open {
                    self.debug_load(vec![i], 0);
                }
            }
            (Ask::Vars(path, _), Ok(b)) => {
                let mut inside = read_vars(&b, d.name == "gdb");
                let base = key(&d.vars, &path);
                for v in &mut inside {
                    v.open = v.reference > 0 && d.open.contains(&format!("{base}/{}", v.name));
                }
                let again: Vec<usize> = (0..inside.len()).filter(|i| inside[*i].open).collect();
                if let Some(n) = node(&mut d.vars, &path) {
                    n.inside = Some(inside);
                }
                for i in again {
                    self.debug_load([&path[..], &[i]].concat(), 0);
                }
            }
            // Godot değişkenleri duruştan biraz sonra hazır eder.
            (Ask::Vars(path, n), Err(_)) if n < 20 => {
                let id = d.client.id;
                self.job(
                    || std::thread::sleep(Duration::from_millis(60)),
                    move |a, ()| {
                        if a.debug.session.as_ref().is_some_and(|d| d.client.id == id) {
                            a.debug_load(path, n + 1);
                        }
                    },
                );
            }
            (Ask::Eval(word), Ok(b)) => {
                let kind = b["type"].as_str().filter(|t| !t.is_empty());
                let head = kind.map_or(word.clone(), |k| format!("{word}: {k}"));
                let value = b["result"].as_str().unwrap_or("").to_string();
                let lines = value.lines().take(20).map(String::from);
                self.hover = Some(std::iter::once(head).chain(lines).collect());
            }
            (Ask::Eval(word), Err(_)) => self.say(
                Level::Info,
                f!("{word} burada bir değer değil", "{word} has no value here"; word),
            ),
            _ => {}
        }
    }

    /// Olayları oturuma işler.
    fn dap_event(&mut self, name: &str, b: &Value) {
        let Some(d) = self.debug.session.as_mut() else { return };
        match name {
            "initialized" => {
                d.status = Status::Running;
                // Varsayılan olarak açık gelen hata süzgeçleri: yakalanmayan hatada dur.
                let on: Vec<Value> = d.client.caps["exceptionBreakpointFilters"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|f| match d.name {
                        "js-debug" => f["filter"] == json!("uncaught"),
                        "netcoredbg" => f["filter"] == json!("user-unhandled"),
                        _ => f["default"] == json!(true),
                    })
                    .map(|f| f["filter"].clone())
                    .collect();
                let filters = !d.client.caps["exceptionBreakpointFilters"].is_null();
                for p in self.breakpoints.keys().cloned().collect::<Vec<_>>() {
                    if p.is_file() {
                        self.send_breakpoints(&p, false);
                    }
                }
                let Some(d) = self.debug.session.as_mut() else { return };
                if filters {
                    let args = json!({"filters": on});
                    d.client.ask(Ask::Other, "setExceptionBreakpoints", args);
                }
                if d.client.can("supportsConfigurationDoneRequest") {
                    d.client.ask(Ask::Configured, "configurationDone", json!({}));
                }
            }
            "stopped" => {
                let text = |k: &str| b[k].as_str().unwrap_or("").to_string();
                d.status = Status::Stopped;
                d.thread = b["threadId"].as_i64().unwrap_or(d.thread);
                d.crashed = matches!(text("reason").as_str(), "exception" | "signal");
                // Python hatanın türünü `text`, açıklamasını `description` ile verir.
                let mut why: Vec<String> = [text("text"), text("description")].into();
                why.retain(|t| !t.is_empty());
                why.dedup();
                d.reason = if why.is_empty() { text("reason") } else { why.join(": ") };
                let args = json!({"threadId": d.thread, "startFrame": 0, "levels": 100});
                d.client.ask(Ask::Stack, "stackTrace", args);
                if d.crashed && matches!(d.name, "js-debug" | "netcoredbg" | "php-debug") {
                    d.client.ask(Ask::Why, "exceptionInfo", json!({"threadId": d.thread}));
                }
            }
            "continued" => {
                d.status = Status::Running;
                d.frames.clear();
                d.vars.clear();
            }
            "output" => {
                let t = b["output"].as_str().unwrap_or("");
                // Python ve gdb'de program kendi terminaline yazar; gelen yalnızca iç mesajlardır.
                if d.name == "godot" && b["category"].as_str() != Some("telemetry") {
                    let t = t.replace("\r\n", "\n").replace('\n', "\r\n");
                    let term = self.running.as_ref().map(|r| r.term);
                    if let Some(x) = self.terms.iter_mut().find(|x| Some(x.id) == term) {
                        x.note(&t);
                    }
                }
            }
            "breakpoint" if b["reason"] == json!("changed") => {
                let v = &b["breakpoint"];
                if let Some((p, l)) =
                    v["id"].as_i64().and_then(|i| d.ids.get(&(d.client.id, i))).cloned()
                {
                    if v["verified"] == json!(true) {
                        d.refused.remove(&(p.clone(), l));
                    }
                    self.breakpoint_placed(&p, l, v);
                }
            }
            "exited" => {
                d.exit = Some(b["exitCode"].as_i64().unwrap_or(0) as u32);
            }
            // Son çıktı terminale ayrı yoldan, bitiş haberinden sonra ulaşabilir; kısa süre beklenir.
            // Tek süreç bitti; program terminaldeki ilk süreçle birlikte biter.
            "terminated" if d.name == "js-debug" && !d.others.is_empty() => self.debug_leave(),
            // Program terminalde kapanıyordur; gerçek çıkış kodu terminalden gelir.
            "terminated" if matches!(d.name, "rdbg" | "java-debug") => {
                d.kill_at = Some(Instant::now() + Duration::from_secs(5));
            }
            "terminated" => {
                d.exit.get_or_insert(0);
                let ms = if d.name == "godot" { 400 } else { 150 };
                d.kill_at = Some(Instant::now() + Duration::from_millis(ms));
            }
            _ => {}
        }
    }

    /// Çağrı yığınını okur ve kaynağı olan en içteki çağrıyı seçer.
    fn debug_frames(&mut self, b: &Value) {
        let Some(d) = self.debug.session.as_mut() else { return };
        d.frames = b["stackFrames"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| Frame {
                id: f["id"].as_i64().unwrap_or(0),
                name: f["name"].as_str().unwrap_or("?").to_string(),
                path: f["source"]["path"].as_str().map(PathBuf::from).filter(|p| p.is_file()),
                library: f["source"]["path"]
                    .as_str()
                    .filter(|p| p.starts_with("jdt:"))
                    .map(str::to_string),
                line: (f["line"].as_u64().unwrap_or(1).max(1) - 1) as usize,
                pc: f["instructionPointerReference"].as_str().unwrap_or("").to_string(),
            })
            .collect();
        // Kaynağı daha önce açılmış kütüphane sınıfları dosyasıyla gösterilir.
        for f in d.frames.iter_mut().filter(|f| f.path.is_none()) {
            let p = f.library.as_deref().and_then(crate::java::library_path);
            f.path = p.filter(|p| p.is_file());
        }
        let first = d.frames.iter().position(|f| f.path.is_some() || f.library.is_some());
        let first = first.unwrap_or(0);
        // Öykünücü ilk komutta bekler. Orada breakpoint yoksa program kendiliğinden sürdürülür.
        if std::mem::take(&mut d.machine.enter) && !d.machine.hold {
            let at = d.frames.first().and_then(|f| Some((f.path.clone()?, f.line)));
            let on =
                |(p, l): (PathBuf, usize)| self.breakpoints.get(&p).is_some_and(|s| s.contains(&l));
            if !at.is_some_and(on) {
                return self.debug_step("continue");
            }
        }
        let Some(d) = self.debug.session.as_mut() else { return };
        // İlk duruşta panel açılır; klavye editörde kalır.
        if d.before.is_none() {
            let side = self.side();
            if let Some(d) = self.debug.session.as_mut() {
                d.before = Some((self.panel, side));
            }
            let focus = self.focus;
            self.show_panel(Panel::Debug);
            self.focus = if focus == Focus::Terminal { Focus::Editor } else { focus };
        }
        self.debug_frame(first);
    }

    /// Çağrıyı seçer: satırına gider ve değişkenlerini okur.
    pub fn debug_frame(&mut self, i: usize) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let Some(f) = d.frames.get(i).cloned() else { return };
        d.frame = i;
        d.vars.clear();
        d.machine.pc = f.pc.clone();
        d.client.ask(Ask::Scopes, "scopes", json!({"frameId": f.id}));
        // Makine kodunda ilerlerken görünüm kaynağa atlamaz.
        if let (None, Some(u)) = (&f.path, &f.library) {
            // Minecraft gibi kütüphanelerin içinde durulunca kaynağı Java sunucusundan alınır.
            let dir = d.plan.dir.clone();
            let start = crate::lsp::Pos { line: f.line, utf16: 0 };
            if let Some(c) = self.java_client(&dir) {
                c.ask_library(u, start);
            }
        }
        if let Some(p) = f.path.filter(|_| !self.code_focused()) {
            let focus = self.focus;
            self.open(&p, Some((f.line, 0)));
            // Panelde gezerken klavye panelde kalır.
            if focus == Focus::Sidebar {
                self.focus = focus;
            }
        }
        self.machine_read();
    }

    /// Yazmaçlar bölümünü açar ya da kapatır.
    pub fn debug_regs(&mut self) {
        if let Some(d) = self.debug.session.as_mut() {
            d.machine.open = !d.machine.open;
        }
        self.machine_read();
    }

    /// Düğümün içini ister.
    fn debug_load(&mut self, path: Vec<usize>, tries: u8) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let Some(r) = node(&mut d.vars, &path).map(|v| v.reference).filter(|r| *r > 0) else {
            return;
        };
        d.client.ask(Ask::Vars(path, tries), "variables", json!({"variablesReference": r}));
    }

    /// Değişkeni açar ya da kapatır.
    pub fn debug_var(&mut self, path: Vec<usize>) {
        let Some(d) = self.debug.session.as_mut() else { return };
        let name = key(&d.vars, &path);
        let Some(v) = node(&mut d.vars, &path) else { return };
        v.open = !v.open;
        let load = v.open && v.inside.is_none();
        if v.open {
            d.open.insert(name)
        } else {
            d.open.remove(&name)
        };
        if load {
            self.debug_load(path, 0);
        }
    }

    // ---- ilerletme ----

    /// Duran programa adım attırır; çalışıyorsa bir şey yapmaz.
    pub fn debug_step(&mut self, command: &str) {
        let view = self.code_focused();
        let Some(d) = self.debug.session.as_mut().filter(|d| d.status == Status::Stopped) else {
            return;
        };
        d.status = Status::Running;
        let mut args = json!({"threadId": d.thread});
        // Assembly'de ve makine kodu görünümünde her adım tek komuttur.
        if view || d.machine.raw {
            args["granularity"] = "instruction".into();
        }
        d.client.ask(Ask::Step, command, args);
    }

    /// Duruyorsa sürdürür, çalışıyorsa duraklatır.
    pub fn debug_continue(&mut self) {
        let Some(d) = self.debug.session.as_mut() else { return };
        match d.status {
            Status::Stopped if d.stale => {
                self.java_reattach();
                self.debug_next_stop();
            }
            Status::Stopped => {
                self.debug_step("continue");
                self.debug_next_stop();
            }
            Status::Running => {
                d.client.ask(Ask::Other, "pause", json!({"threadId": d.thread}));
            }
            Status::Starting => {}
        }
    }

    /// Programı ve hata ayıklayıcıyı durdurur; ikinci basış beklemeden kapatır.
    pub fn debug_stop(&mut self) {
        let Some(d) = self.debug.session.as_mut() else { return };
        if d.kill_at.is_some() || d.status == Status::Starting {
            return self.debug_end(1);
        }
        d.kill_at = Some(Instant::now() + Duration::from_secs(2));
        if d.client.can("supportsTerminateRequest") && d.name == "godot" {
            d.client.ask(Ask::Other, "terminate", json!({}));
        } else {
            for c in d.others.iter_mut().chain([&mut d.client]) {
                c.ask(Ask::Other, "disconnect", json!({"terminateDebuggee": true}));
            }
        }
    }

    /// Durdurma isteğinin süresinin dolacağı an.
    pub fn debug_deadline(&self) -> Option<Instant> {
        self.debug.session.as_ref()?.kill_at
    }

    /// Süresi dolan durdurmayı zorla tamamlar.
    pub fn debug_tick(&mut self) {
        if self.debug_deadline().is_some_and(|t| t <= Instant::now()) {
            let term = self.running.as_ref().map(|r| r.term);
            self.debug_end(1);
            if let Some(t) = self.terms.iter_mut().find(|t| Some(t.id) == term) {
                t.force_kill();
            }
        }
    }

    /// Oturumu bitirir, terminale sonucu yazar, paneli eski hâline döndürür.
    fn debug_end(&mut self, code: u32) {
        let Some(d) = self.debug.session.take() else { return };
        self.debug.ended = Some(Instant::now());
        if let Some((panel, side)) = d.before.filter(|_| self.panel == Panel::Debug) {
            self.panel = panel;
            self.set_side(side);
            if self.focus == Focus::Sidebar {
                self.focus = Focus::Editor;
            }
        }
        let code = d.exit.unwrap_or(code);
        self.code_close();
        self.debug.close(d);
        self.console_end(code);
        self.hover = None;
    }

    /// Oturumu sonuç yazmadan kapatır; yenisi başlayacaktır.
    fn debug_close(&mut self) {
        self.debug.build = None;
        if let Some(d) = self.debug.session.take() {
            self.debug.close(d);
        }
        if let Some(t) = self.running.as_ref().map(|r| r.term) {
            self.drop_term(t);
        }
    }

    /// Terminal kapandı ya da içindeki program bitti; oturum onunla biter.
    pub fn debug_term_gone(&mut self, id: u64, code: u32) {
        let own = self.running.as_ref().is_some_and(|r| r.term == id);
        if own {
            self.debug.java = None;
            self.hot = None;
        }
        // Python ve Node.js'te terminaldeki süreç programın kendisidir.
        let ends = |d: &Session| {
            let own = ["debugpy", "js-debug", "rdbg", "php-debug", "java-debug"];
            own.contains(&d.name) || d.machine.remote
        };
        if own && self.debug.session.as_ref().is_some_and(ends) {
            self.debug_end(code);
        }
    }

    /// Duruşta sözcüğün ya da seçimin değerini gösterir.
    pub fn debug_hover(&mut self) -> bool {
        if !self.debug_stopped() {
            return false;
        }
        let sel = self.current_doc().and_then(|d| d.d.buffer.selected_text());
        let Some(w) = sel.filter(|s| !s.contains('\n')).or_else(|| self.word()) else {
            return false;
        };
        let Some(d) = self.debug.session.as_mut() else { return false };
        let frame = d.frames.get(d.frame).map(|f| f.id);
        let args = json!({"expression": w, "frameId": frame, "context": "hover"});
        d.client.ask(Ask::Eval(w), "evaluate", args);
        true
    }

    /// Oturum varken bazı tuşların anlamı değişir. `None` dönerse tuş yutulur.
    pub fn debug_keys(&self, k: &KeyEvent, cmd: Option<Command>) -> Option<Option<Command>> {
        let f10 = k.code == KeyCode::F(10) && k.modifiers == KeyModifiers::NONE;
        if self.debugging() {
            return Some(match cmd {
                Some(Command::Run) => Some(Command::DebugContinue),
                Some(Command::RunPick) => Some(Command::DebugStop),
                _ if f10 => Some(Command::StepOver),
                _ => cmd,
            });
        }
        // Adım adım giderken program biterse fazladan basılan F10 yont'u kapatmaz.
        let just = self.debug.ended.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if f10 && just { None } else { Some(cmd) }
    }

    // ---- panel ----

    /// Hata ayıklama panelinin satırları.
    pub fn debug_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        let mut v = Vec::new();
        let title = |s: &str| RowItem {
            left: vec![(s.into(), Style::new().fg(t.accent).add_modifier(Modifier::BOLD))],
            ..Default::default()
        };
        let note = |s: &str| RowItem {
            left: vec![(s.into(), Style::new().fg(t.dim))],
            ..Default::default()
        };
        let button = |s: &str, c: Command| {
            (format!(" {s} "), Style::new().fg(t.sub).bg(t.raised), Act::Cmd(c))
        };
        if let Some(d) = &self.debug.session {
            let (text, color) = match d.status {
                Status::Starting => (s!("Başlıyor…", "Starting…").to_string(), t.dim),
                Status::Running => (s!("Çalışıyor", "Running").to_string(), t.green),
                Status::Stopped if d.crashed => (s!("Hata", "Error").to_string(), t.red),
                Status::Stopped => (s!("Durdu", "Paused").to_string(), t.yellow),
            };
            v.push(RowItem {
                left: vec![(text, Style::new().fg(color).add_modifier(Modifier::BOLD))],
                right: vec![
                    button(
                        if d.status == Status::Stopped { "▶" } else { "‖" },
                        Command::DebugContinue,
                    ),
                    button("→", Command::StepOver),
                    button("↓", Command::StepIn),
                    button("↑", Command::StepOut),
                    button("■", Command::DebugStop),
                ],
                ..Default::default()
            });
            if d.crashed && d.status == Status::Stopped {
                v.push(RowItem {
                    left: vec![(d.reason.replace('\n', " "), Style::new().fg(t.red))],
                    act: Some(Act::CopyText(d.reason.clone())),
                    ..Default::default()
                });
            }
            if !d.vars.is_empty() {
                v.push(title(s!("Değişkenler", "Variables")));
                self.var_rows(&d.vars, &mut Vec::new(), &mut v);
            }
            self.machine_rows(&mut v);
            if !d.frames.is_empty() {
                v.push(title(s!("Çağrı yığını", "Call stack")));
            }
            for (i, f) in d.frames.iter().enumerate() {
                let place = f.path.as_ref().map(|p| {
                    let n = p.file_name().unwrap_or_default().to_string_lossy();
                    format!("  {n}:{}", f.line + 1)
                });
                let on = i == d.frame;
                let st = Style::new().fg(if on { t.fg } else { t.sub });
                v.push(RowItem {
                    left: vec![
                        (if on { "▸ " } else { "  " }.into(), Style::new().fg(t.yellow)),
                        (f.name.clone(), if on { st.add_modifier(Modifier::BOLD) } else { st }),
                        (place.unwrap_or_default(), Style::new().fg(t.faint)),
                    ],
                    act: Some(Act::DebugFrame(i)),
                    ..Default::default()
                });
            }
        } else {
            v.push(RowItem {
                right: vec![button(s!("Hata ayıkla", "Debug"), Command::Debug)],
                ..Default::default()
            });
        }
        v.push(title(s!("Breakpoint'ler", "Breakpoints")));
        if self.breakpoints.is_empty() {
            v.push(note(s!(
                "Satır numarasına tıkla ya da F9'a bas.",
                "Click a line number or press F9."
            )));
        }
        for (p, lines) in &self.breakpoints {
            for l in lines {
                let d = self.debug.session.as_ref();
                let bad = d.is_some_and(|d| d.refused.contains(&(p.clone(), *l)));
                let act = Act::Breakpoint(p.clone(), *l);
                v.push(RowItem {
                    left: vec![
                        (if bad { "○ " } else { "● " }.into(), Style::new().fg(t.red)),
                        (super::shell::name(p), Style::new().fg(t.fg)),
                        (format!(":{}", l + 1), Style::new().fg(t.dim)),
                    ],
                    right: vec![(" × ".into(), Style::new().fg(t.dim), act.clone())],
                    act: Some(Act::Open(p.clone(), Some((*l, 0)))),
                    del: Some(act),
                    ..Default::default()
                });
            }
        }
        v
    }

    /// Değişken ağacının görünen satırlarını ekler.
    fn var_rows(&self, vars: &[Var], path: &mut Vec<usize>, out: &mut Vec<RowItem>) {
        let t = &self.theme;
        for (i, x) in vars.iter().enumerate() {
            path.push(i);
            let group = path.len() == 1;
            let sign = match (x.reference > 0, x.open) {
                (true, true) => "▾ ",
                (true, false) => "▸ ",
                _ => "  ",
            };
            let value = if x.value.is_empty() { &x.kind } else { &x.value };
            let value: String =
                value.chars().map(|c| if c == '\n' { ' ' } else { c }).take(200).collect();
            let mut left = vec![
                (format!("{}{sign}", "  ".repeat(path.len() - 1)), Style::new().fg(t.faint)),
                (x.name.clone(), Style::new().fg(if group { t.sub } else { t.blue })),
            ];
            if !value.is_empty() {
                left.push((" = ".into(), Style::new().fg(t.faint)));
                left.push((value, Style::new().fg(t.fg)));
            }
            out.push(RowItem {
                left,
                act: Some(if x.reference > 0 {
                    Act::DebugVar(path.clone())
                } else {
                    Act::CopyText(x.value.clone())
                }),
                ..Default::default()
            });
            if let Some(inside) = x.inside.as_ref().filter(|_| x.open) {
                self.var_rows(inside, path, out);
            }
            path.pop();
        }
    }
}
