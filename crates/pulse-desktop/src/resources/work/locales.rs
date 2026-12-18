use regex::Regex;
use std::sync::LazyLock;

// Recognize locale files by their basename or a dedicated locale directory.
// Metadata and arbitrary config JSON must not enter bulk translation exports.
pub(in crate::resources) fn candidate(path: &str) -> bool {
    static LOCALE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(?:app|messages|strings|intl|translations?)[_.-])?[a-z]{2}(?:[-_][a-z]{4})?(?:[-_](?:[a-z]{2}|[0-9]{3}))?$").unwrap()
    });
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".arb") {
        return true;
    }
    let Some(stem) = lower.strip_suffix(".json") else {
        return false;
    };
    let mut parts = stem.rsplit('/');
    let name = parts.next().unwrap_or("");
    if matches!(
        name,
        "config"
            | "settings"
            | "package"
            | "assetmanifest"
            | "fontmanifest"
            | "manifest"
            | "metadata"
            | "schema"
    ) {
        return false;
    }
    LOCALE.is_match(name)
        || parts.any(|v| {
            matches!(
                v,
                "i18n"
                    | "l10n"
                    | "translations"
                    | "locales"
                    | "languages"
                    | "lang"
                    | "localization"
                    | "locales_json"
            ) || LOCALE.is_match(v)
                && matches!(name, "messages" | "strings" | "translation" | "common")
        })
}

fn tokens(text: &str) -> Vec<String> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"%%|%(?:\d+\$)?[-+#0 ]*\d*(?:\.\d+)?[sdifuxX@]|\{\s*([a-zA-Z_0-9.]+)\s*(?:,\s*(plural|selectordinal|select|date|time|number)\b|\})").unwrap()
    });
    let mut result = Vec::new();
    let mut slot = 0;
    for cap in TOKEN.captures_iter(text) {
        if &cap[0] == "%%" {
            continue;
        }
        if let Some(name) = cap.get(1) {
            // A plural/select branch is a message, not an argument.
            let prior = text[..cap.get(0).unwrap().start()].trim_end();
            if prior.split_whitespace().next_back().is_some_and(|s| {
                matches!(s, "other" | "zero" | "one" | "two" | "few" | "many") || s.starts_with('=')
            }) && prior.contains(',')
            {
                continue;
            }
            result.push(format!(
                "{}:{}",
                name.as_str(),
                cap.get(2).map_or("", |v| v.as_str())
            ));
        } else {
            let fmt = &cap[0];
            let idx = fmt
                .split_once('$')
                .map(|v| v.0[1..].to_string())
                .unwrap_or_else(|| {
                    slot += 1;
                    slot.to_string()
                });
            result.push(format!("%{idx}{}", fmt.chars().last().unwrap()));
        }
    }
    result.sort();
    result
}
pub(in crate::resources) fn verify(old: &str, new: &str) -> Result<(), String> {
    let expected = tokens(old);
    let actual = tokens(new);
    if expected != actual {
        return Err(format!("Placeholders · {expected:?} → {actual:?}"));
    }
    if expected
        .iter()
        .any(|t| t.ends_with(":plural") || t.ends_with(":select") || t.ends_with(":selectordinal"))
        && (!new.contains("other") || new.matches('{').count() != new.matches('}').count())
    {
        return Err("ICU · other {…}".into());
    }
    Ok(())
}
pub(in crate::resources) fn validate_json(a: &[u8], b: &[u8]) -> Result<(), String> {
    let Ok(old) = serde_json::from_slice::<serde_json::Value>(a) else {
        return Ok(());
    };
    let new = serde_json::from_slice::<serde_json::Value>(b).map_err(|e| e.to_string())?;
    fn walk(a: &serde_json::Value, b: &serde_json::Value) -> Result<(), String> {
        match a {
            serde_json::Value::String(v) => {
                if !v.trim().is_empty()
                    && let Some(s) = b.as_str()
                {
                    verify(v, s)?
                }
            }
            serde_json::Value::Array(values) => {
                for (i, v) in values.iter().enumerate() {
                    walk(v, &b[i])?
                }
            }
            serde_json::Value::Object(o) => {
                for (k, v) in o {
                    if !k.starts_with('@') {
                        walk(v, &b[k]).map_err(|e| format!("{k}: {e}"))?
                    }
                }
            }
            _ => (),
        }
        Ok(())
    }
    walk(&old, &new)
}
pub(in crate::resources) fn fill(
    target: &mut serde_json::Value,
    reference: &serde_json::Value,
    key: &str,
    value: &str,
) -> Result<(), String> {
    use serde_json::Value;
    let pointer = format!("/{key}");
    let sample = reference
        .pointer(&pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| key.to_owned())?;
    if !sample.trim().is_empty() {
        verify(sample, value)?;
    }
    if value.trim().is_empty() {
        return Err(key.into());
    }
    let mut field = target;
    let mut src = reference;
    for part in key.split('/') {
        let name = part.replace("~1", "/").replace("~0", "~");
        field = match (&mut *field, src) {
            (Value::Object(map), Value::Object(obj)) => {
                src = obj.get(&name).ok_or_else(|| key.to_owned())?;
                map.entry(name).or_insert_with(|| {
                    if src.is_object() {
                        serde_json::json!({})
                    } else {
                        Value::String(String::new())
                    }
                })
            }
            (Value::Array(items), Value::Array(other)) => {
                let i = part.parse::<usize>().map_err(|_| key.to_owned())?;
                src = other.get(i).ok_or_else(|| key.to_owned())?;
                items.get_mut(i).ok_or_else(|| key.to_owned())?
            }
            _ => return Err(key.into()),
        };
    }
    if !field.as_str().is_some_and(|s| s.trim().is_empty()) {
        return Err(key.into());
    }
    *field = Value::String(value.into());
    Ok(())
}

#[test]
fn locales_and_placeholders() {
    for name in [
        "en.json",
        "strings.zh-Hans-CN.json",
        "app.arb",
        "i18n/english.json",
        "en_US/common.json",
    ] {
        assert!(candidate(name))
    }
    for name in [
        "config.json",
        "assets/AssetManifest.json",
        "i18n/settings.json",
        "data/catalog.json",
    ] {
        assert!(!candidate(name))
    }
    assert!(verify("Hi {name} %s", "%s Hola {name}").is_ok());
    assert!(
        verify(
            "{count, plural, one {cat} other {cats}}",
            "{count, plural, one {chat} other {chats}}"
        )
        .is_ok()
    );
    assert!(verify("%1$s %2$d", "%2$d %1$s").is_ok());
    assert!(verify("%s", "%d").is_err());
    assert!(verify("{name}", "{user}").is_err());
    assert!(verify("{count, plural, other {x}}", "{count}").is_err());
}
