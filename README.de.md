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

<p align="center"><strong>APKs unter Windows, macOS und Linux untersuchen, bearbeiten, neu erstellen und signieren.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Handbuch (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Änderungen

### 3.3.1

Das Öffnen und erneute Erstellen von F-Droid-APKs wurde korrigiert. Neben der Startschaltfläche steht das verwendete Werkzeug. Die Konsole zeigt die Laufzeit und erklärt Archivfehler verständlicher.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Im Resource Explorer lassen sich Flutter-Assets, Pakete und Schriften durchsuchen. Vergleiche Übersetzungen und Bilder und wähle die Änderungen für die signierte Kopie aus.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Manifest anzeigen, XML-Elemente einklappen und Übersetzungen direkt in der APK vergleichen, ohne sie in einen Ordner zu dekompilieren.
- Verweise auf Ressourcen in XML und Smali finden und Tastenkürzel in den Einstellungen anpassen.
- Ein Doppelklick auf eine Methode oder Klasse öffnet ihre Definition. Über das Menü „Bearbeiten“ lässt sich Code mit Syntaxhervorhebung kopieren.
- Schriftgröße, Zeilennummern und sanftes Scrollen lassen sich in den Einstellungen anpassen. Die Minimap verschwindet automatisch, wenn alle Zeilen sichtbar sind.

[Versionshinweise zu 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Mit PulseDEX 1.1.0 zeigt Explore Code Java-Pseudocode und Smali nebeneinander und durchsucht alle DEX-Dateien.
- Prüfe Ersetzungen in Smali vor dem Speichern. APK Diff vergleicht Klassen und Methoden zweier Builds.

## Erste Schritte

Lade das Paket für dein System aus einem erfolgreichen Build herunter. Zum Starten aus dem Quellcode brauchst du die stabile Rust-Toolchain mit Cargo und unter macOS zusätzlich Python 3. Führe das passende Skript im Projektverzeichnis aus.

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

Ziehe eine APK ins Fenster. Die Auswahl bleibt beim Wechsel zwischen den Ansichten erhalten. Filtere die Klassen nach Paket, öffne eine Klasse, bearbeite sie und speichere die Änderungen. Mit **Rebuild & sign** erstellst du eine signierte Kopie.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Wähle in der globalen Suche **Java** und suche in Fossify Calculator nach `internal_storage_path`. Öffne den Treffer in `MainActivity` und vergleiche mit **Split view** den Java-Pseudocode mit den Smali-Anweisungen. Die Java-Suche berücksichtigt gespeicherte Smali-Änderungen. Mit **+** öffnest du einen weiteren Tab. **APK Diff** vergleicht Klassen und Methoden zweier Versionen.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Dekompilieren und neu erstellen

Aktiviere beide Dekodieroptionen. Bearbeite die Dateien im erzeugten Ordner und behalte das versteckte Verzeichnis `.pulseapk/`. Der Ordnername wird als APK-Name vorgeschlagen. Mit aktivierter Signatur entstehen zwei Dateien.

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

Ändere Versionsnummer oder App-Namen. Lass beide Dekodieroptionen ausgeschaltet, um die DEX-Dateien unverändert zu übernehmen.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Untersuche die APK oder den bearbeiteten Ordner. Klappe eine Kategorie auf und prüfe die Treffer. Ein Treffer allein belegt keine Schwachstelle. Berichte lassen sich als JSON oder TXT exportieren.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

Die integrierte Signatur verwendet standardmäßig einen lokalen Testschlüssel. Für ein Update brauchst du den ursprünglichen Schlüssel. Wähle dafür einen JKS- oder PKCS#12-Schlüsselspeicher. Mit ADB kannst du die App installieren und den Bildschirm aufnehmen.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Tastenkürzel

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

[Handbuch (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
