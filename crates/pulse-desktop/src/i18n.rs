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
            locale.eq_ignore_ascii_case(code) || locale.split('-').next() == Some(code)
        })
        .unwrap_or(0)
}

pub fn label(index: usize, key: &'static str) -> &'static str {
    let custom = match key {
        "Structure" => [
            "APK structure",
            "Структура APK",
            "Структура APK",
            "Estructura",
            "APK 结构",
            "APK-Struktur",
            "Structure APK",
            "Estrutura",
            "بنية التطبيق",
        ],
        "Severity" => [
            "Severity",
            "Важность",
            "Важливість",
            "Gravedad",
            "严重性",
            "Schweregrad",
            "Gravité",
            "Gravidade",
            "درجة الخطورة",
        ],
        "Category" => [
            "Category",
            "Категория",
            "Категорія",
            "Categoría",
            "类别",
            "Kategorie",
            "Catégorie",
            "Categoria",
            "الفئة",
        ],
        "Exclude" => [
            "Skip library folders in Smali review",
            "Пропустить библиотеки Smali",
            "Пропустити бібліотеки Smali",
            "Omitir bibliotecas Smali",
            "跳过 Smali 库目录",
            "Smali-Bibliotheken überspringen",
            "Ignorer les bibliothèques Smali",
            "Ignorar bibliotecas Smali",
            "تخطي مكتبات Smali",
        ],

        "DeviceToolsHeader" => [
            "Device Tools",
            "Инструменты устройства",
            "Інструменти пристрою",
            "Dispositivos",
            "设备工具",
            "Geräte",
            "Appareils",
            "Dispositivos",
            "أدوات الجهاز",
        ],
        "DeviceToolsRefreshDevices" => [
            "Refresh devices",
            "Обновить устройства",
            "Оновити пристрої",
            "Actualizar dispositivos",
            "刷新设备",
            "Geräte aktualisieren",
            "Actualiser les appareils",
            "Atualizar dispositivos",
            "تحديث الأجهزة",
        ],
        "ConsoleLog" => [
            "Console",
            "Терминал",
            "Термінал",
            "Consola",
            "控制台",
            "Konsole",
            "Console",
            "Console",
            "وحدة التحكم",
        ],
        "DeviceToolsPresetModel" => [
            "Model",
            "Модель",
            "Модель",
            "Modelo",
            "型号",
            "Modell",
            "Modèle",
            "Modelo",
            "الطراز",
        ],
        "DeviceToolsPresetAndroidRelease" => [
            "Android version",
            "Версия Android",
            "Версія Android",
            "Versión de Android",
            "Android 版本",
            "Android-Version",
            "Version Android",
            "Versão do Android",
            "إصدار Android",
        ],
        "DebugHint" => [
            "Uses the default debug key for local testing.",
            "Для локальных тестов используется стандартный отладочный ключ.",
            "Для локальних тестів використовується стандартний ключ налагодження.",
            "Usa la clave de depuración predeterminada para pruebas locales.",
            "使用默认调试密钥进行本地测试。",
            "Verwendet den Standard-Debugschlüssel für lokale Tests.",
            "Utilise la clé de débogage par défaut pour les tests locaux.",
            "Usa a chave de depuração padrão para testes locais.",
            "يستخدم مفتاح التصحيح الافتراضي للاختبار المحلي.",
        ],
        "OutputHint" => [
            "Each run creates a separate PulseAPK folder inside the destination.",
            "Каждый запуск создаёт отдельную папку PulseAPK.",
            "Кожен запуск створює окрему папку PulseAPK.",
            "Cada ejecución crea una carpeta PulseAPK independiente.",
            "每次运行都会在目标位置创建独立的 PulseAPK 文件夹。",
            "Jeder Durchlauf erstellt einen eigenen PulseAPK-Ordner.",
            "Chaque exécution crée un dossier PulseAPK distinct.",
            "Cada execução cria uma pasta PulseAPK separada.",
            "ينشئ كل تشغيل مجلد PulseAPK منفصلًا في الوجهة.",
        ],
        "ReportHint" => [
            "Review the manifest and Smali structure, check string resources or open a JSON report. Export includes all rows.",
            "Проверьте строки или откройте отчёт JSON. Экспорт сохраняет весь отчёт в новый файл.",
            "Перевірте рядки або відкрийте звіт JSON. Експорт зберігає весь звіт у новий файл.",
            "Revisa los textos o abre un informe JSON. Se exporta el informe completo a un archivo nuevo.",
            "检查字符串资源或打开 JSON 报告。导出会将完整报告保存到新文件。",
            "Texte prüfen oder JSON-Bericht öffnen. Der Export speichert den gesamten Bericht in einer neuen Datei.",
            "Vérifiez les chaînes ou ouvrez un rapport JSON. L’export enregistre le rapport complet dans un nouveau fichier.",
            "Verifique os textos ou abra um relatório JSON. A exportação salva o relatório completo em um novo arquivo.",
            "افحص النصوص أو افتح تقرير JSON. يحفظ التصدير التقرير الكامل في ملف جديد.",
        ],

        "Cancel" => [
            "Cancel",
            "Отмена",
            "Скасувати",
            "Cancelar",
            "取消",
            "Abbrechen",
            "Annuler",
            "Cancelar",
            "إلغاء",
        ],
        "Save" => [
            "Save",
            "Сохранить",
            "Зберегти",
            "Guardar",
            "保存",
            "Speichern",
            "Enregistrer",
            "Salvar",
            "حفظ",
        ],
        "Check" => [
            "Check tools",
            "Проверить",
            "Перевірити",
            "Comprobar",
            "检查工具",
            "Prüfen",
            "Vérifier",
            "Verificar",
            "فحص الأدوات",
        ],
        "Download" => [
            "Download JARs",
            "Скачать JAR",
            "Завантажити JAR",
            "Descargar JAR",
            "下载 JAR",
            "JARs laden",
            "Télécharger JAR",
            "Baixar JAR",
            "تنزيل JAR",
        ],
        "Copy" => [
            "Copy",
            "Копировать",
            "Копіювати",
            "Copiar",
            "复制",
            "Kopieren",
            "Copier",
            "Copiar",
            "نسخ",
        ],
        "Filter" => [
            "Filter",
            "Фильтр",
            "Фільтр",
            "Filtrar",
            "筛选",
            "Filtern",
            "Filtrer",
            "Filtrar",
            "تصفية",
        ],
        "Resources" => [
            "Check resources",
            "Проверить ресурсы",
            "Перевірити ресурси",
            "Revisar recursos",
            "检查资源",
            "Ressourcen prüfen",
            "Vérifier les ressources",
            "Verificar recursos",
            "فحص الموارد",
        ],
        "Info" => [
            "Device info",
            "Об устройстве",
            "Про пристрій",
            "Información",
            "设备信息",
            "Geräteinfo",
            "Informations",
            "Informações",
            "معلومات الجهاز",
        ],
        "Serial" => [
            "Device serial",
            "Серийный номер",
            "Серійний номер",
            "Número de serie",
            "设备序列号",
            "Seriennummer",
            "Numéro de série",
            "Número de série",
            "الرقم التسلسلي",
        ],
        _ => {
            return lookup(LANGUAGES[index].0, key)
                .or_else(|| lookup("en-US", key))
                .unwrap_or(key);
        }
    };
    custom[index]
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

pub fn error(index: usize, e: &str) -> String {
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
