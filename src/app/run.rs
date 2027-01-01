//! ▶ Çalıştır düğmesinin arayüzü: seçim, kaydetme sorusu, program yolu ve çalışan süreç.

use super::layout;
use super::overlay::{Ask, Item, Kind, Overlay, Picker};
use super::{Act, App, Focus, Level};
use crate::config;
use crate::document::ext_of;
use crate::run::{self, Choice, Target};
use crate::terminal::{self, Terminal};
use crate::{f, s};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Proje için hatırlanan komut.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Yer tutuculu komut.
    pub cmd: String,
    /// Aracın adı.
    pub tool: String,
    /// Aracın yolu.
    pub program: Option<PathBuf>,
    /// Çalışacağı klasör.
    pub dir: PathBuf,
}

/// Çalıştır'ın terminaldeki süreci.
pub struct Running {
    /// Sürecin terminali.
    pub term: u64,
    /// Başladığı an.
    start: Instant,
    /// Bittiyse çıkış kodu.
    pub code: Option<u32>,
    /// Durdurma istendiyse zorla kapatma zamanı.
    kill_at: Option<Instant>,
    /// Hata ayıklanarak başlatıldı.
    pub debug: bool,
    /// Sekmede program yok; yalnızca çıktıya yer açar.
    pub idle: bool,
}

impl App {
    /// Çalıştır'ın süreci sürüyor.
    pub fn is_running(&self) -> bool {
        self.debugging() || self.running.as_ref().is_some_and(|r| r.code.is_none())
    }

    /// Çalışıyorsa durdurur; değilse hatırlanan komutu çalıştırır ya da seçtirir.
    pub fn run_button(&mut self) {
        if self.is_running() {
            return self.run_stop();
        }
        let Some(t) = self.run_find() else { return };
        let old = self.state.runs.get(&t.key).cloned();
        if let Some(mut s) = old.filter(|s| self.run_fits(&t, s)) {
            self.run_refresh(&mut s);
            return self.run_ask(s, false);
        }
        // HTML dosyası çalışmaz, tarayıcıda açılır.
        if t.choices.is_empty()
            && let Some(p) = self.current_path()
            && matches!(crate::document::ext_of(&p).as_str(), "html" | "htm" | "svg")
        {
            return self.open_external(&p);
        }
        self.run_pick(t);
    }

    /// Python sonradan seçildiyse ya da eskisi silindiyse hatırlanan komut yenisini kullanır.
    /// Hatırlanan komut açık dosyaya uyuyor mu. Dosyayı kullanan komut başka dildeki dosyada geçersizdir.
    pub fn run_fits(&self, t: &Target, s: &Saved) -> bool {
        if crate::asm::of_command(&s.cmd).is_some() {
            return self.current_path().is_some_and(|p| crate::asm::is_asm(&ext_of(&p)));
        }
        let own = s.tool.is_empty() || !s.cmd.contains("{file}");
        own || t.choices.iter().any(|c| c.tool == s.tool && c.cmd == s.cmd)
    }

    /// Assembly'nin derleme komutu da dosyanın bugünkü metnine göre yeniden kurulur.
    pub fn run_refresh(&self, s: &mut Saved) {
        if let (Some(a), Some(p)) = (crate::asm::of_command(&s.cmd), self.current_path()) {
            let env = self.tools_env();
            if let Some((_, tool, cmd)) = crate::asm::choices(&p, Some(&a.id), &env).pop() {
                s.program = env.which(&tool);
                (s.tool, s.cmd) = (tool, cmd);
            }
        }
        if s.tool == "python" {
            let old = s.program.take().filter(|p| p.is_file());
            s.program = self.python_chosen().or(old).or_else(|| self.python_path());
        }
    }

    /// Seçim listesini her durumda açar.
    pub fn run_choose_again(&mut self) {
        if let Some(t) = self.run_find() {
            self.run_pick(t);
        }
    }

    /// Açık dosyanın projesini ve seçeneklerini bulur.
    pub fn run_find(&mut self) -> Option<Target> {
        let file = self.current_path();
        let root = (!self.empty).then(|| self.root.clone());
        let asm = file.as_deref().and_then(|p| self.asm_chosen(p));
        let env = run::Env { python: self.python_path(), asm, ..self.tools_env() };
        let t = run::find(file.as_deref(), root.as_deref(), &self.packs, &env);
        let Some(mut t) = t.or_else(|| {
            let dir = root.or_else(|| file.as_deref()?.parent().map(Path::to_path_buf))?;
            Some(Target { key: dir.clone(), dir, choices: Vec::new() })
        }) else {
            self.say(
                Level::Info,
                s!("Önce bir dosya veya klasör aç", "Open a file or folder first"),
            );
            return None;
        };
        // Elle girilmiş program yolu, aynı aracı kullanan projelerde ilk seçenektir.
        let mut own = Vec::new();
        for c in &mut t.choices {
            match self.state.programs.get(&c.tool).filter(|p| p.is_file()) {
                Some(p) if c.program.is_none() => c.program = Some(p.clone()),
                Some(p) if c.program.as_ref() != Some(p) => {
                    let c = Choice { program: Some(p.clone()), ..c.clone() };
                    if !own.contains(&c) {
                        own.push(c);
                    }
                }
                _ => {}
            }
        }
        t.choices.splice(0..0, own);
        t.choices.dedup();
        Some(t)
    }

    /// Çalıştırma seçeneklerini listeler.
    fn run_pick(&mut self, t: Target) {
        let needs = |c: &Choice| c.cmd.contains("{program}");
        let file = self.current_path();
        let mut items: Vec<Item> = t
            .choices
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let note = match &c.program {
                    Some(p) => super::menus::short(p),
                    None if needs(c) => {
                        let text = s!("kurulu değil", "not installed");
                        match crate::tools::install(&c.tool) {
                            Some(cmd) => format!("{text} · {cmd}"),
                            None => text.into(),
                        }
                    }
                    None => String::new(),
                };
                Item::new(run::label(c, file.as_deref()), note, Act::RunChoice(i))
            })
            .collect();
        for i in self.debug_choices(&t) {
            let l = run::label(&t.choices[i], file.as_deref());
            items.push(Item::new(
                f!("Hata ayıkla · {l}", "Debug · {l}"; l),
                "",
                Act::DebugChoice(i),
            ));
        }
        let mut seen: Vec<&str> = Vec::new();
        for (i, c) in t.choices.iter().enumerate().filter(|(_, c)| needs(c)) {
            if !seen.contains(&c.tool.as_str()) {
                seen.push(&c.tool);
                items.push(Item::new(
                    f!("Program yolunu gir: {}…", "Set the program path: {}…", c.tool),
                    "",
                    Act::RunProgram(i),
                ));
            }
        }
        let title = f!("Çalıştır: {}", "Run: {}", super::shell::name(&t.dir));
        self.run_target = Some(t);
        let mut p = Picker::list(&title, items);
        p.kind = Kind::Run;
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Listedeki seçeneği çalıştırır; programı bulunamadıysa yolunu sorar.
    pub fn run_choice(&mut self, i: usize) {
        let Some(t) = &self.run_target else { return };
        let Some(c) = t.choices.get(i).cloned() else { return };
        if c.program.is_none() && c.cmd.contains("{program}") {
            return self.tool_missing(&c.tool, Some(i));
        }
        let key = t.key.clone();
        self.run_remember(key, Saved { cmd: c.cmd, tool: c.tool, program: c.program, dir: c.dir });
    }

    /// Listeye elle yazılmış komut.
    pub fn run_custom(&mut self, cmd: String) {
        let Some(t) = &self.run_target else { return };
        let (key, dir) = (t.key.clone(), t.dir.clone());
        self.run_remember(key, Saved { cmd, dir, ..Default::default() });
    }

    /// Seçimi proje için saklayıp çalıştırır.
    fn run_remember(&mut self, key: PathBuf, s: Saved) {
        let v = s.clone();
        self.state.update(|x| {
            x.runs.insert(key, v);
        });
        self.run_ask(s, false);
    }

    /// Kurulu olmayan aracı söyler, kurma komutunu kopyalatır. `choice` çalıştırma seçeneğinin
    /// sırasıdır: araç başka yerdeyse yolu yazılabilir.
    pub fn tool_missing(&mut self, name: &str, choice: Option<usize>) {
        if let Some(h) = self.far.link.as_ref().map(|l| l.host.clone()) {
            let label = name;
            return self.say(
                Level::Bad,
                f!("{label} {h} üzerinde kurulu değil", "{label} is not installed on {h}"; label, h),
            );
        }
        let Some(cmd) = crate::tools::install(name) else {
            return match choice {
                Some(i) => self.run_ask_program(i),
                None => self.say(Level::Bad, crate::tools::missing(name)),
            };
        };
        let label = name;
        let text = f!("{label} kurulu değil", "{label} is not installed"; label);
        let text = format!("{text}.\n\n{cmd}\n\n{}", crate::tools::after());
        let mut buttons = vec![(s!("Komutu kopyala", "Copy the command"), Act::CopyText(cmd))];
        buttons.extend(choice.map(|i| (s!("Yolunu yaz…", "Enter its path…"), Act::RunProgram(i))));
        buttons.push((s!("Vazgeç", "Cancel"), Act::None));
        self.confirm(text.trim_end().to_string(), buttons);
    }

    /// Seçeneğin program yolunu sorar.
    pub fn run_ask_program(&mut self, i: usize) {
        let Some(c) = self.run_target.as_ref().and_then(|t| t.choices.get(i)) else { return };
        let old = c.program.as_ref().or(self.state.programs.get(&c.tool));
        let old = old.map(|p| p.display().to_string()).unwrap_or_default();
        let title = f!("{} programının yolu", "Path to {}", c.tool);
        self.prompt(
            &title,
            &old,
            Ask::Program(i),
            s!(
                "Çalıştırılacak dosyanın tam yolu. Bu proje için hatırlanır.",
                "Full path of the executable. Remembered for this project."
            ),
        );
    }

    /// Yazılan program yolunu saklayıp seçeneği çalıştırır.
    pub fn run_set_program(&mut self, i: usize, path: PathBuf) {
        if !path.is_file() {
            self.say(
                Level::Bad,
                f!("Dosya bulunamadı: {}", "File not found: {}", super::menus::short(&path)),
            );
            return self.run_ask_program(i);
        }
        let Some(c) = self.run_target.as_mut().and_then(|t| t.choices.get_mut(i)) else { return };
        c.program = Some(path.clone());
        let tool = c.tool.clone();
        self.state.update(|s| {
            s.programs.insert(tool, path);
        });
        self.run_choice(i);
    }

    /// Projede kaydedilmemiş dosya varsa sorar, yoksa hemen çalıştırır.
    pub fn run_ask(&mut self, s: Saved, debug: bool) {
        self.debug.next = debug;
        let cur = self.current();
        let dirty: Vec<String> = self
            .docs
            .iter()
            .filter(|d| d.d.is_dirty())
            .filter(|d| {
                Some(d.d.id) == cur || d.d.path.as_ref().is_some_and(|p| p.starts_with(&s.dir))
            })
            .map(|d| d.d.name())
            .collect();
        self.run_next = Some(s);
        if dirty.is_empty() {
            return self.run_go(false);
        }
        self.confirm(
            f!("Kaydedilmemiş dosya var:\n{}", "There are unsaved files:\n{}", dirty.join("\n")),
            vec![
                (s!("Kaydet ve çalıştır", "Save and run"), Act::RunGo(true)),
                (s!("Kaydetmeden çalıştır", "Run without saving"), Act::RunGo(false)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Gradle komutunu uygun JDK ile başlatır. Program açan görevde, kaydedilen değişikliği
    /// aktaracak yardımcıyı da ekler.
    fn gradle_start(&mut self, cmd: String, dir: PathBuf) {
        // Uygun kit yoksa Gradle anlaşılmaz bir hatayla düşerdi.
        match crate::java::for_gradle(&dir) {
            Ok(j) => {
                let home = j.map(|j| ("JAVA_HOME".to_string(), j.home.into()));
                self.run_env = home.into_iter().collect();
            }
            Err(e) => return self.say(Level::Bad, e),
        }
        let task = cmd.split_whitespace().next_back().unwrap_or("").to_string();
        if !crate::debug::java_task(&task) || task == "test" {
            return self.run_start(&cmd, &dir);
        }
        self.mixin_warn(&dir, &cmd);
        let at = dir.clone();
        let make = move || crate::hotswap::prepare(&crate::java::tools(&at).ok_or("JDK")?);
        self.job(make, move |a, swap| {
            let mut cmd = cmd;
            let swap = swap.ok();
            if let Some((more, var)) = swap.as_ref().map(crate::hotswap::Swap::gradle) {
                more.iter().for_each(|m| cmd += &format!(" {}", run::quote(m)));
                a.run_env.push(var);
            }
            a.run_start(&cmd, &dir);
            a.hot_begin(swap);
        });
    }

    /// Başlayan programa kaydedilen sınıfların aktarılacağını hatırlar.
    pub fn hot_begin(&mut self, swap: Option<crate::hotswap::Swap>) {
        self.hot = swap.filter(|_| self.running.is_some()).map(std::sync::Arc::new);
    }

    /// Kaydedilen Java dosyasını çalışan programa aktarır.
    pub fn hot_saved(&mut self, file: &Path) {
        let java = file.extension().is_some_and(|e| e == "java");
        let Some(swap) = self.hot.clone().filter(|_| java) else { return };
        let file = file.to_path_buf();
        self.job(
            move || crate::hotswap::apply(&swap.dir, &file),
            move |a, r| match r {
                Some(Ok(crate::hotswap::Done::Applied)) => {
                    a.java_changed();
                    let m = s!(
                        "Değişiklik çalışan programa aktarıldı",
                        "The change was applied to the running program"
                    );
                    a.say(Level::Good, m);
                }
                Some(Ok(crate::hotswap::Done::Later)) => a.say(
                    Level::Good,
                    s!(
                        "Derlendi; sınıf ilk kullanıldığında yeni hâliyle yüklenecek",
                        "Compiled; the class will load with the change when it is first used"
                    ),
                ),
                Some(Err(e)) => a.say(Level::Bad, e),
                None => {}
            },
        );
    }

    /// Mod açılmadan önce mixin listesindeki uyuşmazlığı söyler.
    pub fn mixin_warn(&mut self, dir: &Path, cmd: &str) {
        if !cmd.contains("run") {
            return;
        }
        let c = crate::mods::check(dir);
        let list = |v: &[String]| v.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        if !c.missing.is_empty() {
            let l = list(&c.missing);
            self.say(
                Level::Bad,
                f!("Mixin listesinde yazan sınıf bulunamadı: {l}", "Listed mixin class not found: {l}"; l),
            );
        } else if !c.unlisted.is_empty() {
            let l = list(&c.unlisted);
            self.say(
                Level::Bad,
                f!("Mixin listeye eklenmemiş, uygulanmaz: {l}", "Mixin is not in the list and will not apply: {l}"; l),
            );
        }
    }

    /// Bekleyen komutu başlatır; `save` ise önce kaydeder.
    pub fn run_go(&mut self, save: bool) {
        let Some(s) = self.run_next.take() else { return };
        if save {
            let cur = self.current();
            let ids: Vec<u64> = self
                .docs
                .iter()
                .filter(|d| d.d.is_dirty())
                .filter(|d| {
                    Some(d.d.id) == cur || d.d.path.as_ref().is_some_and(|p| p.starts_with(&s.dir))
                })
                .map(|d| d.d.id)
                .collect();
            // Kaydedilemeyen dosya varsa eski hâli çalıştırılmaz.
            if !ids.into_iter().all(|i| self.save(i, false)) {
                return;
            }
        }
        if self.debug.next {
            return self.debug_begin(&s);
        }
        let file = self.current_path();
        let asm = crate::asm::of_command(&s.cmd);
        if let Some(e) = asm.and_then(|_| crate::asm::missing(&s.cmd, &self.tools_env())) {
            return self.tool_missing(&e, None);
        }
        // Yükleme ve monitör, seri monitörde seçilen kapıyı kullanır.
        let cmd = s.cmd.replace("{port}", &self.serial_target());
        match run::expand(&cmd, s.program.as_deref(), &s.tool, file.as_deref(), &s.dir) {
            Some(c) => {
                if s.tool == "gradle" && self.far.link.is_none() {
                    return self.gradle_start(c, s.dir);
                }
                self.run_start(&c, &s.dir);
            }
            None => self.say(
                Level::Bad,
                s!("Bu komut açık bir dosya ister", "This command needs an open file"),
            ),
        }
    }

    /// Komutu Çalıştır'ın terminal sekmesinde başlatır.
    pub fn run_start(&mut self, cmd: &str, dir: &Path) {
        let _ = std::fs::create_dir_all(config::cache_dir());
        let mut env = self.python_vars();
        env.append(&mut self.run_env);
        let title = format!("▶ {}", super::shell::name(dir));
        let r = if cfg!(windows) {
            // cmd'nin tırnak kuralları iç içe komutta bozulur; betik dosyası bundan etkilenmez.
            let bat = config::cache_dir().join("run.bat");
            let text = format!("@echo off\r\nchcp 65001 >nul\r\n{}\r\n", cmd.replace('%', "%%"));
            std::fs::write(&bat, text).map_err(|e| e.to_string()).and_then(|()| {
                self.run_spawn("cmd.exe", &["/C", &bat.to_string_lossy()], dir, &env, title)
            })
        } else {
            let shell = self.cfg.shell.clone().unwrap_or_else(terminal::default_shell);
            self.run_spawn(&shell, &["-c", cmd], dir, &env, title)
        };
        match r {
            Ok(()) => {
                let shown = self.far.link.as_ref().map_or(cmd.to_string(), |l| l.text(cmd));
                if let Some(t) = self.terms.last_mut() {
                    t.note(&format!("\x1b[2m$ {shown}\x1b[0m\r\n"));
                }
            }
            Err(e) => self.say(Level::Bad, f!("Çalıştırılamadı: {e}", "Could not run: {e}"; e)),
        }
    }

    /// Programı Çalıştır'ın sekmesinde açar; önceki çalıştırmanın sekmesi kapanır.
    pub fn run_spawn(
        &mut self,
        program: &str,
        args: &[&str],
        dir: &Path,
        env: &[(String, std::ffi::OsString)],
        title: String,
    ) -> Result<(), String> {
        if let Some(r) = self.running.take() {
            self.drop_term(r.term);
        }
        let id = self.id();
        let size = if self.term_area.width > 0 {
            (self.term_area.height, self.term_area.width)
        } else {
            (10, 80)
        };
        let mut t = Terminal::spawn(id, program, args, dir, env, size, self.tx.clone())?;
        t.set_colors(self.theme.fg, self.theme.deep);
        t.fixed = Some(title);
        self.terms.push(t);
        self.term = self.terms.len() - 1;
        (self.term_open, self.drawer) = (true, false);
        // Kısa pencerede terminal editörü örter ve yalnızca odaktayken görünür.
        if self.vertical() && self.size.1 < layout::SHORT {
            self.focus = Focus::Terminal;
        }
        self.running = Some(Running {
            term: id,
            start: Instant::now(),
            code: None,
            kill_at: None,
            debug: false,
            idle: false,
        });
        Ok(())
    }

    /// Hata ayıklanan program bitti: sonucu terminale yazar, içinde program olmayan sekmeyi boşaltır.
    pub fn console_end(&mut self, code: u32) {
        let Some((id, idle)) = self.running.as_ref().map(|r| (r.term, r.idle)) else { return };
        self.run_ended(id, code);
        if let Some(t) = self.terms.iter_mut().find(|t| t.id == id && idle) {
            t.force_kill();
        }
    }

    /// Terminaldeki süreç bitti. Çalıştır'ın sekmesi çıktısıyla kalır, ötekiler kapanır.
    pub fn term_exit(&mut self, id: u64, code: u32) {
        let own = self.running.as_ref().is_some_and(|r| r.term == id);
        let first = self.run_ended(id, code);
        if !own {
            return self.drop_term(id);
        }
        self.debug_term_gone(id, code);
        if first {
            self.debug_built(code);
        }
    }

    /// Önce Ctrl+C; 3 saniyede bitmezse zorla kapatılır. İkinci basış beklemeden kapatır.
    pub fn run_stop(&mut self) {
        if self.debugging() {
            return self.debug_stop();
        }
        let Some(r) = self.running.as_mut().filter(|r| r.code.is_none()) else { return };
        let Some(t) = self.terms.iter_mut().find(|t| t.id == r.term) else { return };
        if r.kill_at.is_some() {
            r.kill_at = None;
            return t.force_kill();
        }
        t.write(vec![3]);
        r.kill_at = Some(Instant::now() + Duration::from_secs(3));
    }

    /// Durdurulan sürecin zorla kapatılacağı an.
    pub fn run_deadline(&self) -> Option<Instant> {
        self.running.as_ref()?.kill_at
    }

    /// Süresi dolan süreci zorla kapatır.
    pub fn run_tick(&mut self) {
        if self.run_deadline().is_some_and(|t| t <= Instant::now()) {
            let r = self.running.as_mut().unwrap();
            r.kill_at = None;
            if let Some(t) = self.terms.iter_mut().find(|t| t.id == r.term) {
                t.force_kill();
            }
        }
    }

    /// Süreç bitti: sekme çıktısıyla kalır. Çalıştır'a ait değilse `false`.
    pub fn run_ended(&mut self, id: u64, code: u32) -> bool {
        let Some(r) = self.running.as_mut().filter(|r| r.term == id && r.code.is_none()) else {
            return false;
        };
        (r.code, r.kill_at) = (Some(code), None);
        let secs = r.start.elapsed().as_secs_f32();
        let time = f!("{} sn", "{} s", format!("{secs:.1}").replace('.', s!(",", ".")));
        let (text, color) = if code == 0 {
            (f!("Bitti · {time}", "Finished · {time}"; time), 32)
        } else {
            (f!("Hata kodu {code} · {time}", "Exit code {code} · {time}"; code, time), 31)
        };
        let again = s!("Enter yeniden çalıştırır", "Enter runs it again");
        if let Some(t) = self.terms.iter_mut().find(|t| t.id == id) {
            t.exited = true;
            t.note(&format!("\r\n\x1b[{color}m{text}\x1b[0m \x1b[2m· {again}\x1b[0m"));
        }
        true
    }

    /// Terminal sekmesini kaldırır.
    pub fn drop_term(&mut self, id: u64) {
        self.terms.retain(|t| t.id != id);
        if self.running.as_ref().is_some_and(|r| r.term == id) {
            self.running = None;
        }
        self.term = self.term.min(self.terms.len().saturating_sub(1));
        if self.terms.is_empty() {
            self.term_open = false;
            if self.focus == Focus::Terminal {
                self.focus = Focus::Editor;
            }
        }
    }

    // ---- dil paketleri ----

    /// Dil paketlerini okur; hatalı olanların açıklamasını döndürür.
    pub fn load_packs(&mut self) -> Option<String> {
        let (p, bad) = crate::packs::load(&crate::packs::dir());
        crate::packs::apply(&p, &mut self.cfg);
        self.packs = p.into();
        // Açık dosyaların renklendirmesi yeni pakete geçer.
        for id in self.docs.iter().map(|d| d.d.id).collect::<Vec<_>>() {
            self.refresh_syntax(id);
        }
        (!bad.is_empty()).then(|| bad.join(" · "))
    }

    /// Uzantının dil paketi.
    pub fn pack_for(&self, ext: &str) -> Option<&crate::packs::Pack> {
        self.packs.iter().find(|p| p.has_ext(ext))
    }

    /// Yeni paketin örnek dosyasını oluşturup açar.
    pub fn new_pack(&mut self, name: &str) {
        let p = crate::packs::dir().join(format!("{}.toml", crate::packs::slug(name)));
        if !p.exists()
            && let Err(e) = config::write_atomic(
                &p,
                crate::packs::template(name, !crate::lang::en()).as_bytes(),
            )
        {
            return self.say(
                Level::Bad,
                f!("Oluşturulamadı: {}", "Could not create: {}", crate::document::io_text(&e)),
            );
        }
        self.open(&p, None);
    }
}
