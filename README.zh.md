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

<p align="center"><strong>在 Windows、macOS 和 Linux 上查看、编辑、重新构建和签名 APK。</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [使用指南 (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## 更新记录

### 3.3.1

修复了打开和重新构建 F-Droid APK 时的问题。运行按钮旁会显示所用工具，控制台会显示耗时和更清晰的压缩包错误说明。

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

在 Resource Explorer 中浏览 Flutter 资源、软件包和字体。对比翻译和图片，选择要包含在签名副本中的更改。

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- 直接在 APK 中查看清单、折叠 XML 元素并比较字符串翻译，无需先反编译到文件夹。
- 在 XML 和 Smali 中查找资源引用，并在设置中自定义快捷键。
- 双击方法或类即可跳转到定义。通过编辑菜单复制代码时，可以保留语法高亮。
- 在设置中调整字号、行号显示和平滑滚动。所有代码行都可见时，代码缩略图会自动隐藏。

[3.2.0 版本说明](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Explore Code 集成了 PulseDEX 1.1.0，支持并排查看 Java 伪代码和 Smali，也能搜索所有 DEX 文件。
- 保存前可预览 Smali 替换结果。使用 APK Diff 比较两个版本的类和方法。

## 快速入门

从成功的构建记录中下载适合当前平台的安装包。如果要从源码构建，请安装稳定版 Rust 和 Cargo。macOS 还需要 Python 3。在仓库根目录运行对应脚本。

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

把 APK 拖入窗口，切换标签页时会保留所选文件。按包名筛选类，打开目标类并编辑、保存。点击 **Rebuild & sign** 即可生成已签名的副本。

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

在全局搜索中选择 **Java**，在 Fossify Calculator 中搜索 `internal_storage_path`。打开 `MainActivity` 中的搜索结果，点击 **分屏**，对照查看 Java 伪代码和 Smali 指令。Java 搜索会包含已保存的 Smali 修改。点击 **+** 打开新标签页，使用 **APK Diff** 比较两个版本的类和方法。

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## 反编译与重新构建

启用资源和源码解码。在生成的目录中编辑文件，并保留隐藏目录 `.pulseapk/`。默认 APK 文件名取自目录名，可以修改。启用签名后会生成两个文件。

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

修改版本或应用显示名称。若要保留原始 DEX 文件，请关闭两个解码选项。

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

扫描 APK 或修改后的目录。展开类别可查看匹配情况。匹配结果仅供审查，不能单凭匹配判定存在漏洞。报告支持导出为 JSON 或 TXT。

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

内置签名默认使用本地调试密钥。更新已安装的应用时，请从 JKS 或 PKCS#12 密钥库中选择原签名密钥。配置 ADB 后，可以安装 APK 和录制屏幕。

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## 快捷键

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

[使用指南 (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
