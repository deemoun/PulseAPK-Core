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

<p align="center"><strong>בדיקה, עריכה, בנייה מחדש וחתימה על קובצי APK ב־Windows, ב־macOS וב־Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [מדריך (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## שינויים

### 3.3.1

תוקנו בעיות בפתיחה ובבנייה מחדש של קובצי APK של F-Droid. הכלי הפעיל מוצג ליד כפתור ההפעלה. המסוף מציג את זמן הביצוע ומסביר בצורה ברורה יותר שגיאות בארכיון.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

ב־Resource Explorer אפשר לעיין בנכסים, בחבילות ובגופנים של Flutter, להשוות תרגומים ותמונות ולבחור אילו שינויים ייכללו בעותק החתום.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- אפשר לעיין במניפסט, לכווץ רכיבי XML ולהשוות תרגומים ישירות בתוך ה־APK בלי לפרק אותו לתיקייה.
- אפשר לחפש הפניות למשאבים ב־XML וב־Smali ולהתאים אישית קיצורי מקשים בהגדרות.
- לחיצה כפולה על מתודה או מחלקה מעבירה להגדרה שלה. בתפריט העריכה אפשר להעתיק קוד עם הדגשת תחביר.
- בהגדרות אפשר לשנות את גודל הגופן, להציג מספרי שורות ולהפעיל גלילה חלקה. המפה הממוזערת מוסתרת אוטומטית כשכל השורות מוצגות במסך.

[הערות לגרסה 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

<div dir="rtl">

- שילוב PulseDEX 1.1.0 מאפשר להציג ב־Explore Code פסאודו־קוד Java לצד Smali ולחפש בכל קובצי DEX.
- אפשר לצפות בתוצאות ההחלפה ב־Smali לפני השמירה. הכלי APK Diff משווה מחלקות ומתודות בין שתי גרסאות.

</div>

## צעדים ראשונים

<div dir="rtl">

הורידו את החבילה שמתאימה למערכת שלכם מהרצת בנייה מוצלחת. כדי לבנות מקוד המקור, התקינו גרסה יציבה של Rust עם Cargo. ב־macOS נדרש גם Python 3. הריצו את הסקריפט המתאים מתיקיית השורש של המאגר.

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

גררו קובץ APK לחלון. הבחירה נשמרת במעבר בין לשוניות. סננו מחלקות לפי שם החבילה, פתחו מחלקה, ערכו ושמרו. לחיצה על **Rebuild & sign** יוצרת עותק חתום.

</div>

<div dir="rtl">

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

בחרו **Java** בחיפוש הכללי וחפשו `internal_storage_path` ביישום Fossify Calculator. פתחו את התוצאה במחלקה `MainActivity` ובחרו **Split view** כדי להשוות בין פסאודו־קוד Java להוראות Smali. החיפוש ב־Java כולל שינויי Smali שנשמרו. לחצו על **+** לפתיחת לשונית נוספת. **APK Diff** משווה מחלקות ומתודות בין שתי גרסאות.

</div>

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## פירוק ובנייה מחדש

<div dir="rtl">

הפעילו את שתי אפשרויות הפענוח. ערכו את הקבצים בתיקייה שנוצרה ושמרו את התיקייה הנסתרת `.pulseapk/`. שם התיקייה מוצע כשם קובץ ה־APK. כשהחתימה מופעלת נוצרים שני קבצים.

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

שנו את הגרסה או את שם התצוגה של היישום. לשמירה על קובצי ה־DEX המקוריים השאירו את שתי אפשרויות הפענוח כבויות.

</div>

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

<div dir="rtl">

סרקו את קובץ ה־APK או את התיקייה שערכתם. הרחיבו קטגוריה כדי לבדוק את ההתאמות. התאמה לבדה אינה מוכיחה שקיימת חולשה. ניתן לייצא דוח בפורמט JSON או TXT.

</div>

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

<div dir="rtl">

החתימה המובנית משתמשת כברירת מחדל במפתח מקומי לבדיקות. לעדכון יישום מותקן בחרו את מפתח החתימה המקורי ממאגר JKS או PKCS#12. באמצעות ADB אפשר להתקין את היישום ולהקליט את המסך.

</div>

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## קיצורי מקשים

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

[מדריך (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
