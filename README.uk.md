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

<p align="center"><strong>Аналізуйте, редагуйте, збирайте й підписуйте APK у Windows, macOS і Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Посібник (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Зміни

### 3.3.1

Виправлено відкриття й повторне збирання APK F-Droid. Біля кнопки запуску видно вибраний інструмент. Консоль показує час виконання та зрозуміліше пояснює помилки архіву.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

У Resource Explorer можна переглядати ресурси, пакети та шрифти Flutter, порівнювати переклади й зображення. Перед збиранням виберіть зміни для підписаної копії APK.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Переглядайте маніфест, згортайте елементи XML і порівнюйте переклади рядків без декомпіляції APK у папку.
- Шукайте посилання на ресурси в XML і Smali. Змінюйте сполучення клавіш у налаштуваннях.
- Двічі клацніть метод або клас, щоб перейти до визначення. У меню редагування можна скопіювати код із підсвічуванням синтаксису.
- У налаштуваннях виберіть розмір шрифту, номери рядків і плавне прокручування. Мінікарта автоматично ховається, коли весь код уміщується на екрані.

[Що нового у 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Завдяки PulseDEX 1.1.0 в Explore Code можна переглядати псевдокод Java поруч зі Smali та шукати в усіх файлах DEX.
- Перевіряйте заміни в Smali перед збереженням. APK Diff порівнює класи й методи двох збірок.

## Початок роботи

Завантажте пакет для своєї системи з успішної збірки. Для збирання з вихідного коду встановіть стабільну версію Rust із Cargo, а на macOS також Python 3. Запустіть скрипт із кореня репозиторію.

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

## Explore Code

Перетягніть APK у вікно. Вибраний файл зберігається під час переходу між вкладками. Відфільтруйте класи за назвою пакета, відкрийте клас, внесіть зміни й збережіть їх. Команда **Rebuild & sign** створить підписану копію.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Виберіть **Java** у глобальному пошуку та знайдіть `internal_storage_path` у Fossify Calculator. Відкрийте результат у `MainActivity` і натисніть **Поруч**, щоб порівняти псевдокод Java з інструкціями Smali. Пошук у Java враховує збережені зміни Smali. Кнопка **+** відкриває нову вкладку, а **APK Diff** порівнює класи й методи двох версій.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Декомпіляція та збирання

Увімкніть обидва параметри декодування. Відредагуйте файли у створеній теці й збережіть прихований каталог `.pulseapk/`. Назва теки стане запропонованою назвою APK. Якщо підписування ввімкнено, ви отримаєте два файли.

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

Змініть версію або назву застосунку. Щоб зберегти початкові DEX, залиште обидва параметри декодування вимкненими.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Перевірте APK або теку зі змінами. Розгорніть категорію для перегляду збігів. Сам збіг не підтверджує наявності вразливості. Звіт можна експортувати у JSON або TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

За замовчуванням вбудоване підписування використовує локальний ключ налагодження. Для оновлення виберіть початковий ключ зі сховища JKS або PKCS#12. Через ADB можна встановити APK і записати відео з екрана.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Клавіші швидкого доступу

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

[Посібник (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
