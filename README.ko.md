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

<p align="center"><strong>Windows, macOS, Linux에서 APK를 분석하고 편집한 뒤 다시 빌드하고 서명하세요.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [사용 설명서 (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## 변경 사항

### 3.3.1

F-Droid APK를 열고 다시 빌드할 때 발생하던 문제를 수정했습니다. 실행 버튼 옆에 사용할 도구가 표시됩니다. 콘솔에서 소요 시간과 더 자세한 압축 파일 오류 설명을 확인할 수 있습니다.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Resource Explorer에서 Flutter 에셋, 패키지, 글꼴을 살펴보세요. 번역과 이미지를 비교하고 서명된 사본에 포함할 변경 사항을 선택할 수 있습니다.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- APK를 폴더에 디컴파일하지 않고 매니페스트를 확인하고 XML 요소를 접거나 문자열 번역을 비교할 수 있습니다.
- XML과 Smali에서 리소스 참조를 찾고 설정에서 키보드 단축키를 변경할 수 있습니다.
- 메서드나 클래스를 두 번 클릭하면 정의로 이동합니다. 편집 메뉴에서 구문 강조 색상을 유지한 채 코드를 복사할 수 있습니다.
- 설정에서 글꼴 크기, 줄 번호 표시, 부드러운 스크롤을 조정할 수 있습니다. 모든 줄이 화면에 들어오면 미니맵이 자동으로 숨겨집니다.

[3.2.0 릴리스 노트](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- PulseDEX 1.1.0을 통합해 Explore Code에서 Java 의사 코드와 Smali를 나란히 보고 모든 DEX 파일을 검색할 수 있습니다.
- 저장 전에 Smali 바꾸기 결과를 미리 볼 수 있습니다. APK Diff로 두 빌드의 클래스와 메서드를 비교할 수 있습니다.

## 시작하기

빌드에 성공한 실행 기록에서 운영체제에 맞는 패키지를 내려받으세요. 소스에서 빌드하려면 안정 버전의 Rust와 Cargo를 설치하세요. macOS에서는 Python 3도 필요합니다. 저장소 최상위 폴더에서 해당 스크립트를 실행하세요.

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

APK를 창에 끌어다 놓으세요. 탭을 전환해도 선택한 파일이 유지됩니다. 패키지 이름으로 클래스를 필터링하고 원하는 클래스를 열어 편집한 뒤 저장하세요. **Rebuild & sign**을 누르면 서명된 사본이 생성됩니다.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

전체 검색에서 **Java**를 선택하고 Fossify Calculator에서 `internal_storage_path`를 검색하세요. `MainActivity`의 검색 결과를 열고 **Split view**에서 Java 의사 코드와 Smali 명령어를 비교하세요. Java 검색에는 저장된 Smali 변경 사항이 반영됩니다. **+**로 새 탭을 열고 **APK Diff**로 두 버전의 클래스와 메서드를 비교할 수 있습니다.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## 디컴파일 및 다시 빌드

두 디코딩 옵션을 모두 켜세요. 생성된 폴더에서 파일을 편집하고 숨김 폴더 `.pulseapk/`를 유지하세요. 폴더 이름이 APK의 기본 이름으로 사용됩니다. 서명을 켜면 두 파일이 생성됩니다.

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

버전이나 앱 표시 이름을 변경하세요. 원본 DEX 파일을 유지하려면 두 디코딩 옵션을 모두 끄세요.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

APK 또는 편집한 폴더를 검사하세요. 범주를 펼치면 일치 항목을 확인할 수 있습니다. 일치 항목만으로 취약점이 확인되지는 않습니다. 보고서는 JSON 또는 TXT로 내보낼 수 있습니다.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

내장 서명 기능은 기본적으로 로컬 디버그 키를 사용합니다. 설치된 앱을 업데이트하려면 JKS 또는 PKCS#12 키 저장소에서 원래 서명 키를 선택하세요. ADB를 설정하면 APK를 설치하고 화면을 녹화할 수 있습니다.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## 키보드 단축키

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

[사용 설명서 (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
