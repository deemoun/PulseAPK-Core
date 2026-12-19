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

<p align="center"><strong>Inspectez, modifiez, recompilez et signez des APK sous Windows, macOS et Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Guide (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Changements

### 3.3.1

L’ouverture et la reconstruction des APK de F-Droid ont été corrigées. L’outil utilisé apparaît près du bouton de lancement. La console affiche la durée et explique plus clairement les erreurs d’archive.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Parcourez les ressources, les paquets et les polices Flutter dans Resource Explorer. Comparez les traductions et les images, puis sélectionnez les modifications à inclure dans la copie signée.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Consultez le manifeste, repliez les éléments XML et comparez les traductions directement dans l’APK sans le décompiler dans un dossier.
- Recherchez les références aux ressources dans XML et Smali. Personnalisez les raccourcis clavier dans les paramètres.
- Double-cliquez sur une méthode ou une classe pour accéder à sa définition. Le menu d’édition permet de copier le code avec sa coloration syntaxique.
- Réglez la taille de police, la numérotation des lignes et le défilement fluide dans les paramètres. La minicarte disparaît automatiquement quand toutes les lignes sont visibles.

[Notes de version 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Grâce à PulseDEX 1.1.0, Explore Code affiche le pseudo-code Java à côté du Smali et permet de parcourir tous les fichiers DEX avec une seule recherche.
- Vérifiez les remplacements dans le Smali avant de les enregistrer. APK Diff compare les classes et les méthodes de deux versions.

## Premiers pas

Téléchargez le paquet de votre plateforme depuis une compilation réussie. Pour compiler les sources, installez Rust stable avec Cargo et, sur macOS, Python 3. Lancez le script adapté à la racine du dépôt.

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

Déposez un APK dans la fenêtre. La sélection est conservée entre les onglets. Filtrez les classes par paquet, ouvrez une classe, modifiez-la et enregistrez. **Rebuild & sign** crée une copie signée.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Sélectionnez **Java** dans la recherche globale et cherchez `internal_storage_path` dans Fossify Calculator. Ouvrez le résultat de `MainActivity` et choisissez **Split view** pour comparer le pseudo-code Java aux instructions Smali. La recherche Java tient compte des modifications Smali enregistrées. Ouvrez un autre onglet avec **+** et comparez les classes et les méthodes de deux versions avec **APK Diff**.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Décompiler et recompiler

Activez les deux options de décodage. Modifiez les fichiers du dossier créé et conservez le répertoire caché `.pulseapk/`. Le nom du dossier est proposé pour l’APK. Si la signature est activée, vous obtenez deux fichiers.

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

Modifiez la version ou le nom affiché de l’application. Laissez les deux options de décodage désactivées pour conserver les fichiers DEX d’origine.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Analysez l’APK ou le dossier modifié. Dépliez une catégorie pour examiner les résultats. Une correspondance ne prouve pas à elle seule l’existence d’une faille. Exportez le rapport en JSON ou TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

La signature intégrée utilise par défaut une clé de test locale. Pour mettre à jour une application, sélectionnez sa clé d’origine dans un magasin JKS ou PKCS#12. Avec ADB, vous pouvez installer l’APK et enregistrer l’écran.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Raccourcis clavier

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

[Guide (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
