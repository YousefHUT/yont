//! Uygulama durumu. Durumun tek sahibi ana iş parçacığıdır; arka plan işleri `Msg` ile döner.

pub mod actions;
pub mod editor_view;
pub mod hexview;
pub mod input;
pub mod layout;
pub mod menus;
pub mod overlay;
pub mod panels;
pub mod run;
pub mod shell;
#[cfg(test)]
mod tests;
pub mod view;
pub mod viewer;

use crate::config::{Config, SavedPane, SavedTab, Session, State};
use crate::document::{DiskState, Document, Recovery};
use crate::git::{self, Hunk, Status};
use crate::graph::{self, Graph};
use crate::keymap::{Command, Keymap};
use crate::lsp;
use crate::project::{self, ProjectCmd, Tree};
use crate::sessions::Sessions;
use crate::syntax::{self, Highlighter, Req, Spans};
use crate::terminal::Terminal;
use crate::text::{Buffer, buffer::LineChange};
use crate::theme::{self, Theme};
use crate::{Msg, Tx, terminal};
use crate::{f, s};
use editor_view::{Geometry, Scroll};
use overlay::Overlay;
use ratatui::layout::Rect;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use viewer::Viewer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editor,
    Sidebar,
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    Files,
    /// Açık dosyanın tanımları ve başlıkları.
    Outline,
    Search,
    Git,
    Graph,
    Changes,
    Problems,
}

/// Panellerin oturum dosyasındaki adı ve 0.5 ile öncesinin yazdığı eski adı.
const PANELS: [(&str, &str, Panel); 7] = [
    ("files", "dosyalar", Panel::Files),
    ("outline", "ozet", Panel::Outline),
    ("search", "arama", Panel::Search),
    ("git", "git", Panel::Git),
    ("graph", "graf", Panel::Graph),
    ("changes", "degisimler", Panel::Changes),
    ("problems", "sorunlar", Panel::Problems),
];

/// Tıklanabilir ya da listeden seçilebilir her iş.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    None,
    Cmd(Command),
    Open(PathBuf, Option<(usize, usize)>),
    ToggleDir(PathBuf),
    Panel(Panel),
    /// Öndeki çalışma alanının dosya ağacını kapatır, açar.
    FoldTree,
    SelectTab(usize, usize),
    CloseTab(usize, usize),
    Tabs(usize),
    CloseDocs(Vec<u64>),
    SaveThenClose(u64),
    ForceQuit,
    SaveAllQuit,
    Reload(u64),
    KeepMine(u64),
    CompareDisk(u64),
    SaveUtf8(u64),
    SetIndent(crate::text::Indent, bool),
    Stage(Vec<String>),
    Unstage(Vec<String>),
    AskDiscard(String),
    Discard(String),
    GitDiff(String, bool),
    ShowCommit(String),
    /// Commit sayfasında dosya; `None` listeye döner.
    CommitFile(Option<usize>),
    HexMode(hexview::Mode),
    /// Dışarıdan değişmiş olsa da yaz.
    HexSave(bool),
    HexReload,
    /// Kapatmadan önce kaydet mi.
    HexClose(bool),
    RunChoice(usize),
    RunCustom(String),
    RunProgram(usize),
    /// Önce kaydet mi.
    RunGo(bool),
    /// Açık dosyada satır (sıfırdan).
    Goto(usize),
    /// Başlığa sığmayan panellerin listesi.
    MorePanels(Vec<Panel>, u16),
    OlderCommits,
    Branch(String, bool),
    RunInTerminal(String),
    Seen(PathBuf),
    SeenAll,
    ShowChange(PathBuf),
    HunkStage(usize),
    HunkRevert(usize),
    GraphCenter(String),
    GraphBack,
    GraphOpen,
    BuildGraph,
    TermTab(usize),
    TermClose(usize),
    ToggleCase,
    ToggleRegex,
    ReplaceOne,
    ReplaceAll,
    AskProjectReplace,
    ProjectReplace,
    FindClose,
    Trust(bool),
    Recover(Vec<usize>),
    DropRecovery,
    NewFileIn(PathBuf),
    NewDirIn(PathBuf),
    RenamePath(PathBuf),
    AskDelete(PathBuf),
    Delete(PathBuf),
    CopyText(String),
    ContextOf(String, bool),
    Preview(crate::markdown::Action),
    Complete(usize),
    PasteTerm(String),
    Menu(usize),
    Theme(&'static str),
    Lang(&'static str),
    Browse(PathBuf),
    AddSpace(PathBuf),
    SwitchSpace(u64),
    CloseSpace(u64),
    CloseSpaceNow(bool),
    /// Kaydedilmemişler sorulduysa yanıtı: kaydet ya da bırak.
    OpenSession(String, Option<bool>),
    SaveSession(String, bool),
    AskDeleteSession(String),
    DeleteSession(String),
    External(PathBuf),
}

/// Çalışma alanlarını tutan `Shell`'den istenen iş.
#[derive(Debug, Clone, PartialEq)]
pub enum SpaceReq {
    Add(PathBuf),
    Switch(u64),
    Close(u64),
    Next,
    OpenSession(String, Option<bool>),
    /// Aynı adda başka oturum varsa üzerine yazılsın mı.
    SaveSession(String, bool),
    DeleteSession(String),
}

/// Fare olayının neye değdiği.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Act(Act),
    Text(usize),
    Gutter(usize),
    Scrollbar(usize),
    Minimap(usize),
    View(usize),
    Hex(usize),
    List,
    ListRow(usize),
    OverlayRow(usize),
    Overlay,
    Outside,
    SplitX,
    SplitY,
    Terminal,
    FindField(usize, Rect),
    PanelField(usize, Rect),
    OverlayField(Rect),
}

pub enum Tab {
    Doc {
        id: u64,
        scroll: Scroll,
    },
    Preview {
        id: u64,
        scroll: usize,
    },
    View(Box<Viewer>),
    /// Yüklenene kadar yalnızca yolu bellidir.
    Image(PathBuf, Option<Box<crate::preview::Picture>>),
    /// Metin olmayan dosya.
    Hex(Box<hexview::HexTab>),
    Graph,
}

#[derive(Default)]
pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub geom: Geometry,
    pub area: Rect,
    /// Sonraki çizimde imleç görünür kılınsın.
    pub follow: bool,
    /// Önizleme satırları: (belge sürümü, genişlik, tema, satırlar).
    pub preview: Option<(u64, u16, &'static str, Vec<crate::markdown::PLine>)>,
    /// Minimapin alanı ve ilk satırı.
    pub mini: (Rect, usize),
    /// Önizlemenin en son izlediği editör satırı.
    pub sync: Option<usize>,
}

pub struct Doc {
    pub d: Document,
    pub hl: Vec<Spans>,
    hl_log: Vec<(u64, LineChange)>,
    pub syntax: Option<&'static str>,
    hl_view: Range<usize>,
    /// Son commit'teki metin.
    pub base: Option<Arc<String>>,
    pub hunks: Vec<Hunk>,
    hunks_at: u64,
    pub diags: Vec<lsp::Diagnostic>,
    lsp_at: u64,
    edited: Instant,
    pub code: (u64, Vec<bool>),
    pub outline: Vec<crate::outline::Entry>,
    /// Özetin çıkarıldığı sürüm.
    outline_at: u64,
}

pub struct Find {
    pub query: Buffer,
    pub replace: Buffer,
    pub with_replace: bool,
    /// Klavye arama alanında mı, metinde mi.
    pub focus: bool,
    pub field: usize,
    pub q: project::Query,
    pub hits: Vec<Range<usize>>,
    pub error: bool,
    at: (u64, u64),
}

#[derive(Default)]
pub struct ListState {
    pub sel: usize,
    pub scroll: usize,
    pub follow: bool,
    pub height: usize,
}

pub struct SearchPanel {
    pub query: Buffer,
    pub replace: Buffer,
    pub field: usize,
    pub q: project::Query,
    pub hits: Vec<project::Hit>,
    pub done: bool,
    generation: Arc<AtomicU64>,
    current: u64,
    pub error: bool,
}

pub struct Completion {
    pub items: Vec<lsp::Item>,
    pub shown: Vec<usize>,
    pub sel: usize,
    pub scroll: usize,
    pub start: usize,
    pub doc: u64,
}

pub struct Change {
    pub path: PathBuf,
    pub at: Instant,
    pub deleted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Good,
    Bad,
}

pub enum Clip {
    #[cfg(not(target_os = "android"))]
    System(Option<arboard::Clipboard>, String),
    Memory(String),
}

impl Clip {
    pub fn new() -> Self {
        #[cfg(not(target_os = "android"))]
        if !cfg!(test) && std::env::var_os("YONT_PANO").is_none() {
            return Self::System(arboard::Clipboard::new().ok(), String::new());
        }
        Self::Memory(String::new())
    }

    fn set(&mut self, s: &str) -> Option<String> {
        match self {
            #[cfg(not(target_os = "android"))]
            Self::System(c, last) => {
                *last = s.into();
                let ok = c.as_mut().is_some_and(|c| c.set_text(s).is_ok());
                // SSH'de sistem panosu uzaktadır; OSC 52 metni kullanıcının terminaline taşır.
                (!ok || std::env::var_os("SSH_TTY").is_some())
                    .then(|| terminal::base64(s.as_bytes()))
            }
            Self::Memory(m) => {
                *m = s.into();
                std::env::var_os("YONT_PANO").is_none().then(|| terminal::base64(s.as_bytes()))
            }
        }
    }

    fn get(&mut self) -> String {
        match self {
            #[cfg(not(target_os = "android"))]
            Self::System(c, last) => {
                c.as_mut().and_then(|c| c.get_text().ok()).unwrap_or_else(|| last.clone())
            }
            Self::Memory(m) => m.clone(),
        }
    }
}

impl Default for Clip {
    fn default() -> Self {
        Self::new()
    }
}

/// Sonra ana iş parçacığında çalışacak iş.
type Later = Box<dyn FnOnce(&mut App) + Send>;

pub struct App {
    pub root: PathBuf,
    /// Klasör açık değil: yalnızca başlangıç ekranı.
    pub empty: bool,
    pub space: u64,
    pub spaces: Vec<(u64, String, PathBuf)>,
    /// Diğer çalışma alanlarındaki kaydedilmemiş dosyalar; çıkarken sorulur.
    pub other_dirty: Vec<String>,
    pub request: Option<SpaceReq>,
    /// Pencerenin ait olduğu adlı oturum.
    pub session: Option<String>,
    /// Kayıtlı oturumlar: ad, klasörler, son kullanım.
    pub saved: Vec<(String, String, u64)>,
    pub close: bool,
    pub save_others: bool,
    pub cfg_rev: u32,
    pub minimap: bool,
    /// Farenin son yeri ve altında parlayan alan.
    pub mouse: Option<(u16, u16)>,
    pub glow: Option<Rect>,
    /// Bu sıradan sonraki tıklama alanları açık kutuya aittir.
    pub overlay_from: usize,
    pub redraw: bool,
    pub cfg: Config,
    pub keys: Keymap,
    pub theme: Theme,
    pub state: State,
    pub docs: Vec<Doc>,
    pub panes: Vec<Pane>,
    pub pane: usize,
    pub focus: Focus,
    pub sidebar: bool,
    /// Dikey pencerede panel açık mı.
    pub drawer: bool,
    pub panel: Panel,
    pub lists: HashMap<Panel, ListState>,
    pub tree: Tree,
    pub folded: bool,
    /// Özet panelinin süzgeci.
    pub outline_query: String,
    pub files: Arc<Vec<String>>,
    pub git: Option<Status>,
    pub git_error: Option<String>,
    pub git_letters: HashMap<PathBuf, char>,
    pub git_busy: Option<&'static str>,
    pub commit: Buffer,
    pub commit_focus: bool,
    pub search: SearchPanel,
    pub search_focus: bool,
    pub find: Option<Find>,
    pub overlay: Option<Overlay>,
    pub completion: Option<Completion>,
    pub hover: Option<Vec<String>>,
    pub terms: Vec<Terminal>,
    pub term: usize,
    pub term_open: bool,
    pub term_area: Rect,
    pub graph: Arc<Graph>,
    pub graph_ready: bool,
    pub graph_center: Option<String>,
    pub graph_history: Vec<String>,
    pub graph_scroll: usize,
    pub graph_sel: usize,
    pub changes: Vec<Change>,
    /// İlk dış değişiklikten önceki metin; parça geri alma buna göre yapılır.
    pub snaps: HashMap<PathBuf, Arc<String>>,
    maybe_new: Vec<PathBuf>,
    own: HashMap<PathBuf, Instant>,
    quiet: Option<Instant>,
    pub lsp: BTreeMap<String, lsp::Client>,
    lsp_fails: HashMap<String, u32>,
    pub lsp_busy: Option<String>,
    pub lsp_error: Option<String>,
    pub problems: BTreeMap<PathBuf, Vec<lsp::Diagnostic>>,
    pub rename_to: Option<String>,
    pub back: Vec<(PathBuf, usize)>,
    pub hits: Vec<(Rect, Hit)>,
    pub size: (u16, u16),
    pub layout: Option<layout::Layout>,
    pub toast: Option<(String, Level, Instant)>,
    pub recoveries: Vec<Recovery>,
    pub clip: Clip,
    /// Terminale doğrudan yazılacak dizi (OSC 52).
    pub raw_out: Option<String>,
    pub quit: bool,
    drag: Option<input::Drag>,
    /// Sürüklenen sekmenin bırakılacağı yer: (bölme, sıra).
    pub drop: Option<(usize, usize)>,
    click: Option<(Instant, u16, u16, u8)>,
    next_id: u64,
    pub packs: Arc<Vec<crate::packs::Pack>>,
    pub running: Option<run::Running>,
    pub run_target: Option<crate::run::Target>,
    run_next: Option<run::Saved>,
    /// Diğer çalışma alanlarında süren çalıştırmalar.
    pub other_runs: usize,
    git_asked: bool,
    log_size: usize,
    git_running: bool,
    recovery_due: Option<Instant>,
    pub tx: Tx,
    high: Highlighter,
    project: Sender<ProjectCmd>,
    /// Graf yalnızca istenince kurulur (düğme, bağlam komutları, sunucusuz F12); büyük klasörlerde bellek ve işlemci ister.
    grapher: Option<Sender<graph::Cmd>>,
    /// Graf hazır olunca yapılacaklar.
    graph_then: Vec<Later>,
    scanned: bool,
}

/// Ev klasörü ve kök dizin gibi yerlerde alt klasörler taranmaz.
pub fn shallow(root: &Path) -> bool {
    root.parent().is_none() || root == crate::config::home()
}

impl App {
    /// `root` yoksa klasörsüz başlangıç ekranı açılır.
    pub fn new(root: Option<PathBuf>, tx: Tx) -> Self {
        let empty = root.is_none();
        let root = root.unwrap_or_else(crate::config::home);
        let (cfg, warn) = Config::load();
        let state = State::load();
        if !cfg!(test) {
            crate::lang::set(state.lang.as_deref().unwrap_or(&cfg.language));
        }
        let (keys, key_warn) = Keymap::new(&cfg.keys);
        let theme = theme::by_name(state.theme.as_deref().unwrap_or(&cfg.theme));
        let mut a = Self {
            high: Highlighter::spawn(tx.clone(), theme.syntax),
            // Klasörsüz ekranda taranacak bir şey yoktur; kanalın alıcısı hemen düşer.
            project: project::spawn((!empty).then(|| root.clone()), tx.clone()),
            grapher: None,
            graph_then: Vec::new(),
            scanned: false,
            tree: if empty { Tree::empty() } else { Tree::new(&root) },
            folded: false,
            outline_query: String::new(),
            empty,
            space: 0,
            spaces: Vec::new(),
            other_dirty: Vec::new(),
            request: None,
            session: None,
            saved: if empty { Sessions::load().list() } else { Vec::new() },
            close: false,
            save_others: false,
            cfg_rev: 0,
            minimap: state.minimap.unwrap_or(cfg.minimap),
            mouse: None,
            glow: None,
            overlay_from: usize::MAX,
            redraw: true,
            cfg,
            keys,
            theme,
            state,
            docs: Vec::new(),
            panes: vec![Pane::default()],
            pane: 0,
            focus: Focus::Editor,
            sidebar: true,
            drawer: true,
            panel: Panel::Files,
            lists: HashMap::new(),
            files: Arc::default(),
            git: None,
            git_error: None,
            git_letters: HashMap::new(),
            git_busy: None,
            commit: Buffer::from_text(""),
            commit_focus: false,
            search: SearchPanel {
                query: Buffer::from_text(""),
                replace: Buffer::from_text(""),
                field: 0,
                q: project::Query::default(),
                hits: Vec::new(),
                done: true,
                generation: Arc::new(AtomicU64::new(0)),
                current: 0,
                error: false,
            },
            search_focus: false,
            find: None,
            overlay: None,
            completion: None,
            hover: None,
            terms: Vec::new(),
            term: 0,
            term_open: false,
            term_area: Rect::default(),
            graph: Arc::default(),
            graph_ready: empty,
            graph_center: None,
            graph_history: Vec::new(),
            graph_scroll: 0,
            graph_sel: 0,
            changes: Vec::new(),
            snaps: HashMap::new(),
            maybe_new: Vec::new(),
            own: HashMap::new(),
            quiet: None,
            lsp: BTreeMap::new(),
            lsp_fails: HashMap::new(),
            lsp_busy: None,
            lsp_error: None,
            problems: BTreeMap::new(),
            rename_to: None,
            back: Vec::new(),
            hits: Vec::new(),
            size: (0, 0),
            layout: None,
            toast: None,
            recoveries: if empty { Vec::new() } else { Recovery::list(&root) },
            clip: Clip::new(),
            raw_out: None,
            quit: false,
            drag: None,
            drop: None,
            click: None,
            next_id: 1,
            packs: Arc::default(),
            running: None,
            run_target: None,
            run_next: None,
            other_runs: 0,
            git_asked: false,
            log_size: 30,
            git_running: false,
            recovery_due: None,
            tx,
            root,
        };
        let warn = a.load_packs().or(warn);
        if let Some(w) = warn.or_else(|| {
            (!key_warn.is_empty())
                .then(|| f!("Ayar dosyası: {}", "Settings file: {}", key_warn.join(", ")))
        }) {
            a.say(Level::Bad, w);
        }
        if !a.recoveries.is_empty() {
            a.ask_recovery();
        }
        a.refresh_git();
        a
    }

    /// Klasörsüz pencere: verilen dosyaları açar, kenar panelini gizler. Dosya yoksa başlangıç ekranı kalır.
    pub fn open_alone(&mut self, files: Vec<(PathBuf, Option<(usize, usize)>)>) {
        for (p, at) in files {
            self.open(&p, at);
        }
        let open: Vec<PathBuf> = self.docs.iter().filter_map(|d| d.d.path.clone()).collect();
        // Görsel ve hex sekmelerinin belgesi yoktur ama onlar da tek başına açılmış dosyadır.
        let special = |t: &Tab| matches!(t, Tab::Hex(_) | Tab::Image(..));
        let alone = !open.is_empty() || self.panes.iter().any(|p| p.tabs.iter().any(special));
        if alone {
            (self.sidebar, self.drawer) = (false, false);
        }
        let root = self.root.clone();
        self.recoveries = Recovery::find(|r| match &r.path {
            Some(p) if alone => open.contains(p),
            _ => !alone && r.root == root,
        });
        if !self.recoveries.is_empty() {
            self.ask_recovery();
        }
    }

    pub fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn say(&mut self, l: Level, s: impl Into<String>) {
        let s = s.into().replace('\n', " · ");
        self.toast =
            Some((s, l, Instant::now() + Duration::from_secs(if l == Level::Bad { 8 } else { 4 })));
    }

    /// İşi arka planda yapar, sonucu ana iş parçacığında uygular.
    pub fn job<R: Send + 'static>(
        &self,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&mut App, R) + Send + 'static,
    ) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = work();
            let _ = tx.send(Msg::Done(Box::new(move |a| done(a, r))));
        });
    }

    /// Dikeyde menü tam ekran mı: menüdeki seçim, yoksa ayar dosyası.
    pub fn full_menu(&self) -> bool {
        self.state.full_menu.unwrap_or(self.cfg.full_screen_menu)
    }

    /// Bölmeleri ve öndeki sekmeleri özetler.
    fn tabs_key(&self) -> (usize, Vec<(usize, Option<String>)>) {
        let name = |t: &Tab| match t {
            Tab::Doc { id, .. } => format!("d{id}"),
            Tab::Preview { id, .. } => format!("p{id}"),
            Tab::View(v) => format!("v{}", v.title),
            Tab::Image(p, _) => p.display().to_string(),
            Tab::Hex(h) => format!("h{}", h.f.path.display()),
            Tab::Graph => "g".into(),
        };
        let panes = self.panes.iter().map(|p| (p.tabs.len(), p.tabs.get(p.active).map(name)));
        (self.pane, panes.collect())
    }

    pub fn graph_started(&self) -> bool {
        self.grapher.is_some()
    }

    /// Graf hazır değilken gösterilen açıklama.
    pub fn graph_note(&self) -> String {
        if self.graph_started() {
            return s!("Graf kuruluyor…", "Building the graph…").into();
        }
        f!("{} dosya taranacak", "Files to scan: {}", self.files.len())
    }

    /// Grafı gerekiyorsa kurdurur.
    pub fn want_graph(&mut self) {
        if self.empty || self.grapher.is_some() {
            return;
        }
        let g = graph::spawn(self.root.clone(), self.tx.clone());
        if self.scanned {
            let _ = g.send(graph::Cmd::Files(self.files.clone()));
        }
        self.grapher = Some(g);
    }

    /// Graf hazırsa `true`; değilse kurdurur ve hazır olunca `then` çalışır.
    pub fn need_graph(&mut self, then: impl FnOnce(&mut App) + Send + 'static) -> bool {
        if !self.graph_ready {
            self.want_graph();
            self.graph_then.push(Box::new(then));
            self.say(Level::Info, s!("Graf kuruluyor…", "Building the graph…"));
        }
        self.graph_ready
    }

    pub fn vertical(&self) -> bool {
        layout::mode(self.size.0, self.size.1).tall()
    }

    pub fn rel(&self, p: &Path) -> String {
        project::rel(&self.root, p)
    }

    // ---- belgeler ----

    pub fn doc(&self, id: u64) -> Option<&Doc> {
        self.docs.iter().find(|d| d.d.id == id)
    }
    pub fn doc_mut(&mut self, id: u64) -> Option<&mut Doc> {
        self.docs.iter_mut().find(|d| d.d.id == id)
    }

    pub fn tab(&self) -> Option<&Tab> {
        let p = &self.panes[self.pane];
        p.tabs.get(p.active)
    }

    /// Etkin sekmedeki belge (önizleme sekmesinde kaynağı).
    pub fn current(&self) -> Option<u64> {
        match self.tab()? {
            Tab::Doc { id, .. } | Tab::Preview { id, .. } => Some(*id),
            _ => None,
        }
    }

    pub fn current_doc(&mut self) -> Option<&mut Doc> {
        let id = match self.tab()? {
            Tab::Doc { id, .. } => *id,
            _ => return None,
        };
        self.doc_mut(id)
    }

    pub fn current_path(&self) -> Option<PathBuf> {
        self.doc(self.current()?)?.d.path.clone()
    }

    pub fn add_doc(&mut self, d: Document) -> u64 {
        let id = d.id;
        let first = d.buffer.line(0);
        let big = d.buffer.rope().len_bytes() > syntax::MAX_BYTES;
        let syn = (!big)
            .then(|| syntax::syntax_for(d.path.as_deref(), &first))
            .flatten()
            .map(|s| s.name.as_str());
        let empty: Spans = Arc::from([]);
        let n = d.buffer.len_lines();
        let doc = Doc {
            hl: vec![empty; n],
            hl_log: Vec::new(),
            syntax: syn,
            hl_view: 0..0,
            base: None,
            hunks: Vec::new(),
            hunks_at: 0,
            diags: Vec::new(),
            lsp_at: 0,
            edited: Instant::now(),
            code: (0, Vec::new()),
            outline: Vec::new(),
            outline_at: u64::MAX,
            d,
        };
        if let Some(s) = syn {
            let view = 0..(self.size.1 as usize + 20).max(80);
            self.high.send(Req::Update {
                doc: id,
                version: doc.d.buffer.version(),
                rope: doc.d.buffer.rope().clone(),
                syntax: s,
                from: 0,
                view,
            });
        }
        self.docs.push(doc);
        self.load_base(id);
        self.lsp_open(id);
        id
    }

    pub fn load_base(&mut self, id: u64) {
        let Some(d) = self.doc(id) else { return };
        let (Some(p), Some(top)) = (d.d.path.clone(), self.git.as_ref().map(|g| g.top.clone()))
        else {
            return;
        };
        let path = project::rel(&top, &p);
        self.job(
            move || git::head_text(&top, &path).map(|s| Arc::new(s.replace("\r\n", "\n"))),
            move |a, r| {
                if let Some(d) = a.doc_mut(id)
                    && d.base != r
                {
                    d.base = r;
                    d.hunks_at = 0;
                }
            },
        );
    }

    /// Dosyayı etkin bölmede açar; zaten açıksa o sekmeye geçer.
    pub fn open(&mut self, path: &Path, at: Option<(usize, usize)>) -> bool {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        let path = path.canonicalize().map(strip_unc).unwrap_or(path);
        if crate::preview::is_image(&crate::document::ext_of(&path)) && path.is_file() {
            self.open_image(path);
            return true;
        }
        let known = self.docs.iter().any(|d| d.d.path.as_deref() == Some(&path));
        if !known && path.is_file() && crate::hex::is_binary(&path) {
            return self.open_hex(path);
        }
        let Some(id) = self.load_doc(&path) else { return false };
        self.show_doc(id);
        if let Some((l, c)) = at
            && let Some(d) = self.doc_mut(id)
        {
            let p = d.d.buffer.pos_at(l, c);
            d.d.buffer.set_caret(p, false);
        }
        self.focus = Focus::Editor;
        self.panes[self.pane].follow = true;
        if let Some(i) = self.tree.reveal(&path)
            && self.panel == Panel::Files
        {
            let l = self.lists.entry(Panel::Files).or_default();
            (l.sel, l.follow) = (i, true);
        }
        true
    }

    /// Dosyayı sekme açmadan yükler; açıksa kimliğini verir.
    fn load_doc(&mut self, path: &Path) -> Option<u64> {
        let path = path.to_path_buf();
        Some(match self.docs.iter().find(|d| d.d.path.as_deref() == Some(&path)) {
            Some(d) => d.d.id,
            None => {
                let id = self.id();
                match Document::open(id, &path, &self.cfg) {
                    Ok(mut d) => {
                        if let Some(i) = self.state.indents.get(&path) {
                            d.buffer.indent = *i;
                        }
                        if d.read_only {
                            self.say(
                                Level::Bad,
                                f!(
                                    "{}: kodlama tam çözülemedi, salt okunur açıldı",
                                    "{}: encoding could not be read exactly, opened read-only",
                                    d.name()
                                ),
                            );
                        }
                        self.drop_blank_tab();
                        self.add_doc(d);
                    }
                    Err(e) => {
                        self.say(Level::Bad, format!("{}: {e}", self.rel(&path)));
                        return None;
                    }
                }
                if (self.empty || !path.starts_with(&self.root))
                    && let Some(d) = path.parent()
                {
                    self.watch(d.into());
                }
                id
            }
        })
    }

    /// Proje dışındaki ya da yok sayılan bir klasörü de izletir.
    pub fn watch(&self, dir: PathBuf) {
        let _ = self.project.send(ProjectCmd::Watch(dir));
    }

    fn open_image(&mut self, path: PathBuf) {
        self.drawer = false;
        let has = self.panes.iter().enumerate().find_map(|(k, p)| {
            Some((k, p.tabs.iter().position(|t| matches!(t, Tab::Image(p, _) if *p == path))?))
        });
        match has {
            Some((k, i)) => {
                self.pane = k;
                self.panes[k].active = i;
            }
            None => {
                self.drop_blank_tab();
                self.push_tab(Tab::Image(path.clone(), None));
                self.load_image(path);
            }
        }
        self.focus = Focus::Editor;
    }

    /// Görsel arka planda çözülür; büyük fotoğraf arayüzü bekletmez.
    fn load_image(&mut self, path: PathBuf) {
        self.job(
            move || crate::preview::load(&path),
            |a, pic| {
                let mut pic = Some(Box::new(pic));
                for t in a.panes.iter_mut().flat_map(|p| &mut p.tabs) {
                    if let Tab::Image(p, slot) = t
                        && pic.as_ref().is_some_and(|x| x.path == *p)
                    {
                        *slot = pic.take();
                    }
                }
            },
        );
    }

    /// Dokunulmamış boş sekme, ilk açılan dosyanın yerini kaplamaz.
    fn drop_blank_tab(&mut self) {
        let p = &self.panes[self.pane];
        if let Some(Tab::Doc { id, .. }) = p.tabs.get(p.active)
            && let Some(d) = self.doc(*id)
            && d.d.path.is_none()
            && !d.d.is_dirty()
            && d.d.buffer.rope().len_chars() == 0
        {
            let id = *id;
            self.remove_doc(id);
        }
    }

    pub fn show_doc(&mut self, id: u64) {
        self.drawer = false;
        let has =
            |p: &Pane| p.tabs.iter().position(|t| matches!(t, Tab::Doc { id: i, .. } if *i == id));
        if let Some(i) = has(&self.panes[self.pane]) {
            self.panes[self.pane].active = i;
        } else if let Some((k, i)) =
            self.panes.iter().enumerate().find_map(|(k, p)| Some((k, has(p)?)))
        {
            self.pane = k;
            self.panes[k].active = i;
        } else {
            self.push_tab(Tab::Doc { id, scroll: Scroll::default() });
        }
        self.panes[self.pane].follow = true;
        self.completion = None;
        self.hover = None;
        self.sync_find();
    }

    pub fn push_tab(&mut self, t: Tab) {
        let p = &mut self.panes[self.pane];
        let at = if p.tabs.is_empty() { 0 } else { p.active + 1 };
        p.tabs.insert(at, t);
        p.active = at;
    }

    pub fn new_tab(&mut self) {
        let id = self.id();
        self.add_doc(Document::new_empty(id));
        self.show_doc(id);
        self.focus = Focus::Editor;
    }

    pub fn remove_doc(&mut self, id: u64) {
        let Some(i) = self.docs.iter().position(|d| d.d.id == id) else { return };
        let d = self.docs.remove(i);
        d.d.remove_recovery();
        self.high.send(Req::Close(id));
        if let Some(p) = &d.d.path {
            for c in self.lsp.values_mut() {
                c.close(p);
            }
        }
        for p in &mut self.panes {
            let active = p.active;
            let mut k = 0;
            let mut before = 0;
            p.tabs.retain(|t| {
                let gone =
                    matches!(t, Tab::Doc { id: i, .. } | Tab::Preview { id: i, .. } if *i == id);
                before += usize::from(gone && k < active);
                k += 1;
                !gone
            });
            p.active = (active - before).min(p.tabs.len().saturating_sub(1));
        }
        self.tidy_panes();
    }

    pub fn tidy_panes(&mut self) {
        if self.panes.len() > 1 && self.panes.iter().any(|p| p.tabs.is_empty()) {
            self.panes.retain(|p| !p.tabs.is_empty());
            if self.panes.is_empty() {
                self.panes.push(Pane::default());
            }
            self.pane = 0;
        }
        self.pane = self.pane.min(self.panes.len() - 1);
        self.completion = None;
        self.panes[self.pane].follow = true;
    }

    /// Düzenlemeden sonra renk, işaret ve arama durumunu günceller.
    pub fn after_edit(&mut self) {
        let mut touched = false;
        for d in &mut self.docs {
            let ch = d.d.buffer.take_changes();
            let marks = d.d.new_marks.take();
            if ch.is_empty() {
                if let Some(m) = marks {
                    d.d.marks = m;
                }
                continue;
            }
            touched = true;
            let v = d.d.buffer.version();
            let mut from = usize::MAX;
            let empty: Spans = Arc::from([]);
            for c in ch {
                from = from.min(c.line);
                shift(&mut d.hl, c, &empty);
                d.hl_log.push((v, c));
                d.d.shift_marks(c);
                for h in &mut d.hunks {
                    if h.new.start > c.line {
                        let s = |x: usize| (x + c.added).saturating_sub(c.removed);
                        h.new = s(h.new.start)..s(h.new.end);
                    }
                }
            }
            if let Some(m) = marks {
                d.d.marks = m;
            }
            d.hl.resize(d.d.buffer.len_lines(), empty);
            d.edited = Instant::now();
            if d.d.buffer.rope().len_bytes() > syntax::MAX_BYTES {
                d.syntax = None;
            }
            if let Some(s) = d.syntax {
                self.high.send(Req::Update {
                    doc: d.d.id,
                    version: v,
                    rope: d.d.buffer.rope().clone(),
                    syntax: s,
                    from,
                    view: d.hl_view.clone(),
                });
            } else {
                d.hl_log.clear();
            }
        }
        if touched {
            self.recovery_due.get_or_insert(Instant::now() + Duration::from_secs(2));
            self.hover = None;
        }
    }

    pub fn want_highlight(&mut self, id: u64, view: Range<usize>) {
        if let Some(d) = self.doc_mut(id)
            && d.syntax.is_some()
            && d.hl_view != view
        {
            d.hl_view = view.clone();
            self.high.send(Req::View { doc: id, view });
        }
    }

    // ---- mesajlar ----

    pub fn handle(&mut self, m: Msg) {
        // Dikeyde açılan panel, sekmeler değişince yolundan çekilir; örtüyorsa editöre dönünce de.
        let covered = self.layout.as_ref().is_some_and(|l| l.covered);
        let before = (self.vertical() && self.drawer)
            .then(|| (self.tabs_key(), self.focus == Focus::Editor));
        self.dispatch(m);
        if let Some((key, editor)) = before
            && (self.tabs_key() != key || (covered && !editor && self.focus == Focus::Editor))
        {
            self.drawer = false;
        }
    }

    /// Kenar paneli açık mı. Dikey pencerenin kendi durumu vardır: orada kapanan panel yatayda açık kalır.
    pub fn side(&self) -> bool {
        if self.vertical() { self.drawer } else { self.sidebar }
    }

    pub fn set_side(&mut self, on: bool) {
        *if self.vertical() { &mut self.drawer } else { &mut self.sidebar } = on;
    }

    fn dispatch(&mut self, m: Msg) {
        match m {
            Msg::Input(e) => self.input(e),
            Msg::Done(f) => f(self),
            Msg::Highlight { doc, version, mut first, lines } => {
                let Some(d) = self.doc_mut(doc) else { return };
                // Eski sürümün rengi, sonraki düzenlemeler kadar kaydırılarak kullanılır.
                let mut lines: Vec<Option<Spans>> = lines.into_iter().map(Some).collect();
                for (_, c) in d.hl_log.iter().filter(|(v, _)| *v > version) {
                    let end = first + lines.len();
                    if c.line >= end {
                        continue;
                    }
                    if c.line < first {
                        first = (first + c.added).saturating_sub(c.removed);
                    } else {
                        shift(&mut lines, *c, &None);
                    }
                }
                d.hl_log.retain(|(v, _)| *v > version);
                for (i, l) in lines.into_iter().enumerate() {
                    if let (Some(slot), Some(l)) = (d.hl.get_mut(first + i), l) {
                        *slot = l;
                    }
                }
            }
            Msg::Files(f) => {
                self.scanned = true;
                self.files = f.clone();
                self.tree.refresh();
                let new = std::mem::take(&mut self.maybe_new);
                self.note_changes(new, true);
                if let Some(g) = &self.grapher {
                    let _ = g.send(graph::Cmd::Files(f));
                }
            }
            Msg::FsChanged(p) => self.fs_changed(p),
            Msg::Search { generation, hits, done } => {
                if generation == self.search.current {
                    self.search.hits.extend(hits);
                    self.search.done = done;
                }
            }
            Msg::Term { id, data } => {
                if let Some(t) = self.terms.iter_mut().find(|t| t.id == id)
                    && let Some(c) = t.feed(&data)
                {
                    self.copy(&c);
                }
            }
            Msg::TermExit { id, code } => {
                if !self.run_ended(id, code) {
                    self.drop_term(id);
                }
            }
            Msg::Graph(g) => {
                self.graph = g;
                self.graph_ready = true;
                for f in std::mem::take(&mut self.graph_then) {
                    f(self);
                }
            }
            Msg::Lsp { id, msg } => self.lsp_msg(id, msg),
        }
        self.after_edit();
    }

    fn fs_changed(&mut self, paths: Vec<PathBuf>) {
        let git_dir = self.root.join(".git");
        let mut git = false;
        let mut rels = Vec::new();
        let mut outside = Vec::new();
        let mut ours = Vec::new();
        for p in paths {
            git = true;
            if p.starts_with(&git_dir) {
                continue;
            }
            rels.push(self.rel(&p));
            ours.push(p.clone());
            let id = self.docs.iter().find(|d| d.d.path.as_deref() == Some(&p)).map(|d| d.d.id);
            if let Some(id) = id {
                self.sync_disk(id);
            } else {
                outside.push(p);
            }
        }
        if p_config(&ours) {
            self.reload_config();
        }
        let shown: Vec<PathBuf> = self
            .panes
            .iter()
            .flat_map(|p| &p.tabs)
            .filter_map(|t| if let Tab::Image(p, _) = t { Some(p.clone()) } else { None })
            .filter(|p| ours.contains(p))
            .collect();
        shown.into_iter().for_each(|p| self.load_image(p));
        self.hex_sync(&ours);
        self.note_changes(outside, false);
        for c in self.lsp.values_mut().filter(|_| !ours.is_empty()) {
            c.files_changed(&ours);
        }
        if !rels.is_empty()
            && let Some(g) = &self.grapher
        {
            let _ = g.send(graph::Cmd::Changed(rels));
        }
        if git {
            self.refresh_git();
        }
    }

    /// Açık belgeyi diskle karşılaştırır: temizse yeniler, değilse kullanıcıya sorar.
    pub fn sync_disk(&mut self, id: u64) {
        let Some(d) = self.doc_mut(id) else { return };
        if d.d.check_disk() != DiskState::Changed {
            return;
        }
        let Some(p) = d.d.path.clone() else { return };
        if d.d.is_dirty() {
            d.d.conflict = true;
        } else {
            let before = d.d.buffer.text();
            if let Err(e) = d.d.reload_from_disk() {
                self.say(Level::Bad, format!("{}: {e}", self.rel(&p)));
                return;
            }
            self.after_edit();
            self.snaps.entry(p.clone()).or_insert_with(|| Arc::new(before));
        }
        if self.quiet.is_none_or(|t| t < Instant::now()) {
            self.add_change(p, false);
        }
    }

    fn add_change(&mut self, path: PathBuf, deleted: bool) {
        self.changes.retain(|c| c.path != path);
        self.changes.insert(0, Change { path, at: Instant::now(), deleted });
        self.changes.truncate(500);
    }

    /// Açık olmayan dosyalardaki değişiklikler. Dizine girmemiş yeni dosya, tarama bitince değerlendirilir.
    fn note_changes(&mut self, paths: Vec<PathBuf>, scanned: bool) {
        let now = Instant::now();
        self.own.retain(|_, t| *t > now);
        if self.quiet.is_some_and(|t| t > now) {
            return;
        }
        for p in paths {
            // Tek dosya açıkken çevredeki dosyalar izlenmez.
            if self.empty
                || self.own.contains_key(&p)
                || p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".yont"))
            {
                continue;
            }
            let known = self.files.binary_search(&self.rel(&p)).is_ok();
            if known && p.is_file() {
                self.add_change(p, false);
            } else if known && !p.exists() {
                self.add_change(p, true);
            } else if !scanned && p.is_file() {
                self.maybe_new.push(p);
            }
        }
    }

    /// yont'un kendi yazdığı dosya dış değişiklik sayılmaz.
    pub fn mark_own(&mut self, p: &Path) {
        self.own.insert(p.into(), Instant::now() + Duration::from_secs(2));
    }
    pub fn mark_quiet(&mut self) {
        self.quiet = Some(Instant::now() + Duration::from_secs(3));
    }

    pub fn refresh_git(&mut self) {
        if self.empty {
            return;
        }
        if self.git_running {
            self.git_asked = true;
            return;
        }
        self.git_running = true;
        let (root, n) = (self.root.clone(), self.log_size);
        self.job(
            move || git::status(&root, n),
            |a, r| {
                a.git_running = false;
                match r {
                    Ok(s) => {
                        a.git_error = None;
                        a.git_letters = s.letters();
                        let head = |s: &Status| (s.log.first().cloned(), s.branch.clone());
                        let moved = a.git.as_ref().map(head) != Some(head(&s));
                        a.git = Some(s);
                        // Değişikliği commit edilen veya geri alınan dosya listeden düşer.
                        let letters = &a.git_letters;
                        let snaps = &a.snaps;
                        a.changes.retain(|c| {
                            letters.contains_key(&c.path) || snaps.contains_key(&c.path)
                        });
                        if moved {
                            for id in a.docs.iter().map(|d| d.d.id).collect::<Vec<_>>() {
                                a.load_base(id);
                            }
                        }
                    }
                    Err(e) => {
                        a.git = None;
                        a.git_letters.clear();
                        a.git_error = Some(e);
                    }
                }
                if std::mem::take(&mut a.git_asked) {
                    a.refresh_git();
                }
            },
        );
    }

    // ---- zamanlayıcı ----

    pub fn deadline(&self) -> Option<Instant> {
        let mut v: Vec<Instant> = self
            .toast
            .iter()
            .map(|t| t.2)
            .chain(self.recovery_due)
            .chain(self.run_deadline())
            .collect();
        if let Some(d) = self.outline_doc()
            && d.outline_at != d.d.buffer.version()
            && d.outline_at != u64::MAX
        {
            v.push(d.edited + Duration::from_millis(300));
        }
        for d in &self.docs {
            if d.base.is_some() && d.hunks_at != d.d.buffer.version() {
                v.push(d.edited + Duration::from_millis(200));
            }
            if d.lsp_at != 0 && d.lsp_at != d.d.buffer.version() {
                v.push(d.edited + Duration::from_millis(150));
            }
        }
        v.into_iter().min()
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.toast.as_ref().is_some_and(|t| t.2 <= now) {
            self.toast = None;
        }
        if self.recovery_due.is_some_and(|t| t <= now) {
            self.recovery_due = None;
            let root = self.root.clone();
            let mut err = None;
            for d in self.docs.iter_mut().filter(|d| d.d.needs_recovery()) {
                err = d.d.write_recovery(&root).err().or(err);
            }
            if let Some(e) = err {
                self.say(
                    Level::Bad,
                    f!(
                        "Kurtarma dosyası yazılamadı: {}",
                        "Could not write the recovery file: {}",
                        crate::document::io_text(&e)
                    ),
                );
            }
        }
        let mut jobs = Vec::new();
        for d in &mut self.docs {
            let v = d.d.buffer.version();
            if d.hunks_at != v
                && d.edited + Duration::from_millis(200) <= now
                && let Some(b) = &d.base
            {
                d.hunks_at = v;
                jobs.push((d.d.id, v, b.clone(), d.d.buffer.rope().clone()));
            }
        }
        for (id, v, base, rope) in jobs {
            self.job(
                move || git::hunks(&base, &rope.to_string()),
                move |a, h| {
                    if let Some(d) = a.doc_mut(id)
                        && d.d.buffer.version() == v
                    {
                        d.hunks = h;
                    }
                },
            );
        }
        self.lsp_flush(false);
        self.run_tick();
        self.update_outline();
    }

    /// Özet paneli açıkken özeti gösterilen belge.
    fn outline_doc(&self) -> Option<&Doc> {
        (self.side() && self.panel == Panel::Outline).then(|| self.doc(self.current()?)).flatten()
    }

    /// Panel açıksa ve metin durulduysa özeti arka planda yeniler.
    pub fn update_outline(&mut self) {
        let Some(d) = self.outline_doc() else { return };
        let (id, v) = (d.d.id, d.d.buffer.version());
        let first = d.outline_at == u64::MAX;
        if d.outline_at == v || (!first && d.edited + Duration::from_millis(300) > Instant::now()) {
            return;
        }
        let (rope, path) = (d.d.buffer.rope().clone(), d.d.path.clone().unwrap_or_default());
        let rule = self.pack_for(&crate::document::ext_of(&path)).and_then(|p| p.symbols.clone());
        self.doc_mut(id).unwrap().outline_at = v;
        // Sunucu listesi geldiyse eski sürümü, kurallarınkinden iyidir.
        let server = self.ask_symbols();
        if server && !first {
            return;
        }
        self.job(
            move || {
                let (p, t) = (path.to_string_lossy(), rope.to_string());
                match rule {
                    Some(r) => crate::outline::by_rule(&r, &t),
                    None => crate::outline::scan(&p, &t),
                }
            },
            move |a, o| {
                if let Some(d) = a.doc_mut(id)
                    && (!server || d.outline.is_empty())
                {
                    d.outline = o;
                }
            },
        );
    }

    // ---- oturum ----

    pub fn restore_session(&mut self) {
        if let Some(s) = self.state.sessions.get(&self.root).cloned() {
            self.restore(&s);
        }
    }

    /// Kaydedilmiş bölme ve sekmeleri açar. Silinmiş dosya sessizce atlanır.
    pub fn restore(&mut self, s: &Session) {
        let old = SavedPane {
            tabs: s
                .files
                .iter()
                .map(|(p, pos)| SavedTab { kind: "file".into(), path: Some(p.clone()), pos: *pos })
                .collect(),
            active: s.active,
        };
        let panes = if s.panes.is_empty() { std::slice::from_ref(&old) } else { &s.panes };
        let mut out = Vec::new();
        for sp in panes.iter().take(2) {
            let mut p = Pane { follow: true, ..Default::default() };
            for (i, st) in sp.tabs.iter().enumerate() {
                let file = st.path.as_deref().filter(|p| p.is_file());
                let tab = match (st.kind.as_str(), file) {
                    ("file" | "dosya", Some(f)) => self.load_doc(f).map(|id| {
                        if let Some(d) = self.doc_mut(id) {
                            d.d.buffer.set_caret(st.pos, false);
                        }
                        Tab::Doc { id, scroll: Scroll::default() }
                    }),
                    ("preview" | "onizleme", Some(f)) => {
                        self.load_doc(f).map(|id| Tab::Preview { id, scroll: 0 })
                    }
                    ("image" | "gorsel", Some(f)) => {
                        self.load_image(f.into());
                        Some(Tab::Image(f.into(), None))
                    }
                    ("hex", Some(f)) => self.make_hex(f, st.pos as u64),
                    ("graph" | "graf", _) => Some(Tab::Graph),
                    _ => None,
                };
                if let Some(t) = tab {
                    if i <= sp.active {
                        p.active = p.tabs.len();
                    }
                    p.tabs.push(t);
                }
            }
            if !p.tabs.is_empty() {
                out.push(p);
            }
        }
        if !out.is_empty() {
            self.pane = s.pane.min(out.len() - 1);
            self.panes = out;
            self.drawer = false;
        }
        if let Some((.., p)) = PANELS.iter().find(|x| x.0 == s.panel || x.1 == s.panel) {
            self.panel = *p;
        }
        self.sidebar = s.sidebar.unwrap_or(self.sidebar);
        if let Some(i) = self.current_path().and_then(|p| self.tree.reveal(&p)) {
            let l = self.lists.entry(Panel::Files).or_default();
            (l.sel, l.follow) = (i, true);
        }
    }

    /// Diske yazılacak düzen. Fark sekmeleri ve adsız metin saklanmaz.
    pub fn session(&self) -> Session {
        let tab = |t: &Tab| {
            let doc = |id: &u64| {
                let d = self.doc(*id)?;
                Some((d.d.path.clone()?, d.d.buffer.primary().head))
            };
            let (kind, path, pos) = match t {
                Tab::Doc { id, .. } => doc(id).map(|(p, n)| ("file", Some(p), n))?,
                Tab::Preview { id, .. } => doc(id).map(|(p, _)| ("preview", Some(p), 0))?,
                Tab::Image(p, _) => ("image", Some(p.clone()), 0),
                Tab::Hex(h) => ("hex", Some(h.f.path.clone()), h.pos as usize),
                Tab::Graph => ("graph", None, 0),
                Tab::View(_) => return None,
            };
            Some(SavedTab { kind: kind.into(), path, pos })
        };
        Session {
            panes: self
                .panes
                .iter()
                .map(|p| SavedPane {
                    active: p.tabs[..p.active.min(p.tabs.len())].iter().filter_map(tab).count(),
                    tabs: p.tabs.iter().filter_map(tab).collect(),
                })
                .collect(),
            pane: self.pane,
            panel: PANELS.iter().find(|x| x.2 == self.panel).unwrap().0.into(),
            sidebar: Some(self.sidebar),
            ..Default::default()
        }
    }

    pub fn save_session(&mut self) {
        if self.empty {
            return;
        }
        let (root, s) = (self.root.clone(), self.session());
        self.state.update(|x| {
            x.sessions.insert(root, s);
        });
    }

    /// Ayar dosyasını okur. Dosyada değişen tema, dil, minimap ve panel düzeni, menüden yapılan seçimin önüne geçer.
    pub fn load_config(&mut self) -> Option<String> {
        let (c, w) = Config::load();
        let (k, kw) = Keymap::new(&c.keys);
        let old = std::mem::replace(&mut self.cfg, c);
        self.keys = k;
        let w = self.load_packs().or(w);
        if old.theme != self.cfg.theme {
            self.state.update(|s| s.theme = None);
            let t = self.cfg.theme.clone();
            self.apply_theme(&t);
        }
        if old.language != self.cfg.language {
            self.state.update(|s| s.lang = None);
            crate::lang::set(&self.cfg.language);
        }
        if old.minimap != self.cfg.minimap {
            self.state.update(|s| s.minimap = None);
            self.minimap = self.cfg.minimap;
        }
        if old.full_screen_menu != self.cfg.full_screen_menu {
            self.state.update(|s| s.full_menu = None);
        }
        w.or_else(|| (!kw.is_empty()).then(|| kw.join(", ")))
    }

    pub fn reload_config(&mut self) {
        let w = self.load_config();
        self.cfg_rev += 1;
        match w {
            Some(w) => self.say(Level::Bad, w),
            None => self.say(Level::Good, s!("Ayarlar uygulandı", "Settings applied")),
        }
    }

    pub fn copy(&mut self, s: &str) {
        self.raw_out = self.clip.set(s).map(|b| format!("\x1b]52;c;{b}\x07"));
    }
}

fn p_config(paths: &[PathBuf]) -> bool {
    paths.iter().any(|p| crate::config::is_settings(p) || crate::packs::is_pack(p))
}

/// Windows'un `\\?\` önekini atar.
pub fn strip_unc(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.starts_with("UNC") => PathBuf::from(s),
        _ => p,
    }
}

/// Satır bazlı bir listeyi düzenlemeye göre kaydırır.
fn shift<T: Clone>(v: &mut Vec<T>, c: LineChange, empty: &T) {
    let at = (c.line + 1).min(v.len());
    if c.removed > c.added {
        v.drain(at..(at + c.removed - c.added).min(v.len()));
    } else {
        v.splice(at..at, std::iter::repeat_n(empty.clone(), c.added - c.removed));
    }
}
