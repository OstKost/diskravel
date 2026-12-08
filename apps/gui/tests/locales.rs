//! Guards the RU/EN locales: the same keys, no empty strings and every
//! `data-i18n*` attribute in the webview points at a real message.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn dist() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist")
}

fn load(name: &str) -> Value {
    let path = dist().join("locales").join(name);
    let raw =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn flatten(value: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    let object = value.as_object().expect("locale must be a JSON object");
    for (key, child) in object {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match child {
            Value::Object(_) => flatten(child, &path, out),
            Value::String(text) => {
                assert!(!text.trim().is_empty(), "{path} must not be empty");
                out.insert(path);
            }
            other => panic!("{path} must be a string, found {other}"),
        }
    }
}

fn lookup<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    let mut current = value;
    for part in key.split('.') {
        current = current.get(part)?;
    }
    current.as_str()
}

#[test]
fn locales_have_identical_keys() {
    let en = load("en.json");
    let ru = load("ru.json");
    let mut en_keys = BTreeSet::new();
    let mut ru_keys = BTreeSet::new();
    flatten(&en, "", &mut en_keys);
    flatten(&ru, "", &mut ru_keys);

    let missing_ru: Vec<_> = en_keys.difference(&ru_keys).collect();
    let missing_en: Vec<_> = ru_keys.difference(&en_keys).collect();
    assert!(missing_ru.is_empty(), "missing in ru.json: {missing_ru:?}");
    assert!(missing_en.is_empty(), "missing in en.json: {missing_en:?}");
    assert!(
        en_keys.len() > 100,
        "expected a full locale, got {}",
        en_keys.len()
    );
}

#[test]
fn html_translation_keys_exist_in_both_locales() {
    let en = load("en.json");
    let ru = load("ru.json");
    let html = fs::read_to_string(dist().join("index.html")).expect("dist/index.html");

    let attributes = [
        "data-i18n=\"",
        "data-i18n-title=\"",
        "data-i18n-placeholder=\"",
        "data-i18n-aria-label=\"",
    ];
    let mut found = 0;
    for attribute in attributes {
        let mut rest = html.as_str();
        while let Some(start) = rest.find(attribute) {
            rest = &rest[start + attribute.len()..];
            let Some(end) = rest.find('"') else { break };
            let key = &rest[..end];
            assert!(
                lookup(&en, key).is_some(),
                "{attribute}{key}\" is missing from en.json"
            );
            assert!(
                lookup(&ru, key).is_some(),
                "{attribute}{key}\" is missing from ru.json"
            );
            found += 1;
            rest = &rest[end..];
        }
    }
    assert!(
        found >= 60,
        "expected the markup to be translated, found {found}"
    );
}
