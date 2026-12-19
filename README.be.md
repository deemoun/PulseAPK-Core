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

<p align="center"><strong>Аналізуйце, рэдагуйце, збірайце і падпісвайце APK у Windows, macOS і Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Дапаможнік (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Змены

### 3.3.1

Выпраўлена адкрыццё і паўторная зборка APK F-Droid. Побач з кнопкай запуску бачны выбраны інструмент. Кансоль паказвае час выканання і больш зразумела тлумачыць памылкі архіва.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

У Resource Explorer праглядайце рэсурсы, пакеты і шрыфты Flutter. Параўноўвайце пераклады і выявы, выбірайце змены для падпісанай копіі.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Праглядайце маніфест, згортвайце элементы XML і параўноўвайце пераклады радкоў без дэкампіляцыі APK у папку.
- Шукайце спасылкі на рэсурсы ў XML і Smali. Змяняйце спалучэнні клавіш у наладах.
- Двойчы пстрыкніце па метадзе або класе, каб перайсці да азначэння. У меню рэдагавання можна скапіяваць код з падсветкай сінтаксісу.
- У наладах выберыце памер шрыфту, нумарацыю радкоў і плаўную пракрутку. Мінікарта аўтаматычна хаваецца, калі ўвесь код змяшчаецца на экране.

[Што новага ў 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- З PulseDEX 1.1.0 у Explore Code можна праглядаць псеўдакод Java побач са Smali і шукаць ва ўсіх файлах DEX.
- Правярайце замены ў Smali перад захаваннем. APK Diff параўноўвае класы і метады дзвюх зборак.

## Пачатак працы

Спампуйце пакет для сваёй сістэмы з паспяховай зборкі. Каб сабраць праграму з зыходнага кода, усталюйце стабільны Rust з Cargo, а на macOS таксама Python 3. Запусціце скрыпт з кораня рэпазіторыя.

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

Перацягніце APK у акно. Выбар захоўваецца пры пераходзе паміж укладкамі. Адфільтруйце класы паводле назвы пакета, адкрыйце клас і захавайце змены. **Rebuild & sign** створыць падпісаную копію.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

У агульным пошуку выберыце **Java** і знайдзіце `internal_storage_path` у Fossify Calculator. Адкрыйце вынік у `MainActivity` і націсніце **Split view**, каб параўнаць псеўдакод Java з інструкцыямі Smali. Пошук па Java ўлічвае захаваныя змены Smali. Кнопка **+** адкрывае новую ўкладку, а **APK Diff** параўноўвае класы і метады дзвюх версій.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Дэкампіляцыя і зборка

Уключыце абодва параметры дэкадавання. Адрэдагуйце файлы ў створанай папцы і захавайце схаваны каталог `.pulseapk/`. Назва папкі стане прапанаванай назвай APK. Калі подпіс уключаны, вы атрымаеце два файлы.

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

Змяніце версію або назву праграмы. Каб захаваць зыходныя DEX, пакіньце абодва параметры дэкадавання выключанымі.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Праверце APK ці папку са зменамі. Разгарніце катэгорыю, каб убачыць супадзенні. Супадзенне само па сабе не сведчыць пра ўразлівасць. Справаздачу можна захаваць у JSON ці TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Для ўбудаванага подпісу стандартна выкарыстоўваецца лакальны тэставы ключ. Для абнаўлення выберыце зыходны ключ са сховішча JKS або PKCS#12. Праз ADB можна ўсталяваць APK і запісаць відэа з экрана.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Спалучэнні клавіш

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

[Дапаможнік (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
