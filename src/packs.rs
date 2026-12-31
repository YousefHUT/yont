//! Dil paketleri: kullanıcının kendi dilini ya da aracını tanıttığı `languages/*.toml` dosyaları.
//!
//! Paket yalnızca veridir. İçindeki komut, kullanıcı Çalıştır listesinden seçmeden çalışmaz; paketler açılan
//! projeden değil yalnızca kullanıcının ayar klasöründen okunur.

use crate::config::{self, LangConfig};
use crate::{f, syntax};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Bir dil ya da aracın tanımı. Takma adlar 0.5 ve öncesinin Türkçe anahtarlarıdır.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pack {
    /// Menülerde görünen ad.
    #[serde(alias = "ad")]
    pub name: String,
    /// Dile ait dosya uzantıları.
    #[serde(alias = "uzantilar")]
    pub extensions: Vec<String>,
    /// Proje klasörünü tanıtan dosya adları; `*.uzanti` da olur.
    #[serde(alias = "isaretler")]
    pub markers: Vec<String>,
    /// Derleyici ya da yorumlayıcının adı veya yolu.
    pub program: Option<String>,
    /// Satır yorumunu başlatan işaret.
    #[serde(alias = "yorum")]
    pub comment: Option<String>,
    /// Girinti genişliği.
    #[serde(alias = "girinti")]
    pub indent: Option<usize>,
    /// Boşluk yerine sekme karakteri kullanılır.
    #[serde(alias = "sekme")]
    pub tabs: Option<bool>,
    /// Dil sunucusunun komutu ve argümanları.
    #[serde(alias = "sunucu")]
    pub server: Vec<String>,
    /// Aynı klasördeki `.sublime-syntax` dosyası.
    #[serde(alias = "sozdizimi")]
    pub syntax: Option<String>,
    /// Özet paneli için düzenli ifade; son grup tanımın adıdır.
    #[serde(alias = "tanimlar")]
    pub symbols: Option<String>,
    /// Çalıştır listesine eklenecek komutlar.
    #[serde(alias = "calistir")]
    pub run: Vec<Step>,
}

/// Pakette tanımlı bir çalıştırma seçeneği.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Listede görünen ad.
    #[serde(alias = "ad", default)]
    pub name: String,
    /// Yer tutuculu komut.
    #[serde(alias = "komut")]
    pub command: String,
}

impl Pack {
    /// Uzantı bu dile ait; nokta ve harf büyüklüğü önemsizdir.
    pub fn has_ext(&self, ext: &str) -> bool {
        self.extensions.iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(ext))
    }
}

/// Dil paketlerinin klasörü.
pub fn dir() -> PathBuf {
    let new = config::config_path().with_file_name("languages");
    let old = new.with_file_name("diller");
    // 0.5 ve öncesinin klasörü yerinde kalır; kullanıcı onu bağ olarak yedekliyor olabilir.
    if old.is_dir() && !new.exists() { old } else { new }
}

/// Dosya bir dil paketi ya da onun renklendirme dosyası.
pub fn is_pack(p: &Path) -> bool {
    in_dir(&dir(), p)
}

/// Klasör ya da içindeki dosya bağ (symlink) olsa da tanınır.
pub fn in_dir(dir: &Path, p: &Path) -> bool {
    let (Some(name), Some(parent)) = (p.file_name(), p.parent()) else { return false };
    p.extension().is_some_and(|e| e == "toml" || e == "sublime-syntax")
        && (config::same(parent, dir) || config::same(&dir.join(name), p))
}

/// Paketleri okur; hatalı dosya atlanır ve bildirilir.
pub fn load(dir: &Path) -> (Vec<Pack>, Vec<String>) {
    let (mut packs, mut bad, mut colors) = (Vec::new(), Vec::new(), Vec::new());
    let Ok(rd) = std::fs::read_dir(dir) else { return (packs, bad) };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    for p in files {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let read = std::fs::read_to_string(&p).map_err(|e| e.to_string());
        let pack =
            read.and_then(|s| toml::from_str::<Pack>(&s).map_err(|e| e.message().to_string()));
        let pack = match pack {
            Ok(k) if k.name.trim().is_empty() => {
                bad.push(f!("{name}: `name` eksik", "{name}: `name` is missing"; name));
                continue;
            }
            Ok(k) => k,
            Err(e) => {
                bad.push(format!("{name}: {e}"));
                continue;
            }
        };
        if let Some(r) = &pack.symbols
            && let Err(e) = regex::Regex::new(r)
        {
            bad.push(format!("{name}: {}", e.to_string().lines().last().unwrap_or("")));
        }
        if let Some(s) = &pack.syntax {
            match std::fs::read_to_string(dir.join(s)) {
                Ok(t) => colors.push((pack.extensions.clone(), t, s.clone())),
                Err(e) => bad.push(format!("{s}: {}", crate::document::io_text(&e))),
            }
        }
        packs.push(pack);
    }
    bad.extend(syntax::set_user(colors));
    (packs, bad)
}

/// Paketlerin girinti ve sunucu ayarlarını, kullanıcının ayar dosyasındakileri ezmeden ekler.
pub fn apply(packs: &[Pack], cfg: &mut config::Config) {
    for p in packs {
        for e in p.extensions.iter().map(|e| e.trim_start_matches('.').to_lowercase()) {
            if p.indent.is_some() || p.tabs.is_some() {
                cfg.languages
                    .entry(e.clone())
                    .or_insert(LangConfig { indent: p.indent, tabs: p.tabs });
            }
            if !p.server.is_empty() {
                cfg.servers.entry(e).or_insert_with(|| p.server.clone());
            }
        }
    }
}

/// Addan dosya adı üretir: harf ve rakam dışındakiler `-` olur.
pub fn slug(name: &str) -> String {
    let s: String =
        name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    s.trim_matches('-').to_string()
}

/// Yeni paketin açıklamalı örneği.
pub fn template(name: &str, turkish: bool) -> String {
    let id: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let q = toml::Value::String(name.into()).to_string();
    if turkish {
        format!(
            r##"# yont dil paketi. Yalnızca `name` zorunludur; kullanmadığın satırları sil. Kaydedince uygulanır.

name = {q}
extensions = ["{id}"]

# Proje klasörünü tanıtan dosyalar ("*.uzanti" da olur):
# markers = ["{id}.toml"]

# Derleyici ya da yorumlayıcı. Komutlarda {{program}} yerine geçer. PATH'teyse yalnızca adı yeter.
# program = "/tam/yol/{id}"

# Yorum satırı, girinti ve dil sunucusu:
# comment = "#"
# indent = 4
# tabs = false
# server = ["{id}-lsp"]

# Renklendirme: bu klasördeki bir .sublime-syntax dosyası.
# syntax = "{id}.sublime-syntax"

# Özet paneli için kural; son parantez tanımın adıdır:
# symbols = '^\s*(islev|tip)\s+(\w+)'

# F5 ile çalışan komutlar. Yer tutucular: {{program}} {{file}} {{name}} {{folder}} {{project}}
# [[run]]
# name = "Çalıştır"
# command = "{{program}} {{file}}"
"##
        )
    } else {
        format!(
            r##"# yont language pack. Only `name` is required; delete the lines you do not need. Applied when you save.

name = {q}
extensions = ["{id}"]

# Files that mark a project folder ("*.ext" works too):
# markers = ["{id}.toml"]

# Compiler or interpreter. Replaces {{program}} in commands. The bare name is enough when it is in PATH.
# program = "/full/path/{id}"

# Line comment, indentation and language server:
# comment = "#"
# indent = 4
# tabs = false
# server = ["{id}-lsp"]

# Highlighting: a .sublime-syntax file in this folder.
# syntax = "{id}.sublime-syntax"

# Rule for the Outline panel; the last group is the name:
# symbols = '^\s*(func|type)\s+(\w+)'

# Commands for F5. Placeholders: {{program}} {{file}} {{name}} {{folder}} {{project}}
# [[run]]
# name = "Run"
# command = "{{program}} {{file}}"
"##
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paketler okunur, hatalılar bildirilir, kullanıcı ayarı ezilmez.
    #[test]
    fn reads_packs() {
        let d = tempfile::tempdir().unwrap();
        let w = |n: &str, s: &str| std::fs::write(d.path().join(n), s).unwrap();
        w(
            "balta.toml",
            "ad = \"Balta\"\nuzantilar = [\".blt\"]\nyorum = \";\"\ngirinti = 3\nsunucu = [\"b-lsp\"]\nsozdizimi = \"b.sublime-syntax\"\n[[calistir]]\nkomut = \"{program} {dosya}\"\n",
        );
        w(
            "b.sublime-syntax",
            "%YAML 1.2\n---\nname: Balta\nfile_extensions: [blt]\nscope: source.balta\ncontexts:\n  main:\n    - match: '\\b(islev|don)\\b'\n      scope: keyword.control.balta\n",
        );
        w(
            "english.toml",
            "name = \"Axe\"\nextensions = [\"axe\"]\n[[run]]\nname = \"Go\"\ncommand = \"axe {file}\"\n",
        );
        w("bozuk.toml", "ad = \"x\"\nyanlis = 1\n");
        w("adsiz.toml", "uzantilar = [\"q\"]\n");
        w("kural.toml", "ad = \"K\"\ntanimlar = \"(\"\nsozdizimi = \"yok.sublime-syntax\"\n");
        let (p, bad) = load(d.path());
        assert_eq!(p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Balta", "Axe", "K"]);
        assert_eq!(bad.len(), 4, "{bad:?}");
        assert!(p[0].has_ext("BLT") && !p[0].has_ext("b"));
        assert_eq!(p[1].run[0].command, "axe {file}");
        // Girinti ve sunucu eklenir; kullanıcının kendi ayarı ezilmez.
        let mut c = config::Config::default();
        c.servers.insert("axe".into(), vec!["benim".into()]);
        apply(&p, &mut c);
        assert_eq!(
            (c.indent_for("blt").unwrap().width, c.servers["blt"][0].as_str()),
            (3, "b-lsp")
        );
        assert_eq!(c.servers["axe"], ["benim"]);
        // Renklendirme uzantıdan bulunur ve sözcüğü renklendirir.
        let s = syntax::syntax_for(Some(Path::new("a.blt")), "").unwrap();
        assert_eq!(s.name, "Balta");
        let h = syntax::highlight_text("islev x\n", s, crate::theme::DARK.syntax);
        assert!(h[0].len() >= 2 && h[0][0].len == 5, "{h:?}");
    }

    /// 0.5'in `diller` klasörü, yenisi yoksa kullanılır.
    #[test]
    fn old_folder_still_works() {
        let new = config::config_path().with_file_name("languages");
        assert_eq!(dir(), new);
        let old = new.with_file_name("diller");
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(dir(), old);
        std::fs::create_dir_all(&new).unwrap();
        assert_eq!(dir(), new);
    }

    /// Örnek paket iki dilde de geçerlidir.
    #[test]
    fn template_is_valid() {
        for tr in [true, false] {
            let t = template("Be \"n\" im", tr);
            assert_eq!(toml::from_str::<Pack>(&t).unwrap().name, "Be \"n\" im");
            // Açıklama satırları açıldığında da geçerli olmalı.
            let open: String = t
                .lines()
                .map(|l| {
                    l.strip_prefix("# ")
                        .filter(|r| r.contains(" = ") || r.starts_with("[["))
                        .unwrap_or(l)
                })
                .collect::<Vec<_>>()
                .join("\n");
            let p = toml::from_str::<Pack>(&open).unwrap_or_else(|e| panic!("{e}\n{open}"));
            assert!(p.run.len() == 1 && p.program.is_some() && p.symbols.is_some());
        }
    }

    /// Paket klasörü ya da dosyası bağ olsa da tanınır.
    #[cfg(unix)]
    #[test]
    fn symlinked_folder() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().canonicalize().unwrap();
        for k in ["gercek", "depo", "duz"] {
            std::fs::create_dir(r.join(k)).unwrap();
        }
        for p in ["gercek/a.toml", "depo/b.toml", "depo/c.toml", "gercek/a.txt"] {
            std::fs::write(r.join(p), "").unwrap();
        }
        // Klasörün kendisi bağ.
        std::os::unix::fs::symlink(r.join("gercek"), r.join("bag")).unwrap();
        assert!(in_dir(&r.join("bag"), &r.join("gercek/a.toml")));
        assert!(!in_dir(&r.join("bag"), &r.join("gercek/a.txt")));
        // Yalnızca dosya bağ.
        std::os::unix::fs::symlink(r.join("depo/b.toml"), r.join("duz/b.toml")).unwrap();
        assert!(in_dir(&r.join("duz"), &r.join("depo/b.toml")));
        assert!(!in_dir(&r.join("duz"), &r.join("depo/c.toml")));
    }
}
