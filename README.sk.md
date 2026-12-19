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

<p align="center"><strong>Prezerajte, upravujte, zostavujte a podpisujte APK vo Windows, macOS a Linuxe.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Príručka (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Zmeny

### 3.3.1

Opravili sme otváranie a opätovné zostavenie APK F-Droidu. Vedľa tlačidla spustenia vidíte použitý nástroj. Konzola zobrazuje čas vykonávania a zrozumiteľnejšie vysvetľuje chyby archívu.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

V Resource Explorer môžete prehliadať zdroje, balíky a písma Flutteru. Porovnajte preklady a obrázky a vyberte zmeny pre podpísanú kópiu.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Prezerajte si manifest, zbaľte prvky XML a porovnávajte preklady priamo v APK bez dekompilácie do priečinka.
- Vyhľadajte odkazy na zdroje v XML a Smali. V nastaveniach si upravte klávesové skratky.
- Dvojitým kliknutím na metódu alebo triedu prejdete na jej definíciu. V ponuke úprav môžete skopírovať kód so zvýraznením syntaxe.
- V nastaveniach upravíte veľkosť písma, číslovanie riadkov a plynulé posúvanie. Minimapa sa automaticky skryje, keď sú viditeľné všetky riadky.

[Poznámky k verzii 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Vďaka PulseDEX 1.1.0 zobrazuje Explore Code pseudokód Java vedľa Smali a umožňuje vyhľadávať vo všetkých súboroch DEX.
- Pred uložením skontrolujte náhľad zmien v Smali. APK Diff porovná triedy a metódy dvoch zostáv.

## Začíname

Stiahnite si balík pre svoj systém z úspešného zostavenia. Na zostavenie zo zdrojového kódu potrebujete stabilný Rust s nástrojom Cargo a na macOS aj Python 3. Spustite skript v koreňovom priečinku repozitára.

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

Presuňte APK do okna. Výber sa pri prepínaní kariet zachová. Filtrujte triedy podľa balíka, otvorte triedu, upravte ju a uložte zmeny. **Rebuild & sign** vytvorí podpísanú kópiu.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

V globálnom vyhľadávaní vyberte **Java** a v aplikácii Fossify Calculator vyhľadajte `internal_storage_path`. Otvorte výsledok v triede `MainActivity` a pomocou **Split view** porovnajte pseudokód Java s inštrukciami Smali. Vyhľadávanie v Jave zahŕňa uložené úpravy Smali. Tlačidlo **+** otvorí novú kartu. **APK Diff** porovná triedy a metódy dvoch verzií.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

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

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Klávesové skratky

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

[Príručka (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
