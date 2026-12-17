//! The four string tables of the original (`Strings.EN/DE/FR/NL.xaml`), used by looking up the English text this
//! port draws and answering the same entry's text in the chosen language. A text with no entry stays English.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En = 0,
    De = 1,
    Fr = 2,
    Nl = 3,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::En, Lang::De, Lang::Fr, Lang::Nl];
    pub fn name(self) -> &'static str {
        ["English", "Deutsch", "Français", "Nederlands"][self as usize]
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(l: Lang) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

struct Tables {
    by_key: [HashMap<String, String>; 4],
    /// English text → key.
    key_of: HashMap<String, String>,
}

fn clean(s: &str) -> String {
    s.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&#x2026;", "…")
        .replace('_', "")
        .replace('…', "...")
}

fn parse(text: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for line in text.lines() {
        let Some(k) = line.find("x:Key=\"") else {
            continue;
        };
        let rest = &line[k + 7..];
        let Some(q) = rest.find('"') else { continue };
        let key = &rest[..q];
        let Some(gt) = rest.find('>') else { continue };
        let Some(end) = rest.rfind("</s:String>") else {
            continue;
        };
        if gt < end {
            m.insert(key.to_string(), rest[gt + 1..end].to_string());
        }
    }
    m
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let raw = [
            include_str!("../assets/strings/Strings.EN.xaml"),
            include_str!("../assets/strings/Strings.DE.xaml"),
            include_str!("../assets/strings/Strings.FR.xaml"),
            include_str!("../assets/strings/Strings.NL.xaml"),
        ];
        let by_key: [HashMap<String, String>; 4] = std::array::from_fn(|i| parse(raw[i]));
        let mut key_of = HashMap::new();
        // Menu, label and tip keys first: they are the ones this port's texts come from.
        let mut keys: Vec<&String> = by_key[0].keys().collect();
        keys.sort();
        for k in keys {
            key_of
                .entry(clean(&by_key[0][k]))
                .or_insert_with(|| k.clone());
        }
        Tables { by_key, key_of }
    })
}

/// The text in the current language (mnemonic underscores removed), or the English text itself.
pub fn tr(text: &str) -> String {
    let lang = current();
    if lang == Lang::En {
        return text.to_string();
    }
    let t = tables();
    let norm = clean(text);
    match t
        .key_of
        .get(&norm)
        .and_then(|k| t.by_key[lang as usize].get(k))
    {
        Some(v) => clean(v),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_texts_follow_the_language() {
        set(Lang::De);
        assert_eq!(tr("New Project"), "Neues Projekt");
        assert_eq!(tr("Open Project..."), tr("Open Project…"));
        assert_ne!(tr("Open Project..."), "Open Project...");
        assert_eq!(tr("A text nobody translated"), "A text nobody translated");
        set(Lang::En);
        assert_eq!(tr("New Project"), "New Project");
    }
}
