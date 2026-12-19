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

<p align="center"><strong>Tutki, muokkaa, kokoa ja allekirjoita APK-tiedostoja Windowsissa, macOS:ssä ja Linuxissa.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Opas (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Muutokset

### 3.3.1

F-Droidin APK-tiedostojen avaaminen ja uudelleenkoonti on korjattu. Käytettävä työkalu näkyy käynnistyspainikkeen vieressä. Konsoli näyttää suoritusajan ja selittää arkistovirheet selkeämmin.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Selaa Flutterin resursseja, paketteja ja fontteja Resource Explorerissa. Vertaa käännöksiä ja kuvia ja valitse allekirjoitettavaan kopioon sisällytettävät muutokset.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Tarkastele manifestia, supista XML-elementtejä ja vertaile käännöksiä suoraan APK:ssa purkamatta sitä kansioon.
- Etsi resurssiviittauksia XML- ja Smali-tiedostoista. Mukauta pikanäppäimiä asetuksissa.
- Siirry metodin tai luokan määrittelyyn kaksoisnapsauttamalla sen nimeä. Muokkausvalikosta voit kopioida koodin syntaksivärityksineen.
- Asetuksissa voit muuttaa fonttikokoa, näyttää rivinumerot ja ottaa käyttöön pehmeän vierityksen. Minikartta piilotetaan automaattisesti, kun kaikki rivit näkyvät.

[Version 3.2.0 julkaisutiedot](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- PulseDEX 1.1.0 tuo Explore Code -näkymään Java-pseudokoodin ja Smalin rinnakkain sekä haun kaikista DEX-tiedostoista.
- Esikatsele Smali-korvauksia ennen tallennusta. APK Diff vertaa kahden koontiversion luokkia ja metodeja.

## Aloittaminen

Lataa käyttöjärjestelmällesi sopiva paketti onnistuneesta koonnista. Jos käännät ohjelman lähdekoodista, asenna vakaa Rust ja Cargo sekä macOS:ssä Python 3. Suorita komentosarja tietovaraston juuresta.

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

Vedä APK ikkunaan. Valinta säilyy välilehteä vaihdettaessa. Rajaa luokat paketin nimellä, avaa luokka, muokkaa sitä ja tallenna muutokset. **Rebuild & sign** luo allekirjoitetun kopion.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Valitse yleishaussa **Java** ja hae merkkijonoa `internal_storage_path` Fossify Calculatorista. Avaa luokan `MainActivity` hakutulos ja vertaa Java-pseudokoodia Smali-käskyihin valitsemalla **Split view**. Java-haku huomioi tallennetut Smali-muutokset. Avaa uusi välilehti painikkeella **+**. **APK Diff** vertaa kahden version luokkia ja metodeja.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Purkaminen ja kokoaminen

Ota molemmat purkuvalinnat käyttöön. Muokkaa luodun kansion tiedostoja ja säilytä piilokansio `.pulseapk/`. Ohjelma ehdottaa kansion nimeä APK:n nimeksi. Kun allekirjoitus on käytössä, saat kaksi tiedostoa.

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

Vaihda versiota tai sovelluksen nimeä. Jätä molemmat purkuvalinnat pois käytöstä, jos haluat säilyttää alkuperäiset DEX-tiedostot.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Tarkista APK tai muokattu kansio. Avaa luokka nähdäksesi osumat. Pelkkä osuma ei osoita haavoittuvuutta. Tallenna raportti JSON- tai TXT-muodossa.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Sisäänrakennettu allekirjoitus käyttää oletuksena paikallista testiavainta. Valitse päivitystä varten alkuperäinen avain JKS- tai PKCS#12-avainsäilöstä. ADB:n avulla voit asentaa APK:n ja tallentaa näyttövideon.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Pikanäppäimet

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

[Opas (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
