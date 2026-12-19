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

<p align="center"><strong>Analiza, edita, recompila y firma APK en Windows, macOS y Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Guía (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Cambios

### 3.3.1

Se corrigieron la apertura y la reconstrucción de los APK de F-Droid. Junto al botón de inicio aparece la herramienta activa. La consola muestra el tiempo transcurrido y explica mejor los errores de archivo.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Explora recursos, paquetes y fuentes de Flutter en Resource Explorer. Compara traducciones e imágenes y elige qué cambios incluir en la copia firmada.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Consulta el manifiesto, contrae elementos XML y compara traducciones directamente en el APK sin descompilarlo en una carpeta.
- Busca referencias a recursos en XML y Smali. Personaliza los atajos de teclado en Ajustes.
- Haz doble clic en un método o una clase para ir a su definición. Desde el menú de edición puedes copiar código con resaltado de sintaxis.
- Ajusta el tamaño de letra, los números de línea y el desplazamiento suave en la configuración. El minimapa se oculta automáticamente cuando se ven todas las líneas.

[Notas de la versión 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Con PulseDEX 1.1.0, Explore Code muestra el pseudocódigo Java junto al código Smali y permite buscar en todos los archivos DEX.
- Revisa los reemplazos en Smali antes de guardar. APK Diff compara las clases y los métodos de dos compilaciones.

## Primeros pasos

Descarga el paquete para tu plataforma de una compilación correcta. Para compilar desde el código fuente, instala Rust estable con Cargo y, en macOS, Python 3. Ejecuta el script correspondiente desde la raíz del repositorio.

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

Arrastra un APK a la ventana. La selección se conserva al cambiar de pestaña. Filtra las clases por paquete, abre una, edítala y guarda los cambios. **Rebuild & sign** crea una copia firmada.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Elige **Java** en la búsqueda global y busca `internal_storage_path` en Fossify Calculator. Abre el resultado de `MainActivity` y usa **Split view** para comparar el pseudocódigo Java con las instrucciones Smali. La búsqueda en Java incluye los cambios guardados en Smali. Abre otra pestaña con **+** y compara las clases y los métodos de dos versiones con **APK Diff**.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Descompilar y recompilar

Activa ambas opciones de decodificación. Edita los archivos de la carpeta creada y conserva el directorio oculto `.pulseapk/`. El nombre de la carpeta se propone como nombre del APK. Si activas la firma, se generan dos archivos.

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

Cambia la versión o el nombre visible de la aplicación. Deja desactivadas ambas opciones de decodificación para conservar los DEX originales.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Analiza el APK o la carpeta editada. Despliega cada categoría para revisar las coincidencias. Una coincidencia por sí sola no demuestra que exista una vulnerabilidad. Exporta el informe en JSON o TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

La firma integrada usa una clave local de prueba por defecto. Para actualizar una aplicación instalada, selecciona su clave original en un almacén JKS o PKCS#12. Con ADB puedes instalar el APK y grabar la pantalla.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Atajos de teclado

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

[Guía (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
