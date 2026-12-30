use std::collections::BTreeMap;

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
