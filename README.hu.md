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

<p align="center"><strong>APK-fájlok vizsgálata, szerkesztése, újraépítése és aláírása Windows, macOS és Linux rendszeren.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Útmutató (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Változások

### 3.3.1

Javítottuk az F-Droid APK-k megnyitását és újraépítését. Az indítógomb mellett látható a használt eszköz. A konzol mutatja a futási időt és érthetőbben magyarázza az archívum hibáit.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

A Resource Explorer segítségével böngészheted a Flutter erőforrásait, csomagjait és betűtípusait. Hasonlítsd össze a fordításokat és a képeket, majd válaszd ki az aláírt másolatba kerülő módosításokat.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- A jegyzékfájl megtekintéséhez, az XML-elemek összecsukásához és a fordítások összevetéséhez nem kell az APK-t mappába kibontani.
- Keress erőforrás-hivatkozásokat az XML- és Smali-fájlokban. A gyorsbillentyűket a beállításokban módosíthatod.
- A metódus vagy osztály definícióját dupla kattintással nyithatod meg. A szerkesztés menüből szintaxiskiemeléssel másolhatod a kódot.
- A beállításokban módosíthatod a betűméretet, a sorszámozást és a finom görgetést. A minitérkép automatikusan eltűnik, ha minden sor látható.

[A 3.2.0 újdonságai](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- A PulseDEX 1.1.0 segítségével az Explore Code egymás mellett jeleníti meg a Java pszeudokódot és a Smali kódot, és az összes DEX-fájlban keres.
- Mentés előtt ellenőrizheted a Smali-cseréket. Az APK Diff összehasonlítja két verzió osztályait és metódusait.

## Első lépések

Töltsd le a rendszeredhez tartozó csomagot egy sikeres fordításból. Forrásból történő fordításhoz telepítsd a stabil Rust eszközkészletet a Cargóval, macOS-en pedig a Python 3-at is. A szkriptet a projekt gyökérkönyvtárából futtasd.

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

Húzd az APK-t az ablakba. A kijelölés lapváltáskor is megmarad. Szűrd az osztályokat csomagnév szerint, nyiss meg egy osztályt, szerkeszd, majd mentsd el. A **Rebuild & sign** aláírt másolatot készít.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

A globális keresőben válaszd a **Java** lehetőséget, és keress rá az `internal_storage_path` szövegre a Fossify Calculator alkalmazásban. Nyisd meg a `MainActivity` találatát, majd a **Split view** nézetben hasonlítsd össze a Java pszeudokódot a Smali utasításokkal. A Java-keresés figyelembe veszi a mentett Smali-módosításokat. A **+** új lapot nyit, az **APK Diff** pedig összehasonlítja két verzió osztályait és metódusait.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Visszafejtés és újraépítés

Kapcsold be mindkét dekódolási lehetőséget. Szerkeszd a létrehozott mappa fájljait, és őrizd meg a rejtett `.pulseapk/` könyvtárat. A program a mappa nevét ajánlja fel az APK neveként. Bekapcsolt aláírás mellett két fájl készül.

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

Módosítsd a verziót vagy az alkalmazás megjelenített nevét. Az eredeti DEX-fájlok megőrzéséhez hagyd kikapcsolva mindkét dekódolási lehetőséget.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Vizsgáld meg az APK-t vagy a szerkesztett mappát. A találatokhoz nyisd le a kategóriát. Egy találat önmagában nem bizonyít sérülékenységet. A jelentés JSON vagy TXT formátumban menthető.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

A beépített aláírás alapértelmezés szerint helyi tesztkulcsot használ. Frissítéshez válaszd ki az eredeti kulcsot a JKS vagy PKCS#12 kulcstárból. Az ADB segítségével telepítheted az APK-t és képernyőfelvételt készíthetsz.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Billentyűparancsok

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

[Útmutató (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
