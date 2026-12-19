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

<p align="center"><strong>Uuri, muuda, koosta ja allkirjasta APK-faile Windowsis, macOS-is ja Linuxis.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Juhend (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Muudatused

### 3.3.1

Parandasime F-Droidi APK-de avamise ja uuesti koostamise. Käivitusnupu kõrval näed kasutatavat tööriista. Konsool näitab kulunud aega ja selgitab arhiivivigu täpsemalt.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Resource Explorer võimaldab sirvida Flutteri ressursse, pakette ja fonte. Võrdle tõlkeid ja pilte ning vali allkirjastatud koopiasse lisatavad muudatused.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Vaata manifesti, ahenda XML-elemente ja võrdle tõlkeid otse APK-s ilma seda kausta dekompileerimata.
- Otsi ressursiviiteid XML-ist ja Smalist. Kohanda seadetes kiirklahve.
- Meetodi või klassi definitsiooni avamiseks tee selle nimel topeltklõps. Redigeerimismenüüst saad koodi kopeerida koos süntaksi esiletõstuga.
- Seadetes saad muuta fondi suurust, kuvada reanumbreid ja lubada sujuva kerimise. Minikaart peidetakse automaatselt, kui kõik read on nähtaval.

[Versiooni 3.2.0 väljalaskemärkmed](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- PulseDEX 1.1.0 abil saab vaates Explore Code kuvada Java pseudokoodi ja Smalit kõrvuti ning otsida kõigist DEX-failidest.
- Enne salvestamist saab Smali asendused üle vaadata. APK Diff võrdleb kahe versiooni klasse ja meetodeid.

## Alustamine

Laadi õnnestunud järgust alla oma süsteemile sobiv pakett. Lähtekoodist koostamiseks paigalda stabiilne Rust koos Cargoga ning macOS-is ka Python 3. Käivita skript hoidla juurkaustas.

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

Lohista APK aknasse. Valik säilib vahekaartide vahetamisel. Filtreeri klasse paketi nime järgi, ava klass, muuda seda ja salvesta. **Rebuild & sign** loob allkirjastatud koopia.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Vali üldotsingus **Java** ja otsi rakendusest Fossify Calculator teksti `internal_storage_path`. Ava klassi `MainActivity` vaste ja vali **Split view**, et võrrelda Java pseudokoodi Smali käskudega. Java otsing arvestab salvestatud Smali muudatusi. Nupp **+** avab uue vahekaardi. **APK Diff** võrdleb kahe versiooni klasse ja meetodeid.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Dekompileerimine ja koostamine

Lülita sisse mõlemad dekodeerimisvalikud. Muuda loodud kaustas olevaid faile ja säilita peidetud kaust `.pulseapk/`. APK nimeks pakutakse kausta nime. Allkirjastamise korral luuakse kaks faili.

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

Muuda versiooni või rakenduse kuvatavat nime. Algsete DEX-failide säilitamiseks jäta mõlemad dekodeerimisvalikud välja.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Kontrolli APK-d või muudetud kausta. Vastete vaatamiseks ava kategooria. Vaste üksi ei tõenda turvanõrkust. Aruande saad salvestada JSON- või TXT-vormingus.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Sisseehitatud allkirjastamine kasutab vaikimisi kohalikku testvõtit. Uuendamiseks vali algne võti JKS- või PKCS#12-võtmehoidlast. ADB abil saad APK paigaldada ja ekraanivideot salvestada.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Kiirklahvid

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

[Juhend (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
