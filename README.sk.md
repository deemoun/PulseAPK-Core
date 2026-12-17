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

<p align="center"><strong>Prezerajte, upravujte, zostavujte a podpisujte APK vo Windows, macOS a Linuxe.</strong></p>

[GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Príručka (EN)](RUST_DESKTOP.md) · [PulseAPK 3.1.0](README.md)

![PulseAPK 3.0.0 · Explore Smali Code · Fossify Calculator](images/desktop/explore.png)

## Začíname

Stiahnite si balík pre svoj systém z úspešného zostavenia. Na zostavenie zo zdrojového kódu potrebujete stabilný Rust s nástrojom Cargo a na macOS aj Python 3. Spustite skript v koreňovom priečinku repozitára.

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

Presuňte APK do okna. Výber sa pri prepínaní kariet zachová. Filtrujte triedy podľa balíka, otvorte triedu, upravte ju a uložte zmeny. **Rebuild & sign** vytvorí podpísanú kópiu.

## Dekompilácia a zostavenie

Zapnite obe možnosti dekódovania. Upravte súbory vo vytvorenom priečinku a ponechajte skrytý adresár `.pulseapk/`. Názov priečinka sa ponúkne ako názov APK. Pri zapnutom podpisovaní vzniknú dva súbory.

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

Zmeňte verziu alebo zobrazovaný názov aplikácie. Ak chcete zachovať pôvodné súbory DEX, vypnite obe možnosti dekódovania.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Skontrolujte APK alebo upravený priečinok. Rozbaľte kategóriu a prezrite si zhody. Samotná zhoda nepotvrdzuje zraniteľnosť. Správu môžete uložiť ako JSON alebo TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Vstavané podpisovanie používa miestny ladiaci kľúč. Pri aktualizácii vyberte pôvodný kľúč z úložiska JKS alebo PKCS#12. Pomocou ADB môžete nainštalovať APK a nahrávať obrazovku.

![Settings · JKS · PKCS#12](images/desktop/settings.png)

## Klávesové skratky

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

[Príručka (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
