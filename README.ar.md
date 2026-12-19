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

<p align="center"><strong>افحص ملفات APK وعدّلها وأعد بناءها ووقّعها على Windows وmacOS وLinux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [الدليل (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## التغييرات

### 3.3.1

أصلحنا مشكلات فتح ملفات APK الخاصة بتطبيق F-Droid وإعادة بنائها. تظهر الأداة المستخدمة بجوار زر التشغيل، وتعرض وحدة التحكم الوقت المستغرق وتشرح أخطاء الأرشيف بوضوح أكبر.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

استعرض موارد Flutter وحزمه وخطوطه في Resource Explorer. قارن الترجمات والصور واختر التغييرات التي تريد تضمينها في النسخة الموقّعة.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- تصفّح ملف البيان واطوِ عناصر XML وقارن ترجمات النصوص مباشرة داخل APK دون فكّه في مجلد.
- ابحث عن مراجع الموارد في XML وSmali وخصّص اختصارات لوحة المفاتيح في الإعدادات.
- انقر مرتين على دالة أو فئة للانتقال إلى تعريفها. يمكنك نسخ الكود مع تلوين الصياغة من قائمة التحرير.
- اضبط حجم الخط وأرقام الأسطر والتمرير السلس من الإعدادات. تختفي الخريطة المصغرة تلقائيًا عندما تظهر جميع الأسطر على الشاشة.

[ملاحظات الإصدار 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

<div dir="rtl">

- بفضل PulseDEX 1.1.0، يعرض Explore Code الكود التقريبي بلغة Java بجانب Smali ويتيح البحث في جميع ملفات DEX.
- يمكنك معاينة الاستبدالات في Smali قبل الحفظ. تقارن أداة APK Diff الأصناف والدوال بين إصدارين.

</div>

## بدء الاستخدام

<div dir="rtl">

نزّل الحزمة المناسبة لنظامك من عملية بناء ناجحة. للبناء من المصدر، ثبّت الإصدار المستقر من Rust مع Cargo، وأضف Python 3 على macOS. شغّل البرنامج النصي المناسب من المجلد الرئيسي للمستودع.

</div>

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

<div dir="rtl">

اسحب ملف APK إلى النافذة. يظل الملف محددًا عند التنقل بين علامات التبويب. رشّح الأصناف حسب اسم الحزمة، وافتح الصنف المطلوب ثم عدّله واحفظه. ينشئ **Rebuild & sign** نسخة موقّعة.

</div>

<div dir="rtl">

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

اختر **Java** في البحث العام وابحث عن `internal_storage_path` في Fossify Calculator. افتح النتيجة في `MainActivity` ثم اختر **Split view** لمقارنة كود Java التقريبي بتعليمات Smali. يراعي البحث في Java تعديلات Smali المحفوظة. استخدم **+** لفتح علامة تبويب أخرى و**APK Diff** لمقارنة الأصناف والدوال بين إصدارين.

</div>

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## فك الترجمة وإعادة البناء

<div dir="rtl">

فعّل خياري فك الترميز. عدّل الملفات في المجلد الناتج واحتفظ بالمجلد المخفي `.pulseapk/`. يقترح التطبيق اسم المجلد لملف APK. عند تفعيل التوقيع ستحصل على ملفين.

</div>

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

<div dir="rtl">

غيّر الإصدار أو اسم التطبيق الظاهر. اترك خياري فك الترميز معطّلين للحفاظ على ملفات DEX الأصلية.

</div>

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

<div dir="rtl">

افحص ملف APK أو المجلد المعدّل. وسّع الفئة لمراجعة التطابقات. وجود تطابق وحده لا يثبت وجود ثغرة. يمكنك تصدير التقرير بصيغة JSON أو TXT.

</div>

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

<div dir="rtl">

يستخدم التوقيع المدمج مفتاحًا محليًا للاختبار افتراضيًا. لتحديث تطبيق مثبّت، اختر مفتاح التوقيع الأصلي من مخزن JKS أو PKCS#12. يتيح لك ADB تثبيت التطبيق وتسجيل الشاشة.

</div>

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## اختصارات لوحة المفاتيح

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

[الدليل (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
