//! yont'un önbelleğe kurduğu Ruby paketlerini sistemin Ruby'siyle çalıştırma.

use crate::run::Env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Ruby'nin kendisi hakkında bilinmesi gerekenler.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// Derlenen parçaların klasörü: işlemci ve arayüz sürümü.
    abi: String,
    /// Dilin sürümü.
    pub version: String,
    /// `bundler` yüklenebiliyor.
    pub bundler: bool,
}

/// Ruby'yi bir kez çalıştırıp bilgisini alır; yanıt programın yoluna göre saklanır.
pub fn info(exe: &Path) -> Option<Info> {
    /// Bilinen `ruby` programları.
    static SEEN: Mutex<Vec<(PathBuf, Info)>> = Mutex::new(Vec::new());
    if let Some(x) = SEEN.lock().unwrap().iter().find(|x| x.0 == exe) {
        return Some(x.1.clone());
    }
    let code = "puts \"#{Gem::Platform.local}/#{Gem.extension_api_version}\", RUBY_VERSION; \
                begin; require 'bundler'; puts 1; rescue LoadError; puts 0; end";
    let mut c = Command::new(exe);
    c.args(["-e", code]).stdin(Stdio::null()).stderr(Stdio::null());
    let o = c.output().ok().filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let mut l = text.lines().map(str::to_string);
    let i = Info { abi: l.next()?, version: l.next()?, bundler: l.next()? == "1" };
    // Eksik `bundler` sonradan kurulabilir; o yanıt saklanmaz.
    if i.bundler {
        SEEN.lock().unwrap().push((exe.to_path_buf(), i.clone()));
    }
    Some(i)
}

/// `dir` klasöründeki paketlerin `RUBYLIB` değeri. Derlenen parçası başka bir Ruby sürümünden
/// kalmışsa `None`: paketler yeniden kurulmalıdır.
pub fn paths(exe: &Path, dir: &Path, gems: &[&str]) -> Option<OsString> {
    let abi = info(exe)?.abi;
    let built = dir.join("extensions");
    let ext = built.join(abi);
    let mut list: Vec<PathBuf> =
        gems.iter().map(|g| dir.join("gems").join(g).join("lib")).collect();
    let own = gems.iter().map(|g| ext.join(g)).filter(|p| p.is_dir());
    list.extend(own);
    (list.len() > gems.len()).then(|| std::env::join_paths(list).ok())?
}

/// Sistemdeki `ruby`.
pub fn exe() -> Option<PathBuf> {
    Env::system().which("ruby")
}
