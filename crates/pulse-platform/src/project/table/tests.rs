use super::*;

fn fixture() -> Table {
    let mut q = vec![0; 64];
    q[0] = 64;
    Table {
        packages: vec![Package {
            id: 127,
            name: "org.pulse.test".into(),
            type_id_offset: 0,
            last_public_type: 0,
            last_public_key: 0,
            type_names: vec!["string".into()],
            metadata: vec![],
            types: vec![Spec {
                id: 1,
                masks: vec![0, 0, 0x40000000],
                configurations: vec![Config {
                    qualifiers: q,
                    entries: vec![Entry {
                        slot: 2,
                        name: "example".into(),
                        flags: 2,
                        value: Value::Text(Text::Plain("A & B < C > D".into())),
                    }],
                }],
            }],
        }],
    }
}

#[test]
fn fresh_table_and_external_strings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let model = fixture();
    let bytes = write::table(&model)?;
    decode(&bytes, root)?;
    let path = root.join("res/values/strings.xml");
    let xml = fs::read_to_string(&path)?;
    assert!(xml.contains("A &amp; B &lt; C &gt; D"));
    assert_eq!(read::table(&build(root, &Default::default())?)?, model);
    fs::write(&path, "<resources/>")?;
    assert!(build(root, &Default::default()).is_err());
    fs::write(
        &path,
        xml.replace(
            "</resources>",
            "<string name=\"example\">duplicate</string></resources>",
        ),
    )?;
    assert!(build(root, &Default::default()).is_err());
    fs::write(
        &path,
        xml.replace(
            "</resources>",
            "<bool name=\"available\">true</bool><string name=\"more\">new</string></resources>",
        ),
    )?;
    let compiled = build(root, &Default::default())?;
    let t = apk::res::ResourceTable::parse(&compiled)?;
    assert_eq!(
        t.find(127, apk::res::ResourceType::String, "example")
            .unwrap()
            .0,
        0x7f010002
    );
    assert_eq!(
        t.find(127, apk::res::ResourceType::String, "more")
            .unwrap()
            .0,
        0x7f010003
    );
    assert_eq!(
        t.find(127, apk::res::ResourceType::Bool, "available")
            .unwrap()
            .0,
        0x7f020000
    );
    Ok(())
}

#[test]
fn long_unicode_text_and_truncated_chunks() -> Result<()> {
    let mut model = fixture();
    model.packages[0].types[0].configurations[0].entries[0].value =
        Value::Text(Text::Plain("🎶".repeat(18000)));
    let bytes = write::table(&model)?;
    assert_eq!(read::table(&bytes)?, model);
    for n in [0, 1, 7, 11, 28, bytes.len() - 1] {
        assert!(read::table(&bytes[..n]).is_err())
    }
    let mut broken = bytes;
    put(&mut broken, 12 + 8, usize::from(u16::MAX) * 4)?;
    assert!(read::table(&broken).is_err());
    Ok(())
}

#[test]
fn rejects_invalid_configuration_and_slot() -> Result<()> {
    let mut model = fixture();
    model.packages[0].types[0].masks.clear();
    assert!(write::table(&model).is_err());
    let mut model = fixture();
    model.packages[0].types[0].configurations[0]
        .qualifiers
        .clear();
    assert!(write::table(&model).is_err());
    Ok(())
}
