//! Komut satırı seçenekleri.

use crate::{f, s};

/// Komut satırından okunan istekler.
#[derive(Debug, Default, PartialEq)]
pub struct Cli {
    /// Yardım metni istendi.
    pub help: bool,
    /// Sürüm istendi.
    pub version: bool,
    /// Kayıtlı oturumların listesi istendi.
    pub sessions: bool,
    /// Son pencere yeniden açılacak (`--continue`).
    pub last: bool,
    /// Açılacak oturumun adı.
    pub session: Option<String>,
    /// Geçmiş ve düzen yazılmadan açılacak.
    pub private: bool,
    /// Kabuk tamamlaması için: her satırda ad, sekme, klasörler.
    pub session_names: bool,
    /// Uygulama menüsü kaydı eklenecek.
    pub setup: bool,
    /// Uygulama menüsü kaydı kaldırılacak.
    pub setup_remove: bool,
    /// Uzaktaki yont'un iç işleri: (iş, klasör). Kullanıcı değil, bağlanan yont yazar.
    pub far: Option<(String, String)>,
    /// Açılacak dosya ve klasörler, yazıldığı gibi.
    pub paths: Vec<String>,
}

/// `known`: bu adda oturum var mı. `yont -s Balon BUM` tırnaksız yazılmış "Balon BUM" oturumunu da bulur.
pub fn parse(args: &[String], known: impl Fn(&str) -> bool) -> Result<Cli, String> {
    let mut c = Cli::default();
    let mut it = args.iter().peekable();
    let name = |v: Option<&str>| {
        v.map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
            .ok_or_else(|| s!("oturum adı eksik", "the session name is missing").to_string())
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => c.help = true,
            "-V" | "--version" => c.version = true,
            "--sessions" => c.sessions = true,
            "-c" | "--continue" => c.last = true,
            "-s" | "--session" => {
                let first = name(it.next().map(String::as_str))?;
                let rest: Vec<&String> = it.clone().take_while(|a| !a.starts_with('-')).collect();
                // En uzun eşleşme kazanır; hiçbiri yoksa kalanlar klasördür.
                let join =
                    |n: usize| rest[..n].iter().fold(first.clone(), |s, a| s + " " + a.as_str());
                let n = (0..=rest.len()).rev().find(|n| known(&join(*n))).unwrap_or(0);
                c.session = Some(join(n));
                it.by_ref().take(n).for_each(drop);
            }
            "--private" => c.private = true,
            "--session-names" => c.session_names = true,
            "--setup" => c.setup = true,
            "--setup-remove" => c.setup_remove = true,
            "--far-version" => c.far = Some(("version".into(), String::new())),
            "--far-attach" | "--far-hold" | "--far-stop" => {
                let dir = it.next().cloned().unwrap_or_default();
                c.far = Some((a.trim_start_matches("--far-").into(), dir));
            }
            "--" => c.paths.extend(it.by_ref().cloned()),
            _ if a.starts_with("--session=") => {
                c.session = Some(name(a.split_once('=').map(|x| x.1))?)
            }
            _ if a.starts_with('-') && !std::path::Path::new(a).exists() => {
                return Err(f!("bilinmeyen seçenek: {a}", "unknown option: {a}"; a));
            }
            _ => c.paths.push(a.clone()),
        }
    }
    if c.last && c.session.is_some() {
        return Err(
            s!("-c ve -s birlikte kullanılamaz", "-c and -s cannot be used together").into()
        );
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Üç kayıtlı oturum varmış gibi çözer.
    fn p(a: &[&str]) -> Result<Cli, String> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), |n| {
            ["Balon BUM", "Balon", "iki söz uzun"].contains(&n)
        })
    }

    /// Seçenekler ve boşluklu oturum adları doğru çözülür.
    #[test]
    fn options() {
        assert_eq!(p(&[]).unwrap(), Cli::default());
        assert!(p(&["--private", "a"]).unwrap().private);
        assert!(p(&["--continue"]).unwrap().last && p(&["-c"]).unwrap().last);
        let c = p(&["-s", "kaptan", "a", "b"]).unwrap();
        assert_eq!((c.session.as_deref(), c.paths.len()), (Some("kaptan"), 2));
        assert_eq!(p(&["--session=iki söz"]).unwrap().session.as_deref(), Some("iki söz"));
        // Tırnaksız boşluklu ad: en uzun kayıtlı ad seçilir, artanlar klasördür.
        for (args, name, paths) in [
            (&["-s", "Balon", "BUM"][..], "Balon BUM", 0),
            (&["-s", "Balon", "BUM", "klasor"], "Balon BUM", 1),
            (&["-s", "Balon", "baska"], "Balon", 1),
            (&["-s", "yeni", "a", "b"], "yeni", 2),
            (&["-s", "iki", "söz", "uzun", "--sessions"], "iki söz uzun", 0),
        ] {
            let c = p(args).unwrap();
            assert_eq!((c.session.as_deref(), c.paths.len()), (Some(name), paths), "{args:?}");
        }
        assert_eq!(p(&["--", "-c"]).unwrap().paths, ["-c"]);
        assert!(p(&["-s"]).is_err() && p(&["--session="]).is_err());
        assert!(p(&["-c", "-s", "x"]).is_err() && p(&["--yok"]).is_err());
    }
}
