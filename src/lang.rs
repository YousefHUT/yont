//! Arayüz dili. Her metin iki diliyle yan yana yazılır; derleyici ikisini de denetler.

use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

/// `tr`, `en` ya da sistem dili için `oto`.
pub fn set(name: &str) {
    let en = match name {
        "tr" => false,
        "en" => true,
        _ => {
            let v = ["LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .filter_map(|k| std::env::var(k).ok())
                .find(|v| !v.is_empty());
            // Dil bilinmiyorsa Türkçe kalır.
            v.is_some_and(|v| {
                !v.to_lowercase().starts_with("tr")
                    && v != "C"
                    && v != "POSIX"
                    && !v.starts_with("C.")
            })
        }
    };
    EN.store(en, Ordering::Relaxed);
}

/// Sabit metin: `s!("Kaydet", "Save")`.
#[macro_export]
macro_rules! s {
    ($tr:literal, $en:literal) => {
        if $crate::lang::en() { $en } else { $tr }
    };
}

/// Biçimli metin: `f!("{n} dosya", "{n} files")`.
#[macro_export]
macro_rules! f {
    ($tr:literal, $en:literal $(, $($a:tt)*)?) => {
        if $crate::lang::en() { format!($en $(, $($a)*)?) } else { format!($tr $(, $($a)*)?) }
    };
}
