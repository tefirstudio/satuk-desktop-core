use std::collections::{BTreeMap, BTreeSet};

use satuk::locale::{Catalog, available, primary_language};

fn env<'a>(values: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |name| {
        values
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_string())
    }
}

#[test]
fn locale_tags_resolve_to_a_primary_language() {
    assert_eq!(primary_language("tr_TR.UTF-8"), Some("tr".to_string()));
    assert_eq!(primary_language("tr-TR"), Some("tr".to_string()));
    assert_eq!(primary_language("TR"), Some("tr".to_string()));
    assert_eq!(primary_language("en_GB.UTF-8"), Some("en".to_string()));
    assert_eq!(primary_language("C"), None);
    assert_eq!(primary_language("POSIX"), None);
    assert_eq!(primary_language("C.UTF-8"), None);
    assert_eq!(primary_language(""), None);
    assert_eq!(primary_language("zh_CN@hanz"), Some("zh".to_string()));
}

#[test]
fn the_environment_selects_turkish_and_falls_back_to_english() {
    assert_eq!(
        Catalog::from_env(env(&[("LANG", "tr_TR.UTF-8")])).language(),
        "tr"
    );
    assert_eq!(
        Catalog::from_env(env(&[("LANG", "tr_TR.UTF-8"), ("LC_ALL", "en_US.UTF-8")])).language(),
        "en"
    );
    assert_eq!(
        Catalog::from_env(env(&[("LANGUAGE", "de:tr"), ("LANG", "C")])).language(),
        "tr"
    );
    assert_eq!(
        Catalog::from_env(env(&[("LANG", "fr_FR.UTF-8")])).language(),
        "en"
    );
    assert_eq!(Catalog::from_env(env(&[])).language(), "en");
    assert_eq!(available(), vec!["en", "tr"]);
}

#[test]
fn catalogs_are_complete_and_turkish_text_is_real() {
    let english = Catalog::english();
    let turkish = Catalog::load("tr");
    assert!(
        turkish.missing().is_empty(),
        "Turkish catalog misses {:?}",
        turkish.missing()
    );
    assert!(english.missing().is_empty());
    assert_eq!(english.language(), "en");
    assert_eq!(turkish.language(), "tr");
    assert_eq!(
        turkish.text("core.version"),
        english.text("core.version"),
        "templates keep their placeholders in every language"
    );
    assert!(
        turkish.text("core.config.unsupported").contains('ı')
            || turkish.text("core.config.unsupported").contains('İ'),
        "Turkish dotted or dotless I expected"
    );
    assert!(!turkish.text("core.config.unsupported").is_ascii());
}

#[test]
fn placeholders_and_fallbacks() {
    let catalog = Catalog::load("tr");
    let args = BTreeMap::from([
        ("name".to_string(), "satuk-desktop-core".to_string()),
        ("version".to_string(), "0.1.0".to_string()),
    ]);
    let text = catalog.format("core.version", &args);
    assert!(
        text.contains("satuk-desktop-core") && text.contains("0.1.0") && !text.contains("{name}")
    );
    assert_eq!(catalog.text("does.not.exist"), "does.not.exist");
}

fn raw_catalog(text: &str) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once(" = ")
            .unwrap_or_else(|| panic!("catalog line is not a key and a value: {line}"));
        let key = key
            .strip_prefix('"')
            .and_then(|found| found.strip_suffix('"'))
            .expect("a quoted key");
        let value = value
            .strip_prefix('"')
            .and_then(|found| found.strip_suffix('"'))
            .expect("a quoted value");
        entries.insert(key.to_string(), value.replace("\\n", "\n"));
    }
    entries
}

fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        found.insert(rest[open + 1..open + close].to_string());
        rest = &rest[open + close + 1..];
    }
    found
}

#[test]
fn both_catalogs_cover_the_same_keys_with_the_same_placeholders() {
    let english = raw_catalog(include_str!("../locales/en.toml"));
    let turkish = raw_catalog(include_str!("../locales/tr.toml"));
    assert_eq!(
        english.keys().collect::<Vec<_>>(),
        turkish.keys().collect::<Vec<_>>()
    );
    for (key, value) in &english {
        let translated = &turkish[key];
        assert_eq!(
            placeholders(value),
            placeholders(translated),
            "placeholders differ for {key}"
        );
    }
    assert!(
        english.len() >= 40,
        "the catalogs hold {} keys",
        english.len()
    );
}

#[test]
fn turkish_messages_use_turkish_letters() {
    let english = Catalog::english();
    let turkish = Catalog::load("tr");
    let sample = [
        "core.config.type-boolean",
        "core.config.reserved",
        "core.config.chord",
        "core.cli.usage",
        "core.cli.socket-unavailable",
    ];
    for key in sample {
        let text = turkish.text(key);
        assert_ne!(text, english.text(key), "{key} is not translated");
        assert!(
            text.chars().any(|found| "ığşçöüİ".contains(found)),
            "{key} is missing Turkish letters: {text}"
        );
    }
    assert!(
        turkish.text("core.config.chord").contains("geçersiz"),
        "{}",
        turkish.text("core.config.chord")
    );
    assert!(turkish.text("core.cli.usage").contains("Kullanım"));
    assert!(turkish.text("core.config.type-boolean").contains("yanlış"));
}
