//! Komut satırı seçenekleri.

use crate::{f, s};

#[derive(Debug, Default, PartialEq)]
pub struct Cli {
    pub help: bool,
    pub version: bool,
    pub sessions: bool,
    pub last: bool,
    pub session: Option<String>,
    pub paths: Vec<String>,
}

pub fn parse(args: &[String]) -> Result<Cli, String> {
    let mut c = Cli::default();
    let mut it = args.iter();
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
            "-s" | "--session" => c.session = Some(name(it.next().map(String::as_str))?),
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

    fn p(a: &[&str]) -> Result<Cli, String> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn secenekler() {
        assert_eq!(p(&[]).unwrap(), Cli::default());
        assert!(p(&["--continue"]).unwrap().last && p(&["-c"]).unwrap().last);
        let c = p(&["-s", "kaptan", "a", "b"]).unwrap();
        assert_eq!((c.session.as_deref(), c.paths.len()), (Some("kaptan"), 2));
        assert_eq!(p(&["--session=iki söz"]).unwrap().session.as_deref(), Some("iki söz"));
        assert_eq!(p(&["--", "-c"]).unwrap().paths, ["-c"]);
        assert!(p(&["-s"]).is_err() && p(&["--session="]).is_err());
        assert!(p(&["-c", "-s", "x"]).is_err() && p(&["--yok"]).is_err());
    }
}
