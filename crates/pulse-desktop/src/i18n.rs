include!(concat!(env!("OUT_DIR"), "/strings.rs"));

pub const LANGUAGES: [(&str, &str); 9] = [
    ("en-US", "English"),
    ("ru-RU", "Русский"),
    ("uk-UA", "Українська"),
    ("es-ES", "Español"),
    ("zh-CN", "中文"),
    ("de-DE", "Deutsch"),
    ("fr-FR", "Français"),
    ("pt-BR", "Português"),
    ("ar-SA", "العربية"),
];

pub fn language(code: &str) -> usize {
    LANGUAGES
        .iter()
        .position(|(locale, _)| {
            locale.eq_ignore_ascii_case(code)
                || locale
                    .split('-')
                    .next()
                    .is_some_and(|short| short.eq_ignore_ascii_case(code))
        })
        .unwrap_or(0)
}

pub fn label(index: usize, key: &'static str) -> &'static str {
    // Product names are the same in every language.
    if matches!(key, "Java" | "Android Debug Bridge" | "Frida Core SDK") {
        return key;
    }
    let locale = LANGUAGES[index].0;
    let value = lookup(locale, key);
    #[cfg(test)]
    assert!(value.is_some(), "Missing {locale} {key}");
    value.or_else(|| lookup("en-US", key)).unwrap_or(key)
}

#[test]
fn embedded_catalogs() {
    for (i, (locale, _)) in LANGUAGES.iter().enumerate() {
        assert_eq!(language(locale), i);
        for key in [
            "MenuBuild",
            "MenuSettings",
            "MenuAbout",
            "MenuDecompile",
            "Appearance",
            "OpenLicense",
            "SettingsHelp",
            "DecodeHeading",
            "DecodeHelp",
            "DexBuildMode",
            "DexModeHelp",
            "SigningHeading",
            "SigningHelp",
            "LocalKey",
            "LocalHelp",
            "CustomHelp",
            "JavaSignerHelp",
            "JavaHelp",
            "DeviceHelp",
            "FridaHelp",
            "UberDebugKey",
            "SharedDebug",
            "UberImport",
            "UberKeyMissing",
            "UberKeyInvalid",
            "MenuPatch",
            "PatchLabel",
            "KeepCode",
            "NoScript",
            "SourceDebug",
            "DebugIntro",
            "DebugRoot",
            "DebugSetup",
            "DebugTrust",
            "BuildDebug",
            "NoNativeLibs",
            "DebugLog",
            "DebugLaunch",
            "DebugProject",
            "DebugAsset",
            "DebugOnly",
            "PatchScriptProfile",
            "Unchanged",
            "KeepDex",
            "PrimaryDex",
            "AllDex",
            "PatchLiteral",
            "PatchPreviewHeader",
            "PatchDexPreserveUnmodifiedSecondary",
            "PatchVersionError",
            "FixtureScripts",
            "FixtureGadget",
            "HelloScript",
            "AttachScript",
            "ScriptHint",
            "ScriptDisabled",
            "ScriptFixtureOnly",
            "ScriptInvalid",
            "JavaBreakpoints",
            "StackFrames",
            "Locals",
            "InstanceFields",
            "TriggerFixture",
            "NoLocals",
            "WaitingBreakpoint",
            "DebugReady",
            "DecodeHere",
            "DecodedFolder",
            "OpenDecoded",
            "DecodeHint",
            "CopyLog",
            "ExploreSmali",
            "OpenApk",
            "MergeSigned",
            "RepackArchive",
            "FolderResult",
            "ClearDexCache",
            "FeatureInstall",
            "SplitConflict",
            "BuildReport",
            "ValidateBuild",
            "IncompatibleDevice",
            "ObbFailed",
            "BundleHint",
            "ExportUniversal",
            "OpenResult",
            "BarFile",
            "BarEdit",
            "BarView",
            "BarTools",
            "BarHelp",
            "BarQuit",
            "UseBuilt",
            "ClassFilter",
            "FindCode",
            "NextMatch",
            "Rescan",
            "NoDex",
            "CustomKey",
            "StorePath",
            "StoreAlias",
            "StorePassword",
            "KeyPassword",
            "KeyHint",
            "StorePathError",
            "StoreOpenError",
            "StoreAliasError",
            "StoreKeyError",
            "FixtureDebug",
            "FixtureConnect",
            "FixtureDisconnect",
            "FixtureConnecting",
            "FixtureStep",
            "FixturePause",
            "FixtureResume",
            "FixturePaused",
            "FixtureBreak",
            "FixtureUnavailable",
            "FridaDiagnostics",
            "GetFrida",
            "InstallFrida",
            "FridaUnlinked",
            "GetJava",
            "GetAdb",
            "SignerDisabled",
            "UpdateKeyMismatch",
            "ApktoolDisabled",
            "ApktoolOff",
            "AppTitle",
            "SupportWork",
            "ThemeModeLight",
            "ThemeModeDark",
            "About_Version",
            "About_Subtitle",
            "About_DevelopedBy",
            "About_ProjectPage",
            "About_DeveloperPage",
        ] {
            assert!(lookup(locale, key).is_some(), "{locale} {key}")
        }
    }
    assert_eq!(language("ar"), 8);
}

pub fn archive_error(index: usize, e: &str) -> Option<String> {
    let key = match e {
        "ZipUnsafe" | "Archive links are unsupported" | "Reserved APK entry .pulseapk" => {
            "ZipUnsafe"
        }
        _ if e.starts_with("Unsafe archive path ") => "ZipUnsafe",
        _ if e.ends_with("ambiguous member")
            || e.ends_with("duplicate or overlapping ZIP members")
            || e.ends_with("invalid ZIP name")
            || matches!(e, "Duplicate ZIP entry" | "Duplicate entry") =>
        {
            "ZipAmbiguous"
        }
        _ if e.contains("Could not find EOCD")
            || e.contains("Invalid zip header")
            || e.contains("central directory header")
            || e.contains("central directory end")
            || e.contains("invalid Zip archive") =>
        {
            "ZipDamaged"
        }
        _ => return None,
    };
    let message = label(index, key);
    Some(if let Some(path) = e.strip_prefix("Unsafe archive path ") {
        format!("{message} {path}")
    } else {
        message.into()
    })
}

#[test]
fn archive_messages_cover_every_locale() {
    for (i, _) in LANGUAGES.iter().enumerate() {
        assert_eq!(
            error(i, "invalid data: ambiguous member"),
            label(i, "ZipAmbiguous")
        );
        assert_eq!(error(i, "Duplicate ZIP entry"), label(i, "ZipAmbiguous"));
        assert_eq!(
            error(i, "invalid Zip archive: Invalid zip header"),
            label(i, "ZipDamaged")
        );
        assert!(error(i, "Unsafe archive path \"../file\"").contains("../file"));
        assert!(archive_error(i, "unrelated").is_none());
    }
}

pub fn error(index: usize, e: &str) -> String {
    if let Some(message) = archive_error(index, e) {
        return message;
    }
    let key = match e {
        "DebugLaunch" | "DebugProject" | "DebugAsset" | "DebugOnly" | "ScriptDisabled"
        | "ScriptFixtureOnly" | "ScriptInvalid" | "StorePathError" | "StoreOpenError"
        | "StoreAliasError" | "StoreKeyError" | "FixtureUnavailable" | "PatchLiteral"
        | "PatchVersionError" | "UberKeyMissing" | "UberKeyInvalid" | "UpdateKeyMismatch"
        | "ApktoolDisabled" | "SignerDisabled" | "AlreadySigned" | "NoDevice"
        | "InvalidActivity" | "InvalidPackage" | "InvalidApk" | "DetectFailed" | "Timeout"
        | "DeviceFailed" | "Cancelled" | "RecordingFailed" | "InvalidVideo" | "NewVideo" => {
            return lookup(LANGUAGES[index].0, e).unwrap_or(e).into();
        }
        "Choose an existing APK file." | "Select an APK file." => "InvalidApk",
        "Choose a valid APK filename without a directory." => "BadName",
        "Choose an existing output folder."
        | "Choose an output folder outside the project."
        | "Choose a destination." => "OutputError",
        "Select an online device." | "Enter a device serial from the device list." => "NoDevice",
        _ if e.contains("already exists") => "Conflict",
        _ if e.contains("Choose a new PNG") => "NewPng",
        _ if e.contains("screenshot") || e.contains("Screenshot") => "InvalidImage",
        _ if e.contains("size limit") => "SizeLimit",
        _ if e.contains("SHA-256") || e.contains("download size") => "DownloadError",
        _ if e.contains("Could not start") || e.contains("Check tool paths") => "ToolError",
        _ if e.contains("project") || e.contains("apktool.yml") || e.contains("res/values") => {
            "ProjectError"
        }
        _ if e.ends_with("Cancelled") => "Cancelled",
        _ => return format!("{} • {e}", label(index, "Failed")),
    };
    label(index, key).into()
}

pub fn summary(i: usize, r: &pulse_workflows::reports::Report) -> String {
    let mut text = overview(i, r);
    if let Some(info) = &r.details {
        for s in &info.signals {
            text.push_str(&format!(
                "\n{} · {} · {} {} · {} {} · {} {}",
                term(i, &s.category),
                term(i, &s.priority),
                label(i, "ScanRules"),
                s.patterns,
                label(i, "ScanFiles"),
                s.files,
                label(i, "ScanLines"),
                s.lines
            ));
        }
        for p in &info.permissions {
            text.push_str(&format!("\n{p}"));
        }
    }
    text
}
pub fn overview(i: usize, r: &pulse_workflows::reports::Report) -> String {
    let tr = |key| label(i, key);
    let kind = match r.status.as_str() {
        "Text search" => tr("SearchFolder").into(),
        "Partial search" => format!("{} · {}", tr("SearchFolder"), tr("Partial")),
        "Search limit" => tr("SearchCap").into(),
        "Scan" => tr("ScanTitle").into(),
        "Partial scan" => format!("{} · {}", tr("ScanTitle"), tr("Partial")),
        "Project structure" => tr("Structure").into(),
        "Partial project structure" => format!("{} · {}", tr("Structure"), tr("Partial")),
        "Resource review" => tr("Resources").into(),
        "Partial resource review" => format!("{} · {}", tr("Resources"), tr("Partial")),
        other => other.to_owned(),
    };
    let c = &r.coverage;
    let mut text = format!(
        "{} • {kind} • {} {}\n",
        r.project,
        if r.details
            .as_ref()
            .is_some_and(|info| !info.signals.is_empty())
        {
            tr("ScanIssues")
        } else {
            tr("Findings")
        },
        r.findings.len()
    );
    text.push_str(
        &[
            ("Scanned", c.scanned),
            ("Excluded", c.excluded),
            ("Unreadable", c.unreadable),
            ("Inaccessible", c.inaccessible_directories),
            ("Timeouts", c.timed_out_patterns),
            ("Warnings", c.rule_warnings),
        ]
        .iter()
        .map(|(key, n)| format!("{} {n}", tr(key)))
        .collect::<Vec<_>>()
        .join(" · "),
    );
    if let Some(info) = &r.details {
        text.push_str(&format!(
            "\nSmali {} · {} {} · {} {}",
            info.source_files,
            tr("Classes"),
            info.classes,
            tr("Methods"),
            info.methods
        ));
        if !info.signals.is_empty() {
            text.push_str(&format!(
                "\n{} {}/{} · {} {}",
                tr("Category"),
                info.signals.iter().filter(|s| s.files > 0).count(),
                info.signals.len(),
                tr("ScanRules"),
                info.signals
                    .iter()
                    .map(|s| s.patterns as u128)
                    .sum::<u128>()
            ));
        }
        for (name, d) in &info.dex {
            text.push_str(&format!(
                "\n{name} · {} {} · {} {}",
                tr("Classes"),
                d.classes,
                tr("Methods"),
                d.methods
            ));
        }
        if !info.signals.is_empty() && (info.source_files == 0 || info.raw_dex > 0) {
            text.push_str(&format!("\n{}", tr("ScanMissing")));
        }
        if !info.package.is_empty() {
            text.push_str(&format!(
                "\n{} {} · minSdk {} · targetSdk {}",
                info.package, info.version, info.min_sdk, info.target_sdk
            ));
        }
    }
    text
}

pub fn term(i: usize, s: &str) -> String {
    match s {
        "root_check" => label(i, "ScanRoot").into(),
        "emulator_check" => label(i, "ScanEmu").into(),
        "hardcoded_creds" => label(i, "ScanCreds").into(),
        "sql_query" => label(i, "ScanSql").into(),
        "http_url" => label(i, "ScanHttp").into(),
        "high" => label(i, "ScanHigh").into(),
        "medium" => label(i, "ScanMedium").into(),
        "structure" => label(i, "Structure").into(),
        "error" | "warning" | "info" | "duplicate_string" | "translation_fallback" => {
            lookup(LANGUAGES[i].0, s).unwrap_or(s).into()
        }
        _ => s.to_owned(),
    }
}

pub fn finding(i: usize, f: &pulse_workflows::reports::Finding) -> String {
    let desc = match f.description.as_str() {
        "Literal match" => label(i, "SearchFolder").into(),
        "No decoded manifest found" => label(i, "ManifestMissing").into(),
        "Manifest unreadable"
        | "Expected a decoded XML manifest"
        | "Missing manifest root or package name" => label(i, "ManifestBad").into(),
        "Nested method declaration" => label(i, "Nested").into(),
        "Unexpected method terminator" => label(i, "Terminator").into(),
        "Unclosed method declaration" => label(i, "Unclosed").into(),
        "Expected one class declaration" => label(i, "ClassCount").into(),
        "Invalid or unsupported resource XML" => label(i, "InvalidXml").into(),
        other
            if f.category == "translation_fallback"
                && other.contains(" missing in this configuration, including ") =>
        {
            let (count, key) = other
                .split_once(" missing in this configuration, including ")
                .unwrap();
            format!("{} · {key}", count.split_whitespace().next().unwrap_or(""))
        }
        other => other.to_owned(),
    };
    let line = if f.line > 0 {
        format!(":{}", f.line)
    } else {
        String::new()
    };
    format!(
        "[{}] {}{line} • {} • {desc}",
        term(i, &f.severity),
        f.path,
        term(i, &f.category)
    )
}

#[test]
fn locale_files_match_the_embedded_catalog() {
    for (locale, _) in LANGUAGES {
        let file =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("locales/{locale}.json"));
        let entries: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for (key, value) in entries {
            assert_eq!(lookup(locale, &key), Some(value.as_str()), "{locale} {key}");
            assert!(
                !value
                    .split(|c: char| !c.is_alphabetic())
                    .any(|word| word.eq_ignore_ascii_case("rust")),
                "{locale} {key}"
            );
        }
    }
}

#[test]
fn in_app_signing_and_localized_version() {
    assert_eq!(label(0, "NativeSigning"), "In-app signing and alignment");
    for (i, (locale, _)) in LANGUAGES.iter().enumerate() {
        let version = label(i, "About_Version");
        assert_eq!(version.matches("{0}").count(), 1, "{locale}");
        assert_eq!(language(&locale[..2].to_ascii_uppercase()), i);
        for key in [
            "DeviceToolsHeader",
            "DeviceToolsRefreshDevices",
            "DeviceToolsAdbPath",
            "NativeSigning",
            "NativeApk",
            "LocalHelp",
            "DecodeHelp",
            "DexBuildMode",
            "DexModeHelp",
            "UberDebugKey",
        ] {
            if i != 0 {
                assert_ne!(label(i, key), label(0, key), "{locale} {key}");
            }
        }
    }
    assert_eq!(language("unknown"), 0);
}
