// Embed the existing translations without requiring .NET at build time.
use std::{collections::BTreeMap, env, fs, path::PathBuf};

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
    println!("cargo:rerun-if-changed=desktop.txt");
    let catalog = fs::read_to_string("desktop.txt").unwrap();
    let mut custom = BTreeMap::new();
    for line in catalog
        .lines()
        .filter(|s| !s.starts_with('#') && !s.is_empty())
    {
        let cells: Vec<_> = line.split('|').collect();
        assert!(
            cells.len() == 10 && cells.iter().all(|s| !s.trim().is_empty()),
            "Missing translation: {line}"
        );
        assert!(
            custom.insert(cells[0], cells[1..].to_vec()).is_none(),
            "Duplicate key: {line}"
        );
    }
    let dir = PathBuf::from("../../src/PulseAPK.Core/Properties");
    let mut output = String::from(
        "pub fn lookup(locale:&str,key:&str)->Option<&'static str>{match (locale,key){\n",
    );
    for (i, locale) in [
        "en-US", "ru-RU", "uk-UA", "es-ES", "zh-CN", "de-DE", "fr-FR", "pt-BR", "ar-SA",
    ]
    .into_iter()
    .enumerate()
    {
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
        for (key, values) in &custom {
            strings.insert(*key, values[i]);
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
