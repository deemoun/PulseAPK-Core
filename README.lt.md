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

<p align="center"><strong>Tyrinėkite, redaguokite, kompiliuokite ir pasirašykite APK failus „Windows“, „macOS“ ir „Linux“ sistemose.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Vadovas (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Pakeitimai

### 3.3.1

Pataisytas „F-Droid“ APK failų atidarymas ir pakartotinis surinkimas. Šalia paleidimo mygtuko matomas naudojamas įrankis. Konsolė rodo vykdymo trukmę ir aiškiau paaiškina archyvo klaidas.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Naudodami Resource Explorer naršykite Flutter išteklius, paketus ir šriftus. Palyginkite vertimus ir vaizdus, pasirinkite pakeitimus, kuriuos norite įtraukti į pasirašytą kopiją.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Peržiūrėkite manifestą, suskleiskite XML elementus ir palyginkite vertimus tiesiai APK faile, nedekompiliuodami jo į aplanką.
- Ieškokite nuorodų į išteklius XML ir Smali failuose. Nuostatose keiskite sparčiuosius klavišus.
- Dukart spustelėkite metodo arba klasės pavadinimą, kad atvertumėte apibrėžtį. Redagavimo meniu galite kopijuoti kodą su paryškinta sintakse.
- Nuostatose galite keisti šrifto dydį, rodyti eilučių numerius ir įjungti sklandų slinkimą. Kai matomos visos eilutės, kodo miniatiūra automatiškai paslepiama.

[3.2.0 versijos pastabos](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Naudojant PulseDEX 1.1.0, Explore Code rodo Java pseudokodą šalia Smali kodo ir leidžia ieškoti visuose DEX failuose.
- Prieš įrašydami peržiūrėkite Smali pakeitimus. APK Diff palygina dviejų versijų klases ir metodus.

## Darbo pradžia

Atsisiųskite savo sistemai skirtą paketą iš sėkmingos komponavimo užduoties. Jei kompiliuojate iš pirminio kodo, įdiekite stabilią „Rust“ versiją su „Cargo“, o „macOS“ sistemoje ir „Python 3“. Paleiskite scenarijų iš šakninio saugyklos aplanko.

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

Nuvilkite APK į langą. Pasirinkimas išlieka keičiant korteles. Filtruokite klases pagal paketo pavadinimą, atverkite klasę, redaguokite ir išsaugokite pakeitimus. **Rebuild & sign** sukuria pasirašytą kopiją.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Visuotinėje paieškoje pasirinkite **Java** ir programoje Fossify Calculator ieškokite `internal_storage_path`. Atverkite rezultatą klasėje `MainActivity` ir pasirinkite **Split view**, kad palygintumėte Java pseudokodą su Smali instrukcijomis. Java paieškoje atsižvelgiama į įrašytus Smali pakeitimus. Mygtukas **+** atveria naują kortelę. **APK Diff** palygina dviejų versijų klases ir metodus.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Dekompiliavimas ir pakartotinis kompiliavimas

Įjunkite abi dekodavimo parinktis. Redaguokite sukurto aplanko failus ir išsaugokite paslėptą aplanką `.pulseapk/`. APK failui siūlomas aplanko pavadinimas. Įjungus pasirašymą sukuriami du failai.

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

Pakeiskite versiją arba rodomą programėlės pavadinimą. Jei norite išlaikyti pradinius DEX failus, abi dekodavimo parinktis palikite išjungtas.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Patikrinkite APK arba redaguotą aplanką. Išskleiskite kategoriją ir peržiūrėkite atitikmenis. Vien atitikmuo neįrodo pažeidžiamumo. Ataskaitą galima eksportuoti JSON arba TXT formatu.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Įtaisytasis pasirašymo įrankis pagal numatytąsias nuostatas naudoja vietinį bandymo raktą. Atnaujindami pasirinkite pradinį raktą iš JKS arba PKCS#12 saugyklos. Per ADB galite įdiegti APK ir įrašyti ekrano vaizdą.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Spartieji klavišai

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

[Vadovas (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
