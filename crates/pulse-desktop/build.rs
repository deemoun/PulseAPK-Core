// Embed the existing translations without requiring .NET at build time.
use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from("../../src/PulseAPK.Core/Properties");
    let mut output = String::from(
        "pub fn lookup(locale:&str,key:&str)->Option<&'static str>{match (locale,key){\n",
    );
    for locale in [
        "en-US", "ru-RU", "uk-UA", "es-ES", "zh-CN", "de-DE", "fr-FR", "pt-BR", "ar-SA",
    ] {
        let file = dir.join(if locale == "en-US" {
            "Resources.resx".to_owned()
        } else {
            format!("Resources.{locale}.resx")
        });
        println!("cargo:rerun-if-changed={}", file.display());
        let xml = fs::read_to_string(file).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let mut strings = BTreeMap::new();
        for node in doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("data"))
        {
            if let Some(value) = node
                .children()
                .find(|n| n.has_tag_name("value"))
                .and_then(|n| n.text())
            {
                strings.insert(node.attribute("name").unwrap(), value);
            }
        }
        for (key, value) in strings {
            output.push_str(&format!("({locale:?},{key:?})=>Some({value:?}),\n"))
        }
    }
    output.push_str("_=>None}}");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("strings.rs"),
        output,
    )
    .unwrap();
}
