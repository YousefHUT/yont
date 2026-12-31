//! Adlı oturumlar ve son pencere: `sessions.json`.
//!
//! `state.json`'dan ayrıdır; o dosya bozulunca sıfırlanır, kullanıcının adlandırdığı oturumlar onunla gitmez.

use crate::app::menus::short;
use crate::config::{self, Session};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Kaydedilmiş pencere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Çalışma alanları ve düzenleri.
    pub spaces: Vec<(PathBuf, Session)>,
    /// Öndeki alanın sırası.
    pub active: usize,
    /// Son kullanım (Unix saniyesi).
    pub used: u64,
}

impl Saved {
    /// Listede görünen, virgülle ayrılmış klasörler.
    pub fn folders(&self) -> String {
        self.spaces.iter().map(|s| short(&s.0)).collect::<Vec<_>>().join(", ")
    }
}

/// `sessions.json` içeriği.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sessions {
    /// Adlandırılmış oturumlar.
    pub named: BTreeMap<String, Saved>,
    /// Son kullanılan pencere ve adlıysa adı.
    pub last: Option<(Option<String>, Saved)>,
}

/// Oturum dosyasının yolu.
pub fn path() -> PathBuf {
    config::state_dir().join("sessions.json")
}

/// Şu an, Unix saniyesiyle.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Sessions {
    /// Okunamayan dosya `.broken` adıyla saklanır; üstüne yazılıp kaybolmaz.
    pub fn load() -> Self {
        let p = path();
        match std::fs::read(&p) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
                let _ = std::fs::rename(&p, p.with_extension("json.broken"));
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Başka bir yont'un yazdıkları kaybolmasın diye önce diski okur.
    pub fn update(f: impl FnOnce(&mut Self)) -> std::io::Result<()> {
        let mut s = Self::load();
        f(&mut s);
        config::write_private(&path(), &serde_json::to_vec_pretty(&s)?)
    }

    /// Adı önce birebir, sonra büyük/küçük harfe bakmadan arar.
    pub fn find(&self, name: &str) -> Option<&str> {
        let low = name.to_lowercase();
        self.named
            .get_key_value(name)
            .or_else(|| self.named.iter().find(|(k, _)| k.to_lowercase() == low))
            .map(|(k, _)| k.as_str())
    }

    /// Son kullanılan başta: ad, klasörler, zaman.
    pub fn list(&self) -> Vec<(String, String, u64)> {
        let mut v: Vec<_> =
            self.named.iter().map(|(k, s)| (k.clone(), s.folders(), s.used)).collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.2));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bozuk oturum dosyası saklanır, adlar harf büyüklüğüne bakmadan bulunur.
    #[test]
    fn keeps_broken_file_and_finds_names() {
        std::fs::create_dir_all(config::state_dir()).unwrap();
        std::fs::write(path(), "{ yarım").unwrap();
        assert!(Sessions::load().named.is_empty());
        let old = path().with_extension("json.broken");
        assert_eq!(std::fs::read_to_string(old).unwrap(), "{ yarım");
        Sessions::update(|s| {
            s.named.insert("Kaptan".into(), Saved { used: 1, ..Default::default() });
            s.named.insert("ugv".into(), Saved { used: 2, ..Default::default() });
        })
        .unwrap();
        let s = Sessions::load();
        assert_eq!((s.find("kaptan"), s.find("yok")), (Some("Kaptan"), None));
        assert_eq!(s.list()[0].0, "ugv");
    }
}
