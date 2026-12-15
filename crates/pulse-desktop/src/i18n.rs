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
            "Project structure",
            "Структура проекта",
            "Структура проєкту",
            "Estructura",
            "项目结构",
            "Projektstruktur",
            "Structure du projet",
            "Estrutura",
            "بنية المشروع",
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
        for key in ["MenuBuild", "MenuSettings", "MenuAbout", "MenuDecompile"] {
            assert!(lookup(locale, key).is_some(), "{locale} {key}")
        }
    }
    assert_eq!(language("ar"), 8);
}
