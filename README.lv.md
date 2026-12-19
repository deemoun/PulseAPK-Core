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

<p align="center"><strong>Pārbaudiet, rediģējiet, kompilējiet un parakstiet APK failus operētājsistēmās Windows, macOS un Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Rokasgrāmata (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Izmaiņas

### 3.3.1

Novērstas problēmas ar F-Droid APK failu atvēršanu un atkārtotu būvēšanu. Blakus palaišanas pogai redzams izmantotais rīks. Konsole rāda izpildes laiku un skaidrāk izskaidro arhīva kļūdas.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Pārlūkojiet Flutter resursus, pakotnes un fontus rīkā Resource Explorer. Salīdziniet tulkojumus un attēlus un izvēlieties parakstītajā kopijā iekļaujamās izmaiņas.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Skatiet manifestu, sakļaujiet XML elementus un salīdziniet tulkojumus tieši APK failā, to nedekompilējot mapē.
- Meklējiet atsauces uz resursiem XML un Smali failos. Iestatījumos pielāgojiet īsinājumtaustiņus.
- Veiciet dubultklikšķi uz metodes vai klases nosaukuma, lai atvērtu tās definīciju. Rediģēšanas izvēlnē var kopēt kodu ar sintakses izcēlumu.
- Iestatījumos var mainīt fonta lielumu, rādīt rindu numurus un ieslēgt vienmērīgu ritināšanu. Ja visas rindas ir redzamas, minikarte tiek automātiski paslēpta.

[Versijas 3.2.0 piezīmes](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Ar PulseDEX 1.1.0 skatā Explore Code var aplūkot Java pseidokodu līdzās Smali kodam un meklēt visos DEX failos.
- Pirms saglabāšanas var pārbaudīt aizstājumus Smali kodā. APK Diff salīdzina divu versiju klases un metodes.

## Darba sākšana

Lejupielādējiet savai sistēmai atbilstošo pakotni no veiksmīga būvējuma. Kompilēšanai no pirmkoda instalējiet stabilo Rust versiju ar Cargo un macOS vidē arī Python 3. Palaidiet skriptu repozitorija saknes mapē.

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

Ievelciet APK logā. Pārslēdzot cilnes, izvēle saglabājas. Filtrējiet klases pēc pakotnes nosaukuma, atveriet klasi, rediģējiet un saglabājiet izmaiņas. **Rebuild & sign** izveido parakstītu kopiju.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Globālajā meklēšanā izvēlieties **Java** un lietotnē Fossify Calculator meklējiet `internal_storage_path`. Atveriet rezultātu klasē `MainActivity` un izvēlieties **Split view**, lai salīdzinātu Java pseidokodu ar Smali instrukcijām. Java meklēšanā tiek ņemtas vērā saglabātās Smali izmaiņas. Ar **+** atveriet jaunu cilni. **APK Diff** salīdzina divu versiju klases un metodes.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Dekompilēšana un atkārtota kompilēšana

Ieslēdziet abas dekodēšanas opcijas. Rediģējiet failus izveidotajā mapē un saglabājiet slēpto mapi `.pulseapk/`. Mapes nosaukums tiek piedāvāts kā APK nosaukums. Ja parakstīšana ir ieslēgta, iegūsiet divus failus.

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

Mainiet versiju vai lietotnes redzamo nosaukumu. Lai saglabātu sākotnējos DEX failus, atstājiet abas dekodēšanas opcijas izslēgtas.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Pārbaudiet APK vai rediģēto mapi. Izvērsiet kategoriju, lai skatītu atbilstības. Atbilstība pati par sevi nepierāda ievainojamību. Pārskatu var eksportēt JSON vai TXT formātā.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Iebūvētā parakstīšana pēc noklusējuma izmanto vietējo testa atslēgu. Atjaunināšanai izvēlieties sākotnējo atslēgu no JKS vai PKCS#12 atslēgu krātuves. Ar ADB var instalēt APK un ierakstīt ekrānu.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Īsinājumtaustiņi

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

[Rokasgrāmata (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
