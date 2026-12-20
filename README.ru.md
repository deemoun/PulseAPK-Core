<p align="center">
  <img src="Resources/PulseAPK.png" width="88" height="88" alt="">
</p>
<h1 align="center">PulseAPK 3.3</h1>
<p align="center">
  <a href="https://github.com/deemoun/PulseAPK-Core/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/network/members"><img alt="GitHub forks" src="https://img.shields.io/github/forks/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="LICENSE.md"><img alt="License" src="https://img.shields.io/github/license/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
  <a href="https://github.com/deemoun/PulseAPK-Core/commits"><img alt="Last commit" src="https://img.shields.io/github/last-commit/deemoun/PulseAPK-Core?style=for-the-badge" /></a>
</p>

<details>
<summary>🌐 Languages · 19</summary>

[English](README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [עברית](README.he.md) · [한국어](README.ko.md) · [Беларуская](README.be.md) · [Suomi](README.fi.md) · [Latviešu](README.lv.md) · [Eesti](README.et.md) · [Lietuvių](README.lt.md) · [Čeština](README.cs.md) · [Slovenčina](README.sk.md) · [Magyar](README.hu.md) · [العربية](README.ar.md) · [Português](README.pt.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [中文](README.zh.md)

</details>

<p align="center"><strong>Анализируйте, редактируйте, собирайте и подписывайте APK в Windows, macOS и Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Руководство (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Изменения

### 3.4.0 (в разработке)

[Просмотр архивов и библиотек](RUST_DESKTOP.md#import-packages-and-libraries-in-340), открытие DEX, объединение конфигурационных частей, установка наборов APK и пересборка XAPK. Для преобразования AAB в универсальный APK нужна локальная копия bundletool.

### 3.3.1

Исправили открытие и пересборку APK F-Droid. Рядом с кнопкой запуска видно, какой инструмент будет использован. Консоль показывает время выполнения и понятнее объясняет ошибки архива.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

В Resource Explorer можно просматривать ресурсы, пакеты и шрифты Flutter, искать текст внутри файлов и проверять замены по регулярным выражениям. Сравните два Flutter APK, выберите правки и укажите, нужно ли подписать копию при сборке.

В дереве пакетов виден выбранный класс. Список классов теперь можно прокручивать без переключения страниц.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Откройте файлы APK в разделе просмотра кода. Там можно читать манифест, сворачивать элементы XML и сравнивать переводы строк без декомпиляции в папку.
- Находите ссылки на ресурсы в XML и Smali. В настройках можно менять сочетания клавиш.
- Дважды щёлкните по методу или классу, чтобы перейти к определению. Через меню «Правка» можно скопировать код с подсветкой синтаксиса.
- В настройках выберите размер шрифта, включите номера строк и плавную прокрутку. Мини-карта автоматически скрывается, когда весь код помещается на экране.

[Что нового в 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- В Explore Code встроен PulseDEX 1.1.0. Теперь можно читать псевдокод Java рядом со Smali и искать по всем DEX-файлам.
- Перед сохранением можно проверить замены в Smali. APK Diff показывает, какие классы и методы изменились между сборками.

## Начало работы

Выберите сборку для своей системы в [GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases). Для функций из этого руководства нужна версия 3.3.0 или новее. Если собираете из исходников, установите стабильную версию Rust с Cargo, а на macOS также Python 3. Запустите скрипт из корня репозитория.

| Windows x64 | macOS arm64 | Linux x64 / ARM64 |
| --- | --- | --- |
| ZIP · `PulseAPK.exe` | ZIP · `PulseAPK.app` | AppImage |
| `.\run.cmd` | `./run.sh` | `./run.sh` |

```sh
git clone https://github.com/deemoun/PulseAPK-Core.git
cd PulseAPK-Core
```

<details>
<summary>Debian / Ubuntu</summary>

```sh
sudo apt install libxkbcommon-dev libwayland-dev libx11-dev pkg-config
```

</details>

В разрабатываемой версии 3.4 встроен [PulseDEX 1.2.0](https://docs.rs/pulse-dex/1.2.0/pulse_dex/). В настройках можно выбрать режим сборки DEX и правок Smali. По умолчанию включён **Balanced**, также доступны **Fast** и **LowMemory**. Для импорта декодированных ресурсов Apktool нужен AAPT2 из Android SDK.

## Explore Code

### От поиска до нужной строки

1. Откройте **Explore Code** и выберите **Java** рядом с верхней строкой поиска. В Fossify Calculator 1.4.0 запрос `internal_storage_path` даёт два совпадения среди 5 280 классов. Откройте результат в `MainActivity`. Поле над кодом ищет только в текущем классе.
2. Нажмите **Рядом** и выберите строку в любой панели. Слева подсветится выражение Java, справа — соответствующие инструкции Smali. **F11** открывает код на весь экран.
3. Дважды щёлкните по имени класса или метода, чтобы открыть определение. Работает и **Ctrl+щелчок** (**⌘+щелчок** на macOS). Если подходят несколько сигнатур, выберите нужную. В контекстном меню есть команда **Найти использования**. Для перехода назад и вперёд используйте **Alt+←** и **Alt+→**.

![Метод MainActivity.onCreate в Java и Smali с подсветкой соответствующих строк](images/desktop/explore.png)

### Как читать Java

[PulseDEX](https://github.com/deemoun/pulse-dex) восстанавливает псевдокод для чтения. Режим **Читаемый** упрощает выражения и восстанавливает условия и циклы. Режим **Ближе к байткоду** сохраняет больше деталей. Когда важна конкретная инструкция, проверьте Smali.

В **Отчётах по методам** нажмите на счётчик, чтобы отфильтровать список. В примере ниже у 10 методов нет явных переходов и остаточных инструкций Smali. В `onCreate` остались 12 переходов и одна инструкция Smali, поэтому метод попал в группу **Со Smali**.

![Отчёты по методам MainActivity с выбранным onCreate](images/desktop/java.png)

- Сверните импорты или включите **Полные имена типов**, чтобы видеть пакеты импортированных типов. В разделе **Оформление** можно настроить шрифт, размер, межстрочный интервал и монохромный режим.
- Экспортируйте один класс в `.java` или все классы сразу. При полном экспорте в файле `classes.jsonl` сохраняются имена DEX, дескрипторы классов и отчёты по методам.
- Поиск по Java игнорирует регистр. Он и экспорт учитывают сохранённые правки Smali. Поиск по Smali учитывает регистр и, как переходы по символам и **APK Diff**, работает с APK на диске. В списке доступны первые 10 000 совпадений по 50 на странице.

### Быстрое открытие и настройка редактора

Нажмите **Ctrl+P** (**⌘P** на macOS) и введите часть имени класса. Например, по запросу `math` можно сразу перейти к `MainActivity` или `SettingsActivity`.

![Быстрое открытие классов Fossify Calculator](images/desktop/quick.png)

В разделе **Настройки → Оформление** можно включить монитор производительности. Вверху окна появятся время операции, пиковая память процесса, размер APK и количество классов. Кнопка **Сбросить расположение панелей** также вернёт исходный размер шрифта и настройки отображения кода.

### Редактирование и сравнение

Следующий класс открывается в текущей вкладке. Чтобы оставить оба класса открытыми, нажмите **+**. Вкладки можно перетаскивать. Нажмите на номер строки, чтобы добавить закладку. Закладки и недавние классы сохраняются отдельно для каждого APK.

Переключитесь на **Smali** и нажмите **Изменить**. Индикаторы на вкладке и в заголовке окна напомнят о несохранённых правках. Проверьте замены, сравните правки с оригиналом и сохраните их. Команда **Собрать и подписать** создаст отдельный APK. Чтобы сравнить две версии, откройте **APK Diff** и выберите предыдущий APK. В отчёт попадут добавленные, удалённые и изменённые классы и методы DEX.

| [Обзор APK](images/desktop/overview.png) | [Редактор Smali](images/desktop/editor.png) |
| --- | --- |
| ![Пакет, версии SDK, архитектуры, хеш и сертификат Calculator](images/desktop/overview.png) | ![Редактирование MainActivity с подсветкой синтаксиса](images/desktop/editor.png) |

## Декомпиляция и сборка

Включите обе опции декодирования. Отредактируйте файлы в созданной папке и сохраните скрытый каталог `.pulseapk/`. Имя папки станет предложенным именем APK. Если включена подпись, вы получите два файла.

| Decompile | Build APK |
| --- | --- |
| [![Decompile · Calculator.apk](images/desktop/decode.png)](images/desktop/decode.png) | [![Build APK · Calculator](images/desktop/build.png)](images/desktop/build.png) |

```text
Workspace/
├── Calculator/
│   ├── .pulseapk/
│   ├── AndroidManifest.xml
│   ├── res/
│   └── smali/
└── build/
    ├── Calculator.apk
    └── Calculator_signed.apk
```

## Patch APK

Измените версию или название приложения. Чтобы сохранить исходные DEX, оставьте обе опции декодирования выключенными.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Проверьте APK или папку с правками. Разверните категорию, чтобы изучить совпадения. Само по себе совпадение не доказывает наличие уязвимости. Отчёт можно сохранить в JSON или TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

По умолчанию встроенная подпись использует локальный отладочный ключ. Чтобы обновить приложение, выберите исходный ключ из хранилища JKS или PKCS#12. Через ADB можно установить APK и записать видео с экрана.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Горячие клавиши

| Windows / Linux | macOS | PulseAPK |
| --- | --- | --- |
| Ctrl+O | ⌘O | Open APK |
| Ctrl+P | ⌘P | Quick open |
| Ctrl+Shift+O | ⇧⌘O | Open decoded folder |
| Ctrl+F | ⌘F | Filter classes |
| Ctrl+Shift+F | ⇧⌘F | Find in code |
| Ctrl+G | ⌘G | Go to line |
| F3 | F3 | Next match |
| Ctrl+H | ⌘H | Search and replace in Smali |
| Ctrl+Tab / Ctrl+Shift+Tab | Ctrl+Tab / Ctrl+Shift+Tab | Next / previous class |
| Ctrl+W | ⌘W | Close tab |
| F11 / Esc | F11 / Esc | Fullscreen code / exit |
| Ctrl+S | ⌘S | Save |
| Ctrl+Enter | ⌘Enter | Run |
| Ctrl+, | ⌘, | Settings |

---

[Руководство (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
