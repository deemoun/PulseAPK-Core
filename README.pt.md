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

<p align="center"><strong>Inspecione, edite, recompile e assine APKs no Windows, macOS e Linux.</strong></p>

[GitHub Releases](https://github.com/deemoun/PulseAPK-Core/releases) · [GitHub Actions](https://github.com/deemoun/PulseAPK-Core/actions/workflows/rust-desktop.yml) · [Guia (EN)](RUST_DESKTOP.md) · [PulseAPK 3.3.0](README.md)

![PulseAPK 3.3.0 · Flutter · LocalSend](images/desktop/flutter.png)

## Alterações

### 3.3.1

Corrigimos a abertura e a recompilação dos APKs do F-Droid. A ferramenta ativa aparece ao lado do botão de execução. O console mostra o tempo decorrido e explica melhor os erros do arquivo.

[PulseAPK 3.3.1 · EN](RELEASE_NOTES_3.3.1.md)

### 3.3.0

Explore recursos, pacotes e fontes do Flutter no Resource Explorer. Compare traduções e imagens e escolha quais alterações incluir na cópia assinada.

| Explore Code | Resource Explorer |
| --- | --- |
| [![LocalSend · Packages](images/desktop/class-tree.png)](images/desktop/class-tree.png) | [![LocalSend · Gallery](images/desktop/gallery.png)](images/desktop/gallery.png) |

[Flutter Gallery](images/desktop/flutter-gallery.png)

[PulseAPK 3.3.0 · EN](RELEASE_NOTES_3.3.0.md)

### 3.2.0

- Veja o manifesto, recolha elementos XML e compare traduções diretamente no APK sem descompilá-lo em uma pasta.
- Encontre referências a recursos em XML e Smali. Personalize os atalhos de teclado nas configurações.
- Clique duas vezes num método ou numa classe para abrir a definição. O menu de edição permite copiar o código com realce de sintaxe.
- Ajuste o tamanho da fonte, os números de linha e a rolagem suave nas configurações. O minimapa desaparece automaticamente quando todas as linhas estão visíveis.

[Notas da versão 3.2.0](RELEASE_NOTES_3.2.0.md)

| AndroidManifest.xml | resources.arsc |
| --- | --- |
| [![AndroidManifest.xml](images/desktop/xml.png)](images/desktop/xml.png) | [![resources.arsc · string/app_name](images/desktop/inspect.png)](images/desktop/inspect.png) |

### 3.1.0

- Com o PulseDEX 1.1.0, o Explore Code exibe o pseudocódigo Java ao lado do Smali e permite buscar em todos os arquivos DEX.
- Confira as substituições no Smali antes de salvar. O APK Diff compara classes e métodos de duas versões.

## Primeiros passos

Baixe o pacote da sua plataforma em uma compilação concluída com sucesso. Para compilar o código-fonte, instale o Rust estável com Cargo e, no macOS, o Python 3. Execute o script na raiz do repositório.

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

Arraste um APK para a janela. A seleção é mantida ao trocar de aba. Filtre as classes por pacote, abra uma classe, edite e salve. **Rebuild & sign** cria uma cópia assinada.

[PulseDEX 1.1.0](https://github.com/deemoun/pulse-dex)

Selecione **Java** na busca global e procure `internal_storage_path` no Fossify Calculator. Abra o resultado em `MainActivity` e use **Split view** para comparar o pseudocódigo Java com as instruções Smali. A busca em Java inclui as alterações salvas em Smali. Abra outra aba com **+** e compare as classes e os métodos de duas versões com **APK Diff**.

![MainActivity.onCreate · Java ↔ Smali](images/desktop/explore.png)

| [APK Overview](images/desktop/overview.png) | [Java · Method reports](images/desktop/java.png) | [Smali](images/desktop/editor.png) |
| --- | --- | --- |
| ![APK Overview](images/desktop/overview.png) | ![Java · Method reports](images/desktop/java.png) | ![Smali · MainActivity](images/desktop/editor.png) |

## Descompilar e recompilar

Ative as duas opções de decodificação. Edite os arquivos na pasta criada e mantenha o diretório oculto `.pulseapk/`. O nome da pasta é sugerido para o APK. Com a assinatura ativada, são gerados dois arquivos.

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

Altere a versão ou o nome exibido do app. Deixe as duas opções de decodificação desativadas para preservar os arquivos DEX originais.

![Patch APK · Calculator QA · versionCode +1](images/desktop/patch.png)

## APK Analyser

Analise o APK ou a pasta editada. Expanda uma categoria para revisar as correspondências. Uma ocorrência isolada não comprova uma vulnerabilidade. Exporte o relatório em JSON ou TXT.

![APK Analyser · Calculator.apk · 104](images/desktop/scan.png)

## Settings · Sign APK · Device Tools

A assinatura integrada usa por padrão uma chave de teste local. Para atualizar o app, selecione a chave original em um repositório JKS ou PKCS#12. Com o ADB, você pode instalar o APK e gravar a tela.

![Settings · Appearance · Keyboard shortcuts](images/desktop/settings.png)

## Atalhos de teclado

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

[Guia (EN)](RUST_DESKTOP.md) · [CI](.github/workflows/rust-desktop.yml) · [GPL-3.0-only](LICENSE.md) · [NOTICE](NOTICE) · [CLA](CLA.md)
