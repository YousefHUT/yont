use super::*;

/// Tablo tutarlıdır; kurulabilen her sunucunun kilit dosyası sürümünü ve özetlerini taşır.
#[test]
fn table_and_locks() {
    let mut seen = std::collections::HashSet::new();
    for s in all() {
        assert!(!s.command.is_empty() && !s.languages.is_empty(), "{}", s.name);
        // Aynı uzantı yalnızca kurulabilen bir yedekle tekrarlanır.
        let again = s.languages.keys().any(|e| !seen.insert(e.clone()));
        assert!(!again || s.own && s.can_install(), "{}: uzantı iki kez", s.name);
        assert_eq!(s.can_install(), !s.version.is_empty(), "{}", s.name);
        if !s.can_install() {
            continue;
        }
        assert!(s.size > 0 && !s.source.is_empty());
        if let Some(p) = s.download() {
            assert!(p.dir().to_string_lossy().ends_with(&s.version), "{}", s.name);
            continue;
        }
        let lock = LOCKS.iter().find(|l| l.0 == s.package()).unwrap().1;
        let v: serde_json::Value = serde_json::from_str(lock).unwrap();
        let all = v["packages"].as_object().unwrap();
        assert_eq!(all[&format!("node_modules/{}", s.package())]["version"], s.version.as_str());
        for (k, p) in all.iter().filter(|p| !p.0.is_empty()) {
            assert!(p["integrity"].as_str().is_some_and(|i| i.starts_with("sha512-")), "{k}");
            assert!(
                p["resolved"].as_str().unwrap().starts_with("https://registry.npmjs.org/"),
                "{k}"
            );
            // Betiği olan paket yalnızca kendi sisteminde kurulur ya da betiksiz de çalışır.
            let known = p["optional"] == true || k.ends_with("/core-js");
            assert!(p["hasInstallScript"].is_null() || known, "{k}: kurulum betiği var");
        }
    }
}

/// Bulma sırası: ayar, projenin kopyası, yont'un önbelleği; boş ayar sunucuyu kapatır.
#[cfg(unix)]
#[test]
fn finds_in_order() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("p");
    let file = root.join("a/b.sh");
    let make = |p: PathBuf| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "").unwrap();
        p
    };
    let mut user = BTreeMap::new();
    let get = |u: &BTreeMap<String, Vec<String>>| find("sh", &file, &root, u);
    let system = Env::system().which("bash-language-server").is_some();
    assert_eq!(get(&user).is_some(), system);
    let own =
        make(for_ext("sh").next().unwrap().dir().join("node_modules/.bin/bash-language-server"));
    let Found { lang, cmd, place, .. } = get(&user).unwrap();
    assert_eq!((lang.as_str(), cmd[1].as_str()), ("shellscript", "start"));
    if !system {
        assert_eq!((cmd[0].as_str(), place), (own.to_str().unwrap(), Place::Yont));
    }
    let near = make(root.join("node_modules/.bin/bash-language-server"));
    let Found { cmd, place, .. } = get(&user).unwrap();
    assert_eq!((cmd[0].as_str(), place), (near.to_str().unwrap(), Place::Project));
    user.insert("sh".into(), vec!["sh".into()]);
    assert_eq!(get(&user).unwrap().place, Place::Config);
    user.insert("sh".into(), Vec::new());
    assert!(get(&user).is_none());
    // Tabloda olmayan uzantı yalnızca ayarla çalışır.
    user.insert("xyz".into(), vec!["sh".into()]);
    assert_eq!(find("xyz", &file, &root, &user).unwrap().lang, "xyz");
    assert!(find("abc", &file, &root, &user).is_none());
}

/// Yarım kalan kurulum iz bırakmaz, nedeni anlaşılır yazılır, araç klasörü dışına silme yapılmaz.
#[cfg(unix)]
#[test]
fn failed_install_leaves_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let s = by_name("bash-language-server").unwrap();
    let dir = t.path().join("tools/x");
    let npm = t.path().join("npm");
    let fake = |text: &str| {
        let _ = std::fs::remove_file(&npm);
        std::fs::write(&npm, format!("#!/bin/sh\nmkdir -p node_modules/yarim\n{text}\n")).unwrap();
        std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
        let env = Env {
            path: vec![t.path().into(), "/bin".into(), "/usr/bin".into()],
            ..Default::default()
        };
        s.install(&dir, &env)
    };
    for (text, want) in [
        ("echo 'npm error code EINTEGRITY' >&2; exit 1", "beklenen paket değil"),
        ("echo 'npm error code ENOTFOUND' >&2; exit 1", "internete"),
        ("echo 'npm error code ENOSPC' >&2; exit 1", "yer kalmadı"),
        (
            "printf 'npm error code X\\nnpm error Kötü bir şey\\nnpm error A complete log\\n' >&2; exit 1",
            "Kötü bir şey",
        ),
        // Başarılı görünüp programı kurmayan npm de hatadır.
        ("exit 0", "bash-language-server"),
    ] {
        let e = fake(text).unwrap_err();
        assert!(e.contains(want), "{text}: {e}");
        assert_eq!(std::fs::read_dir(t.path().join("tools")).map_or(0, |d| d.count()), 0, "{text}");
    }
    assert!(s.install(&dir, &Env::default()).unwrap_err().contains("Node.js"));
    fake("mkdir -p node_modules/.bin; touch node_modules/.bin/bash-language-server").unwrap();
    assert!(
        dir.join("node_modules/.bin/bash-language-server").is_file() && !dir.join(".npm").exists()
    );
    // Yalnızca önbellekteki araç klasörleri silinebilir.
    assert!(remove(&dir).is_err() && dir.is_dir());
    let own = s.dir();
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("a"), "12345").unwrap();
    assert_eq!((downloads(), disk_size(&own)), (vec![own.clone()], 5));
    remove(&own).unwrap();
    assert!(downloads().is_empty());
}

/// Şemalar kapalıyken iki sunucu da ağdan uzak tutulur; TypeScript tür paketi indirmez.
#[test]
fn stays_offline() {
    let get =
        |n: &str, online: bool| by_name(n).unwrap().setup(online, Place::Yont, Path::new("/"));
    let o = get("vscode-json-language-server", false).options;
    assert_eq!(o["handledSchemaProtocols"][0], "file");
    assert_eq!(o["provideFormatter"], true);
    let s = get("yaml-language-server", false).settings;
    assert!(s["yaml"]["schemaStore"]["enable"] == false && s["http"]["proxy"].is_string());
    let x = get("yaml-language-server", true);
    assert!(x.options["handledSchemaProtocols"].is_null() && x.settings["http"].is_null());
    let o = get("typescript-language-server", true).options;
    assert_eq!(o["disableAutomaticTypingAcquisition"], true);
    let s = get("typescript", true).settings;
    assert_eq!(s["typescript"]["disableAutomaticTypeAcquisition"], true);
}

/// Ruby sunucusu kilitli `Gemfile`'ı okur; yoksa yont'un boş dosyasını kullanır, projeye yazmaz.
#[test]
fn ruby_gemfile() {
    let t = tempfile::tempdir().unwrap();
    let get = |place: Place| {
        let env = by_name("ruby-lsp").unwrap().setup(false, place, t.path()).env;
        assert_eq!(env.iter().filter(|e| e.0 == "RUBYLIB").count(), 0);
        PathBuf::from(&env.iter().find(|e| e.0 == "BUNDLE_GEMFILE").unwrap().1)
    };
    let own = t.path().join("Gemfile");
    std::fs::write(&own, "gem 'a'\n").unwrap();
    let empty = get(Place::System);
    assert!(empty != own && std::fs::read_to_string(empty).unwrap().is_empty());
    std::fs::write(t.path().join("Gemfile.lock"), "").unwrap();
    assert_eq!(get(Place::System), own);
    assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 2);
}
