//! Temaların ve dil paketlerinin yönetim listesi: ekleme, düzenleme, silme.

use super::overlay::{Item, Kind, Overlay, Picker};
use super::{Act, App, Level};
use crate::keymap::Command;
use crate::{config, f, packs, s, theme};
use std::path::{Path, PathBuf};

/// Klasördeki dosyalar, ada göre sıralı.
fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == ext))
        .collect();
    v.sort();
    v
}

/// Dosyada yazan `name` ya da eski `ad`; okunamıyorsa `None`.
fn own_name(p: &Path) -> Option<String> {
    let t: toml::Table = std::fs::read_to_string(p).ok()?.parse().ok()?;
    Some(t.get("name").or(t.get("ad"))?.as_str()?.to_string())
}

impl App {
    /// Kullanıcının temaları ve dil paketleri; hatalı dosyalar da düzeltilebilsin diye listelenir.
    pub fn manage_menu(&mut self) {
        let mut items = vec![
            Item::new(s!("+ Yeni tema…", "+ New theme…"), "", Act::Cmd(Command::AddTheme)),
            Item::new(
                s!("+ Yeni dil veya araç…", "+ New language or tool…"),
                "",
                Act::Cmd(Command::AddLanguage),
            ),
        ];
        let file = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let broken = |p: &Path| f!("⚠ okunamıyor · {}", "⚠ cannot be read · {}", file(p));
        for p in files(&theme::dir(), "toml") {
            let id = theme::id_of(&p);
            // Bozulan dosyanın son düzgün hâli bellekte kalır; durumu dosyaya bakarak söylenir.
            let ok = theme::valid(&p);
            let name = theme::find(&id).map_or(id.clone(), |t| t.name.into());
            let detail = match ok {
                false => broken(&p),
                true if id == self.theme.id => {
                    f!("{} · kullanımda", "{} · in use", file(&p))
                }
                true => file(&p),
            };
            items.push(Item::new(
                f!("Tema · {name}", "Theme · {name}"; name),
                detail,
                Act::ManageItem(p),
            ));
        }
        for p in files(&packs::dir(), "toml") {
            let name = own_name(&p);
            let detail = if name.is_some() { file(&p) } else { broken(&p) };
            let name = name.unwrap_or_else(|| {
                p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
            });
            items.push(Item::new(
                f!("Dil · {name}", "Language · {name}"; name),
                detail,
                Act::ManageItem(p),
            ));
        }
        for p in files(&packs::dir(), "sublime-syntax") {
            let name = file(&p);
            items.push(Item::new(
                f!("Renklendirme · {name}", "Highlighting · {name}"; name),
                "",
                Act::ManageItem(p),
            ));
        }
        let mut p = Picker::list(s!("Temalar ve diller", "Themes and languages"), items);
        p.kind = Kind::Manage;
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Listeden seçilen dosyayla yapılabilecekler.
    pub fn manage_item(&mut self, p: PathBuf) {
        let mut items = Vec::new();
        if theme::is_theme(&p)
            && let Some(t) = theme::find(&theme::id_of(&p))
        {
            items.push(Item::new(s!("Bu temayı kullan", "Use this theme"), "", Act::Theme(t.id)));
        }
        items.push(Item::new(s!("Düzenle", "Edit"), "", Act::Open(p.clone(), None)));
        items.push(Item::new(s!("Sil…", "Delete…"), "", Act::AskDelete(p.clone())));
        items.push(Item::new(
            s!("‹ Listeye dön", "‹ Back to the list"),
            "",
            Act::Cmd(Command::Manage),
        ));
        let title = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.overlay = Some(Overlay::Pick(Picker::list(&title, items)));
    }

    /// Açık temanın kopyasından yeni tema oluşturur, seçer ve düzenlemeye açar.
    pub fn new_theme(&mut self, name: &str) {
        let slug = packs::slug(name);
        if slug.is_empty() {
            return self.say(
                Level::Bad,
                s!("Adda harf ya da rakam olmalı", "The name needs a letter or digit"),
            );
        }
        let p = theme::dir().join(format!("{slug}.toml"));
        if !p.exists() {
            let text = theme::template(name, &self.theme, !crate::lang::en());
            if let Err(e) = config::write_atomic(&p, text.as_bytes()) {
                return self.say(
                    Level::Bad,
                    f!("Oluşturulamadı: {}", "Could not create: {}", crate::document::io_text(&e)),
                );
            }
            theme::load(&theme::dir());
            if let Some(t) = theme::find(&theme::id_of(&p)) {
                self.act(Act::Theme(t.id));
            }
        }
        self.open(&p, None);
    }

    /// Temaları diskten okur; açık temanın renkleri değiştiyse ekrana yansır.
    pub fn load_themes(&mut self) -> Option<String> {
        let bad = theme::load(&theme::dir());
        let id = self.theme.id;
        // Silinen temanın seçimi de unutulur; ayar dosyasındaki temaya dönülür.
        if theme::find(id).is_none() {
            self.state.update(|s| s.theme = None);
            let t = self.cfg.theme.clone();
            self.apply_theme(&t);
        } else {
            self.apply_theme(id);
        }
        (!bad.is_empty()).then(|| bad.join(" · "))
    }

    /// Dosya bir ayar, tema ya da dil paketi; değişince ayarlar yeniden yüklenir.
    pub fn is_config(p: &Path) -> bool {
        config::is_settings(p) || packs::is_pack(p) || theme::is_theme(p)
    }
}
