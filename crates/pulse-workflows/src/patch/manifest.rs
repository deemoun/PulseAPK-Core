use super::Options;
use roxmltree::Node;

const ANDROID: &str = "http://schemas.android.com/apk/res/android";

fn set(xml: &mut String, application: bool, key: &str, value: &str) -> Result<(), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    let node = if application {
        root.children()
            .find(|n| n.has_tag_name("application"))
            .ok_or("InvalidApk")?
    } else {
        root
    };
    let value = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;");
    if let Some(a) = node.attribute_node((ANDROID, key)) {
        xml.replace_range(a.range_value(), &value);
    } else {
        let prefix = node.lookup_prefix(ANDROID).ok_or("InvalidApk")?;
        let offset = node.range().start + 1 + node.tag_name().name().len();
        xml.insert_str(offset, &format!(" {prefix}:{key}=\"{value}\""));
    }
    Ok(())
}

fn code(root: Node<'_, '_>, options: &Options) -> Result<Option<u32>, String> {
    if options.keep_code {
        return Ok(None);
    }
    let value = options.code.trim();
    let next = if value.is_empty() {
        root.attribute((ANDROID, "versionCode"))
            .unwrap_or("0")
            .parse::<u32>()
            .ok()
            .and_then(|n| n.checked_add(1))
    } else {
        value.parse::<u32>().ok()
    };
    next.filter(|n| (1..=2_100_000_000).contains(n))
        .map(Some)
        .ok_or_else(|| "PatchVersionError".into())
}

pub(super) fn edit(mut xml: String, opts: &Options) -> Result<(String, String), String> {
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("manifest") {
        return Err("InvalidApk".into());
    }
    let mut summary = String::new();
    if let Some(next) = code(root, opts)? {
        let old = root.attribute((ANDROID, "versionCode")).unwrap_or("—");
        summary.push_str(&format!("android:versionCode {old} → {next}\n"));
        set(&mut xml, false, "versionCode", &next.to_string())?;
    }
    for (app, key, value) in [
        (false, "versionName", opts.version.trim()),
        (true, "label", opts.label.trim()),
    ] {
        if !value.is_empty() {
            if value.starts_with(['@', '?', '\\']) || value.chars().any(char::is_control) {
                return Err("PatchLiteral".into());
            }
            set(&mut xml, app, key, value)?;
            summary.push_str(&format!("android:{key} → {value}\n"));
        }
    }
    Ok((xml, summary))
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<manifest xmlns:a="http://schemas.android.com/apk/res/android" a:versionCode="9"><application a:label='@string/title'><activity a:label="keep" a:versionCode="9"/></application></manifest>"#;

    #[test]
    fn targets_only_manifest_and_application() {
        let (xml, _) = edit(XML.into(), &Options::default()).unwrap();
        assert_eq!(xml, XML.replacen("\"9\"", "\"10\"", 1));
        let opts = Options {
            code: "57".into(),
            label: "QA & 'Test' <β>".into(),
            version: "2.1".into(),
            ..Default::default()
        };
        let (xml, _) = edit(XML.into(), &opts).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let root = doc.root_element();
        assert_eq!(root.attribute((ANDROID, "versionCode")), Some("57"));
        assert_eq!(root.attribute((ANDROID, "versionName")), Some("2.1"));
        let app = root.first_element_child().unwrap();
        assert_eq!(app.attribute((ANDROID, "label")), Some(opts.label.as_str()));
        assert_eq!(
            app.first_element_child()
                .unwrap()
                .attribute((ANDROID, "label")),
            Some("keep")
        );
    }

    #[test]
    fn version_bounds_and_keep() {
        for value in ["0", "2100000001", "4294967295", "abc"] {
            assert!(
                edit(
                    XML.into(),
                    &Options {
                        code: value.into(),
                        ..Default::default()
                    }
                )
                .is_err()
            );
        }
        let max = XML.replace('9', "2100000000");
        assert!(edit(max.clone(), &Options::default()).is_err());
        assert_eq!(
            edit(
                max.clone(),
                &Options {
                    keep_code: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .0,
            max
        );
        assert!(
            edit(
                XML.into(),
                &Options {
                    label: "@string/ref".into(),
                    ..Default::default()
                }
            )
            .is_err()
        );
    }
}
