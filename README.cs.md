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

<p align="center"><strong>Prohlížejte, upravujte, sestavujte a podepisujte APK ve Windows, macOS a Linuxu.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Příručka (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Změny

### 3.3.1

Opravili jsme otevírání a opětovné sestavení APK F-Droidu. Vedle tlačítka spuštění uvidíte použitý nástroj. Konzole zobrazuje dobu běhu a srozumitelněji vysvětluje chyby archivu.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

V Resource Explorer můžete procházet prostředky, balíčky a písma Flutteru. Porovnejte překlady a obrázky a vyberte změny pro podepsanou kopii.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Prohlížejte manifest, sbalujte prvky XML a porovnávejte překlady řetězců přímo v APK bez dekompilace do složky.
- Vyhledejte odkazy na zdroje v XML a Smali. V nastavení si přizpůsobte klávesové zkratky.
- Dvojitým kliknutím na metodu nebo třídu přejdete na její definici. Z nabídky úprav můžete kód zkopírovat se zvýrazněním syntaxe.
- V nastavení upravíte velikost písma, číslování řádků a plynulé posouvání. Minimapa se automaticky skryje, když jsou vidět všechny řádky.

[Poznámky k verzi 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Díky PulseDEX 1.1.0 zobrazuje Explore Code pseudokód Java vedle Smali a umožňuje vyhledávat ve všech souborech DEX.
- Před uložením zkontrolujte náhled změn ve Smali. APK Diff porovná třídy a metody dvou sestavení.

## Začínáme

Stáhněte si balíček pro svůj systém z úspěšného sestavení. Pro sestavení ze zdrojů nainstalujte stabilní Rust s nástrojem Cargo a na macOS také Python 3. Spusťte skript v kořenové složce repozitáře.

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

Přetáhněte APK do okna. Výběr se při přepínání karet zachová. Filtrujte třídy podle balíčku, otevřete třídu, upravte ji a uložte změny. **Rebuild & sign** vytvoří podepsanou kopii.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

V globálním vyhledávání vyberte **Java** a v aplikaci Fossify Calculator vyhledejte `internal_storage_path`. Otevřete výsledek v `MainActivity` a pomocí **Split view** porovnejte pseudokód Java s instrukcemi Smali. Vyhledávání v Javě zahrnuje uložené úpravy Smali. Tlačítko **+** otevře další kartu. **APK Diff** porovná třídy a metody dvou verzí.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Dekompilace a sestavení

Zapněte obě možnosti dekódování. Upravte soubory ve vytvořené složce a ponechte skrytý adresář `.pulseapk/`. Název složky se nabídne jako název APK. Při zapnutém podepisování vzniknou dva soubory.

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

Změňte verzi nebo zobrazovaný název aplikace. Pokud chcete ponechat původní soubory DEX, vypněte obě možnosti dekódování.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Zkontrolujte APK nebo upravenou složku. Rozbalte kategorii a projděte shody. Samotná shoda nedokazuje zranitelnost. Zprávu lze uložit ve formátu JSON nebo TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Vestavěné podepisování používá místní ladicí klíč. Při aktualizaci vyberte původní klíč z úložiště JKS nebo PKCS#12. Pomocí ADB můžete nainstalovat APK a nahrávat obrazovku.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Klávesové zkratky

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

[Příručka (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
