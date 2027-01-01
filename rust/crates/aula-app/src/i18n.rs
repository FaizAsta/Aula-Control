//! Translations. `tr` gives the Russian text for an English one (the English text is the
//! key, exactly as in the current app) and `trf` fills in numbers and picks plural forms.

use crate::i18n_ru::{PLURALS, STRINGS};
use std::sync::atomic::{AtomicU8, Ordering};

static LANG: AtomicU8 = AtomicU8::new(0);

/// 0 English, 1 Russian. (Arabic shows English until right-to-left text is done.)
pub fn set_lang(code: usize) {
    LANG.store(code.min(2) as u8, Ordering::Relaxed);
}

pub fn russian() -> bool {
    LANG.load(Ordering::Relaxed) == 1
}

/// The text in the chosen language, or the English text if there is no translation.
pub fn tr(key: &str) -> &str {
    if russian()
        && let Ok(i) = STRINGS.binary_search_by(|e| e.0.cmp(key))
    {
        return STRINGS[i].1;
    }
    key
}

fn plural_form(n: i64) -> usize {
    let (m10, m100) = (n.abs() % 10, n.abs() % 100);
    if m10 == 1 && m100 != 11 {
        0
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        1
    } else {
        2
    }
}

/// `key` with `{name}` and `{#name}` filled in, in the chosen language.
pub fn trf(key: &str, args: &[(&str, String)]) -> String {
    let mut text = if russian() {
        match PLURALS.binary_search_by(|e| e.0.cmp(key)) {
            Ok(i) => PLURALS[i].1.to_owned(),
            Err(_) => tr(key).to_owned(),
        }
    } else {
        key.to_owned()
    };
    while let Some(start) = text.find("{plural:") {
        let Some(offset) = text[start..].find('}') else {
            break;
        };
        let end = start + offset;
        let replacement = {
            let inner = &text[start + 8..end];
            let mut parts = inner.split('|');
            let name = parts.next().unwrap_or("");
            let forms: Vec<&str> = parts.collect();
            let n = args
                .iter()
                .find(|(k, _)| *k == name)
                .and_then(|(_, v)| v.parse::<i64>().ok())
                .unwrap_or(0);
            forms.get(plural_form(n)).copied().unwrap_or("").to_owned()
        };
        text.replace_range(start..=end, &replacement);
    }
    for (name, v) in args {
        text = text
            .replace(&format!("{{{name}}}"), v)
            .replace(&format!("{{#{name}}}"), v);
    }
    text
}
