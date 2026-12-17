<p align="center">
  <img src="Resources/PulseAPK.png" width="88" height="88" alt="">
</p>
<h1 align="center">PulseAPK 3.1</h1>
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

<p align="center"><strong>Анализируйте, редактируйте, собирайте и подписывайте APK в Windows, macOS и Linux.</strong></p>

[GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Руководство (EN)](RUST_DESKTOP.md) · [PulseAPK 3.1.0](README.md)

![PulseAPK 3.0.0 · Explore Code · Fossify Calculator](images/desktop/explore.png)

## Начало работы

Скачайте пакет для своей системы из успешной сборки. Для сборки из исходников установите стабильную версию Rust с Cargo, а на macOS также Python 3. Запустите скрипт из корня репозитория.

| Windows x64 | macOS arm64 | Linux x64 |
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

Начиная с 3.1.0, PulseAPK использует [PulseDEX 1.1.0](https://crates.io/crates/pulse-dex/1.1.0) напрямую. Отдельно устанавливать движок не требуется.

## Explore Code

Откройте **Обзор APK** под выбранным файлом, чтобы увидеть версию, пакет, SDK, архитектуры, размер, SHA-256, статистику DEX и сведения о сертификате. Кнопка рядом с названием PulseAPK сворачивает боковую панель до иконок.

Классы открываются во вкладках. При переключении правки Smali сохраняются локально. Для получения нового APK нужна пересборка. **Заменить** ищет точный текст с учётом регистра в активном классе Smali. Переход к строке использует номера текущего представления. **F11** оставляет на экране вкладки и редактор.

Перетащите APK в окно. Выбранный файл сохраняется при переходе между вкладками. Отфильтруйте классы по имени пакета, откройте класс, внесите правки и сохраните их. Команда **Rebuild & sign** создаст подписанную копию.

Выберите класс и нажмите **Java** или **Рядом**. Режим **Читаемый** упрощает выражения и восстанавливает условия и циклы. Режим **Ближе к байткоду** сохраняет больше деталей. При переключении PulseAPK ищет соответствующую строку Smali и запоминает выбранный режим между запусками. Псевдокод Java доступен для чтения, правки вносятся в Smali.

**Отчёты по методам** открывают список методов. Первое число показывает количество явных переходов, второе — сколько инструкций осталось в виде Smali. Нажмите на метод, чтобы перейти к его объявлению.

**Экспорт всей Java** создаёт папку `PulseAPK-Java-…` с отдельным файлом для каждого класса из всех DEX. В `classes.jsonl` указаны имена файлов, исходные DEX, дескрипторы классов и отчёты по методам. Экспорт учитывает выбранный режим и сохранённые правки Smali. При отмене неполная папка удаляется.

Вкладка **Пакеты** показывает дерево пакетов, а **Структура** открывает поля, конструкторы и методы класса. Нажмите **Рядом**, чтобы видеть Java слева и Smali справа. Щелчок по строке подсвечивает соответствующее место в другой панели. Если отдельной строки Java нет, выбирается ближайшая.

**Alt+← / Alt+→** перемещают назад и вперёд по истории. Для изменения масштаба удерживайте **Ctrl** (на macOS также **⌘**) и вращайте колесо мыши над кодом. С той же клавишей работают **+**, **−** и **0** для сброса.

Щелчок по номеру строки добавляет или снимает закладку. **Закладки** и **Недавние** хранятся отдельно для каждого APK. Над кодом виден путь к текущему методу. **Копировать метод** копирует метод целиком, даже когда он свёрнут. **Экспорт Java** сохраняет псевдокод открытого класса в файл .java для чтения. Такой файл может содержать комментарии со Smali.

Потяните за разделитель, чтобы изменить ширину панели классов. Для перехода по файлу нажмите на миникарту или перетащите указатель по ней. В режиме **Рядом** миникарта относится к панели Smali.

Режим **Компактно** сохраняет исходные интервалы, а **С отступами** добавляет пустые строки между инструкциями. Включите **Скрыть .line**, чтобы убрать из просмотра номера строк отладки. Стрелка у метода сворачивает его тело. Кнопка **Свернуть всё** оставляет видимыми заголовки методов. Поиск раскрывает метод с найденной строкой. При редактировании виден весь исходный Smali. Настройки просмотра не меняют APK.

- Верхнее поле ищет по всем DEX с учётом регистра. Можно выбрать строки Smali, классы, методы или строковые литералы. Нижнее поле ищет внутри открытого класса. Список показывает первые 10 000 совпадений по 50 на страницу.
- Нажмите строку кода или введите имя класса либо полную сигнатуру метода. Выберите **К определению** или **Найти использования**. Нажмите результат для перехода к строке Smali. Кнопка **×** возвращает список классов.
- В **APK Diff** выберите предыдущую версию. Текущая версия берётся из боковой панели. В списке видны добавленные (+), удалённые (−) и изменённые (~) классы и методы. Сравнивается только код DEX.
- Поиск, навигация и сравнение работают с APK на диске. Чтобы учесть правки, откройте пересобранный APK. Счётчик прогресса начинается заново для каждого DEX или этапа. Отмена срабатывает после обработки текущей порции данных.

## Декомпиляция и сборка

Включите обе опции декодирования. Отредактируйте файлы в созданной папке и сохраните скрытый каталог `.pulseapk/`. Имя папки станет предложенным именем APK. Если включена подпись, вы получите два файла.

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

Измените версию или название приложения. Чтобы сохранить исходные DEX, оставьте обе опции декодирования выключенными.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Проверьте APK или папку с правками. Разверните категорию, чтобы изучить совпадения. Само по себе совпадение не доказывает наличие уязвимости. Отчёт можно сохранить в JSON или TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

По умолчанию встроенная подпись использует локальный отладочный ключ. Чтобы обновить приложение, выберите исходный ключ из хранилища JKS или PKCS#12. Через ADB можно установить APK и записать видео с экрана.

![Settings · JKS · PKCS#12](images/desktop/settings.png)

## Горячие клавиши

| Windows / Linux | macOS | PulseAPK |
| --- | --- | --- |
| Ctrl+O | ⌘O | Open APK |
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

[Руководство (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
