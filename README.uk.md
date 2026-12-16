<p align="center">
  <img src="Resources/PulseAPK.png" width="88" height="88" alt="">
</p>
<h1 align="center">PulseAPK 3.1</h1>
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

[GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Посібник (EN)](RUST_DESKTOP.md) · [PulseAPK 3.1.0](README.md)

![PulseAPK 3.0.0 · Explore Smali Code · Fossify Calculator](images/desktop/explore.png)

## Початок роботи

Завантажте пакет для своєї системи з успішної збірки. Для збирання з вихідного коду встановіть стабільну версію Rust із Cargo, а на macOS також Python 3. Запустіть скрипт із кореня репозиторію.

| Windows x64 | macOS arm64 | Linux x64 |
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

## Explore Smali Code

Перетягніть APK у вікно. Вибраний файл зберігається під час переходу між вкладками. Відфільтруйте класи за назвою пакета, відкрийте клас, внесіть зміни й збережіть їх. Команда **Rebuild & sign** створить підписану копію.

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

![Settings · JKS · PKCS#12](images/desktop/settings.png)

## Клавіші швидкого доступу

| Windows / Linux | macOS | PulseAPK |
| --- | --- | --- |
| Ctrl+O | ⌘O | Open APK |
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
