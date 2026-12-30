#![forbid(unsafe_code)]

fn main() {
    let catalog = satuk::locale::Catalog::system();
    println!(
        "{}",
        satuk::locale::Catalog::format(
            &catalog,
            "core.version",
            &std::collections::BTreeMap::from([
                ("name".to_string(), satuk::NAME.to_string()),
                ("version".to_string(), satuk::VERSION.to_string()),
            ])
        )
    );
}
