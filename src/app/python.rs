//! Python sürümü seçimi ve sanal ortamların arayüzü.

use super::overlay::{Ask, Item, Overlay, Picker};
use super::{Act, App, Level};
use crate::python::{self, Python};
use crate::run::{Env, quote};
use crate::{f, s};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Durum satırının bildiği Python; her çizimde diske bakılmaz.
pub struct Seen {
    /// Hangi klasör için arandığı.
    dir: PathBuf,
    /// Ne zaman arandığı.
    at: Instant,
    /// Bulunan yorumlayıcı.
    pub python: Option<Python>,
}

/// Uzantı Python dosyasına ait.
pub fn is_python(ext: &str) -> bool {
    matches!(ext, "py" | "pyi" | "pyw")
}

impl App {
    /// Python seçiminin hatırlandığı klasör.
    fn python_root(&self) -> PathBuf {
        if !self.empty {
            return self.root.clone();
        }
        let dir = self.current_path().and_then(|p| p.parent().map(Path::to_path_buf));
        dir.map_or_else(|| self.root.clone(), |d| python::project_of(&d, &crate::config::home()))
    }

    /// Kullanıcının bu çalışma alanı için seçtiği yorumlayıcı.
    pub fn python_chosen(&self) -> Option<PathBuf> {
        self.state.pythons.get(&self.python_root()).filter(|p| p.is_file()).cloned()
    }

    /// Açık dosyaya en yakın, projedeki sanal ortam.
    fn python_nearest(&self) -> Option<Python> {
        let root = self.python_root();
        let from = self.current_path().and_then(|p| p.parent().map(Path::to_path_buf));
        let from = from.filter(|d| d.starts_with(&root)).unwrap_or_else(|| root.clone());
        python::nearest(&from, &root)
    }

    /// Kullanılacak yorumlayıcı: seçilen, yoksa projedeki sanal ortam.
    pub fn python_path(&self) -> Option<PathBuf> {
        if self.far.link.is_some() {
            // Uzaktaki Python burada çalışmaz; yalnızca projedeki ortamın yolu bulunur.
            let env = [".venv", "venv"].map(|n| self.root.join(n));
            let has = |d: &&PathBuf| d.join("pyvenv.cfg").is_file();
            return env.iter().find(has).map(|d| d.join("bin/python"));
        }
        self.python_chosen()
            .or_else(|| self.python_nearest().filter(|p| p.missing.is_none()).map(|p| p.path))
    }

    /// Terminallere verilecek ortam değişkenleri.
    ///
    /// Kendiliğinden bulunan ortam yalnızca güvenilen klasörde öne alınır: yabancı bir projenin
    /// `.venv/bin` klasörü, terminale yazılan sıradan komutların yerine geçebilir.
    pub fn python_vars(&self) -> Vec<(String, OsString)> {
        if self.far.link.is_some() {
            return Vec::new();
        }
        let trusted = self.state.trusted.get(&self.root) == Some(&true);
        let p = self.python_chosen().or_else(|| self.python_path().filter(|_| trusted));
        p.map(|p| python::vars(&p, std::env::var_os("PATH"))).unwrap_or_default()
    }

    /// Bulunan ortamın terminalde de kullanılmasını ister mi diye sorar; sorduysa `true`.
    pub fn python_offer_terminal(&mut self) -> bool {
        if self.far.link.is_some() {
            return false;
        }
        // Güven sorusu yanıtlandıysa yeniden sorulmaz.
        let asked = self.state.trusted.contains_key(&self.root) || self.python_chosen().is_some();
        if asked || self.overlay.is_some() {
            return false;
        }
        let near = self.python_nearest().filter(|p| p.missing.is_none());
        let Some(p) = near else { return false };
        if self.state.pythons_declined.contains(&p.path) {
            return false;
        }
        let name = p.env.unwrap_or_default();
        self.confirm(
            f!(
                "{name} bulundu. Terminaldeki python ve pip bunu kullansın mı?\nProjeyi tanımıyorsan Hayır de.",
                "Found {name}. Should python and pip in the terminal use it?\nChoose No if you do not know this project."; name),
            vec![
                (s!("Kullan", "Use it"), Act::PythonTerminal(p.path.clone(), true)),
                (s!("Hayır", "No"), Act::PythonTerminal(p.path, false)),
            ],
        );
        true
    }

    /// Terminal sorusunun yanıtını saklar ve terminali açar.
    pub fn python_terminal(&mut self, path: PathBuf, yes: bool) {
        if yes {
            self.python_set(Some(path));
        } else {
            self.state.update(|s| {
                s.pythons_declined.insert(path);
            });
        }
        self.new_terminal(None);
    }

    /// Durum satırında gösterilecek yorumlayıcı; bilinmiyorsa arka planda sorulur.
    pub fn python_seen(&mut self) -> Option<Python> {
        if self.far.link.is_some() {
            return None;
        }
        let dir = self.current_path()?.parent()?.to_path_buf();
        let old = self.python.as_ref().filter(|s| s.dir == dir);
        if let Some(s) = old.filter(|s| s.at.elapsed() < Duration::from_secs(5)) {
            return s.python.clone();
        }
        let shown = old.and_then(|s| s.python.clone());
        self.python = Some(Seen { dir: dir.clone(), at: Instant::now(), python: shown.clone() });
        // Kendiliğinden bulunan ortam çalıştırılmaz; dosyasında ne yazıyorsa o gösterilir.
        let chosen = self.python_chosen();
        let near = self.python_nearest().filter(|_| chosen.is_none());
        let done = move |a: &mut App, p: Option<Python>| {
            if let Some(s) = a.python.as_mut().filter(|s| s.dir == dir) {
                s.python = p;
            }
        };
        self.job(
            move || {
                if near.is_some() {
                    return near;
                }
                let env = Env::system();
                let p = chosen.or_else(|| env.which("python3")).or_else(|| env.which("python"))?;
                python::inspect(&p)
            },
            done,
        );
        shown
    }

    /// Kurulu sürümleri arka planda bulup listeyi açar.
    pub fn python_menu(&mut self) {
        let (root, own) = (self.python_root(), self.python_chosen());
        let dir = self.current_path().and_then(|p| p.parent().map(Path::to_path_buf));
        if std::mem::replace(&mut self.python_busy, true) {
            return;
        }
        // Bildirim bütün alt çubuğu boyar; düğme görünüyorsa beklendiğini yalnızca o gösterir.
        let shown = self.current_doc().is_some_and(|d| is_python(&d.d.ext()));
        if !shown {
            self.say(Level::Info, s!("Python sürümleri aranıyor…", "Looking for Python versions…"));
        }
        self.job(
            move || {
                let mut v = Vec::new();
                let from = dir.filter(|d| d.starts_with(&root)).unwrap_or_else(|| root.clone());
                for d in from.ancestors().take_while(|d| d.starts_with(&root)) {
                    v.extend(python::envs(d));
                }
                v.extend(python::below(&root));
                let all = python::installed(&Env::system(), &crate::config::home());
                for p in all.into_iter().chain(own.as_deref().and_then(python::inspect)) {
                    if !v.iter().any(|x: &Python| x.path == p.path) {
                        v.push(p);
                    }
                }
                v
            },
            move |a, v| {
                a.python_busy = false;
                if !shown {
                    a.toast = None;
                }
                a.pythons = v;
                // Kullanıcı bu sırada başka bir kutu açtıysa üstüne gelinmez.
                if a.overlay.is_none() {
                    a.python_list();
                }
            },
        );
    }

    /// Bulunan sürümlerin listesi.
    fn python_list(&mut self) {
        let cur = self.python_path();
        let mut items: Vec<Item> = self
            .pythons
            .iter()
            .map(|p| {
                if let Some(base) = &p.missing {
                    let base = super::menus::short(base);
                    return Item::new(
                        p.label(),
                        f!("bozuk: {base} yok", "broken: {base} is missing"; base),
                        Act::PythonBroken(p.path.clone()),
                    );
                }
                let mark = if Some(&p.path) == cur.as_ref() { "✓" } else { " " };
                Item::new(
                    format!("{mark} {}", p.label()),
                    super::menus::short(&p.path),
                    Act::PythonSet(Some(p.path.clone())),
                )
            })
            .collect();
        if self.pythons.iter().any(|p| p.env.is_none()) {
            items.push(Item::new(
                s!("+ Sanal ortam oluştur…", "+ Create a virtual environment…"),
                "",
                Act::PythonNew,
            ));
        }
        items.push(Item::new(
            f!("Program yolunu gir: {}…", "Set the program path: {}…", "python"),
            "",
            Act::PythonAsk,
        ));
        if self.python_chosen().is_some() {
            items.push(Item::new(
                s!("Seçimi kaldır (kendiliğinden bul)", "Clear the choice (find automatically)"),
                "",
                Act::PythonSet(None),
            ));
        }
        self.overlay = Some(Overlay::Pick(Picker::list("Python", items)));
    }

    /// Bozuk ortam için yapılabilecekler: aynı sürümle onarmak ya da yenisini kurmak.
    pub fn python_broken(&mut self, exe: PathBuf) {
        let Some(env) = self.pythons.iter().find(|p| p.path == exe) else { return };
        let same = |p: &&Python| {
            p.missing.is_none()
                && p.env.is_none()
                && python::minor(&p.version) == python::minor(&env.version)
        };
        let mut items: Vec<Item> = self
            .pythons
            .iter()
            .filter(same)
            .map(|p| {
                Item::new(
                    f!("{} ile onar (paketler kalır)", "Repair with {} (packages stay)", p.label()),
                    super::menus::short(&p.path),
                    Act::PythonRepair(exe.clone(), p.path.clone()),
                )
            })
            .collect();
        let version = python::minor(&env.version).join(".");
        let title = if items.is_empty() {
            f!("Onarmak için Python {version} kurulmalı", "Install Python {version} to repair it"; version)
        } else {
            env.label()
        };
        items.push(Item::new(
            s!("+ Sanal ortam oluştur…", "+ Create a virtual environment…"),
            "",
            Act::PythonNew,
        ));
        self.overlay = Some(Overlay::Pick(Picker::list(&title, items)));
    }

    /// Ortamı arka planda onarır ve seçer.
    pub fn python_repair(&mut self, exe: PathBuf, base: PathBuf) {
        self.job(
            move || python::repair(&exe, &base),
            |a, r| match r {
                Ok(p) => a.python_set(Some(p)),
                Err(e) => {
                    a.say(Level::Bad, f!("Ortam onarılamadı: {e}", "Could not repair it: {e}"; e));
                }
            },
        );
    }

    /// Yeni ortamın hangi sürümle kurulacağını sorar.
    pub fn python_new(&mut self) {
        let v: Vec<&Python> = self.pythons.iter().filter(|p| p.env.is_none()).collect();
        if let [p] = v.as_slice() {
            let p = p.path.clone();
            return self.python_ask_name(p);
        }
        let items = v
            .into_iter()
            .map(|p| {
                Item::new(p.label(), super::menus::short(&p.path), Act::PythonName(p.path.clone()))
            })
            .collect();
        let title = s!("Sanal ortamın sürümü", "Version for the environment");
        self.overlay = Some(Overlay::Pick(Picker::list(title, items)));
    }

    /// Yeni ortamın adını sorar.
    pub fn python_ask_name(&mut self, base: PathBuf) {
        let root = self.python_root();
        let name = [".venv", ".venv2", ".venv3"].into_iter().find(|n| !root.join(n).exists());
        self.prompt(
            s!("Sanal ortamın adı", "Name of the environment"),
            name.unwrap_or(""),
            Ask::PythonEnv(base),
            &f!("{} içinde oluşturulur.", "Created in {}.", super::menus::short(&root)),
        );
    }

    /// Yorumlayıcının yolunu sorar.
    pub fn python_ask_path(&mut self) {
        let old = self.python_path().map(|p| p.display().to_string()).unwrap_or_default();
        self.prompt(
            &f!("{} programının yolu", "Path to {}", "python"),
            &old,
            Ask::PythonPath,
            s!(
                "Çalıştırılacak dosyanın tam yolu. Bu proje için hatırlanır.",
                "Full path of the executable. Remembered for this project."
            ),
        );
    }

    /// Ortamı arka planda oluşturur ve seçer.
    pub fn python_create(&mut self, base: PathBuf, name: &str) {
        let (root, name) = (self.python_root(), name.to_string());
        self.say(Level::Info, f!("{name} oluşturuluyor…", "Creating {name}…"; name));
        let dir = root.clone();
        self.job(
            move || python::create(&base, &dir, &name),
            move |a, r| match r {
                Ok(p) => {
                    a.python_set(Some(p.clone()));
                    a.python_offer_packages(&root, &p);
                }
                Err(e) => a.say(
                    Level::Bad,
                    f!("Ortam oluşturulamadı: {e}", "Could not create the environment: {e}"; e),
                ),
            },
        );
    }

    /// `requirements.txt` varsa yeni ortama kurmayı önerir.
    fn python_offer_packages(&mut self, root: &Path, exe: &Path) {
        let list = root.join("requirements.txt");
        if !list.is_file() || self.overlay.is_some() {
            return;
        }
        // PowerShell tırnaklı yolu ancak `&` ile çalıştırır.
        let call = if cfg!(windows) { "& " } else { "" };
        let cmd = format!(
            "{call}{} -m pip install -r {}",
            quote(&exe.to_string_lossy()),
            quote(&list.to_string_lossy())
        );
        self.confirm(
            s!(
                "requirements.txt içindeki paketler yeni ortama kurulsun mu?",
                "Install the packages in requirements.txt into the new environment?"
            ),
            vec![(s!("Kur", "Install"), Act::RunInTerminal(cmd)), (s!("Hayır", "No"), Act::None)],
        );
    }

    /// Yorumlayıcıyı seçer; dil sunucusu ve sonraki terminaller onu kullanır.
    pub fn python_set(&mut self, path: Option<PathBuf>) {
        if let Some(p) = path.as_ref().filter(|p| !p.is_file()) {
            let p = super::menus::short(p);
            return self.say(Level::Bad, f!("Dosya bulunamadı: {}", "File not found: {}", p));
        }
        let root = self.python_root();
        self.state.update(|s| match path {
            Some(p) => {
                s.pythons.insert(root, p);
            }
            None => {
                s.pythons.remove(&root);
            }
        });
        self.python = None;
        self.python_restart_server();
        self.say(
            Level::Good,
            s!(
                "Python seçildi. Açık terminaller eskisini kullanır, yenileri bunu.",
                "Python selected. Open terminals keep the old one, new ones use this."
            ),
        );
    }

    /// Python dil sunucusunu yeni yorumlayıcıyla yeniden başlatır.
    fn python_restart_server(&mut self) {
        let docs: Vec<(u64, PathBuf)> = self
            .docs
            .iter()
            .filter(|d| matches!(d.d.ext().as_str(), "py" | "pyi"))
            .filter_map(|d| Some((d.d.id, d.d.path.clone()?)))
            .collect();
        for (_, p) in &docs {
            if let Some((key, ..)) = self.lsp_key(p) {
                self.lsp.remove(&key);
                self.lsp_fails.remove(&key);
            }
            self.problems.remove(p);
        }
        for (id, _) in docs {
            self.lsp_open(id);
        }
    }
}
