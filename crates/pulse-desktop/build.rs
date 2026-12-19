// Validate all locale files and embed them in the executable.
use serde::Deserializer;
use serde::de::{MapAccess, Visitor};

struct Catalog;
impl<'de> Visitor<'de> for Catalog {
    type Value = BTreeMap<String, String>;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a translation catalog")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut strings = BTreeMap::new();
        while let Some((k, v)) = map.next_entry::<String, String>()? {
            if k.trim().is_empty() || v.trim().is_empty() || strings.contains_key(&k) {
                return Err(serde::de::Error::custom(format!(
                    "empty or duplicate translation {k}"
                )));
            }
            strings.insert(k, v);
        }
        Ok(strings)
    }
}
use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn placeholders(s: &str) -> Vec<&str> {
    let mut fields: Vec<_> = s
        .split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|p| p.0))
        .filter(|p| p.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    fields.sort_unstable();
    fields
}

fn build_icons() {
    use image::{
        ExtendedColorType,
        codecs::ico::{IcoEncoder, IcoFrame},
        imageops::{FilterType, resize},
    };
    const SOURCE: &str = "../../Resources/PulseAPK.png";
    println!("cargo:rerun-if-changed={SOURCE}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source = image::open(SOURCE).expect("PulseAPK icon").into_rgba8();
    assert_eq!(source.width(), source.height());
    let window = resize(&source, 256, 256, FilterType::Lanczos3);
    fs::write(out.join("window.rgba"), window.as_raw()).unwrap();

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let path = out.join("PulseAPK.ico");
        let frames = [16, 20, 24, 32, 40, 48, 64, 128, 256].map(|n| {
            let pixels = resize(&window, n, n, FilterType::Lanczos3);
            IcoFrame::as_png(&pixels, n, n, ExtendedColorType::Rgba8).unwrap()
        });
        IcoEncoder::new(fs::File::create(&path).unwrap())
            .encode_images(&frames)
            .unwrap();
        winresource::WindowsResource::new()
            .set("ProductName", "PulseAPK")
            .set("FileDescription", "PulseAPK")
            .set_icon(path.to_str().unwrap())
            .compile()
            .expect("embed PulseAPK executable icon");
    }
}

fn main() {
    build_icons();
    println!("cargo:rerun-if-changed=locales");
    let mut output = String::from(
        "pub fn lookup(locale:&str,key:&str)->Option<&'static str>{match (locale,key){\n",
    );
    let mut expected = BTreeMap::<String, Vec<String>>::new();
    for (i, locale) in [
        "en-US", "ru-RU", "uk-UA", "es-ES", "zh-CN", "de-DE", "fr-FR", "pt-BR", "ar-SA",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("locales/{locale}.json");
        let json = fs::read_to_string(&path).unwrap();
        let mut parser = serde_json::Deserializer::from_str(&json);
        let strings = parser
            .deserialize_map(Catalog)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        parser.end().unwrap();
        if i != 0 {
            assert_eq!(
                strings.len(),
                expected.len(),
                "{path}: inconsistent key count"
            );
        }
        if i == 0 {
            for (key, value) in &strings {
                expected.insert(
                    key.to_string(),
                    placeholders(value).into_iter().map(str::to_owned).collect(),
                );
            }
        }
        for (key, fields) in &expected {
            let value = strings
                .get(key.as_str())
                .unwrap_or_else(|| panic!("Missing {locale} translation for {key}"));
            assert!(
                !value.trim().is_empty(),
                "Empty {locale} translation for {key}"
            );
            assert_eq!(
                placeholders(value),
                *fields,
                "Translation arguments differ for {locale} {key}"
            );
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
