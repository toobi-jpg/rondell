<br>

<p align="center"><a href="https://rondell.app"><img src="docs/images/icon.svg" alt="Rondell logo: a ring of pills" width="104"></a></p>

<h1 align="center">Rondell</h1>

<p align="center"><b>A ring of tools at your cursor.</b><br>Free, open-source radial menu for Windows, with AI for the text and files you select.</p>

<p align="center"><a href="https://github.com/toobi-jpg/rondell/releases/latest"><img src="https://img.shields.io/github/v/release/toobi-jpg/rondell?label=release&color=315D63" alt="Newest release"></a> <a href="https://github.com/toobi-jpg/rondell/actions/workflows/check.yml"><img src="https://img.shields.io/github/actions/workflow/status/toobi-jpg/rondell/check.yml?branch=main&label=checks" alt="Build and tests"></a> <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-315D63" alt="License: GPL-3.0"></a> <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-315D63" alt="Runs on Windows 10 and 11"></p>

<p align="center"><a href="https://rondell.app/download"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/download-dark.webp"><img src="docs/images/en/download-light.webp" alt="Download for Windows" height="44"></picture></a></p>

<p align="center"><sub>English · <a href="docs/translations/README.es.md">Español</a> · <a href="docs/translations/README.pt-BR.md">Português</a> · <a href="docs/translations/README.fr.md">Français</a> · <a href="docs/translations/README.de.md">Deutsch</a> · <a href="docs/translations/README.ru.md">Русский</a> · <a href="docs/translations/README.uk.md">Українська</a> · <a href="docs/translations/README.zh-CN.md">中文</a> · <a href="docs/translations/README.ja.md">日本語</a></sub></p>

<br>

Rondell is a radial menu (or pie menu) for Windows 10 and 11. Select text or files, hold a key, and a ring of actions opens at your cursor. Move toward one and let go. Rondell can rewrite or translate the text where it stands, ask an AI about it, rename the files, open an app, or run a series of steps you built yourself.

It works in nearly every Windows app. You need no account, and there is no tracking. AI is optional: use a model that runs on your PC, or your own key from Anthropic, Google, OpenAI and others.

<p align="center"><a href="https://rondell.app/docs/appearance"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/shapes-dark.webp"><img src="docs/images/shapes-light.webp" alt="Pick a shape. Circle, hexagon, square, row or sphere, in the size and theme you like." width="407" align="top"></picture></a><a href="https://rondell.app/docs/workflows"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/build-dark.webp"><img src="docs/images/build-light.webp" alt="Say what you need and Rondell builds the pill." width="407" align="top"></picture></a></p>

<p align="center"><a href="https://rondell.app/docs/models-and-providers"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/ask-dark.webp"><img src="docs/images/en/ask-light.webp" alt="Ask about it. Select something and ask. The answer opens beside your work, from a model on your PC or your own provider." width="407" align="top"></picture></a><a href="https://rondell.app/docs/file-search"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/find-dark.webp"><img src="docs/images/en/find-light.webp" alt="Find any file. Search by name, or by the words inside your documents and pictures. The index stays on your PC." width="407" align="top"></picture></a><a href="https://rondell.app/docs/getting-started"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/text-dark.webp"><img src="docs/images/en/text-light.webp" alt="Rewrite in place. Select text, hold a key and choose to improve it or translate it. The new text replaces the old." width="407" align="top"></picture></a><a href="https://rondell.app/docs/rings-and-shortcuts"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/apps-dark.webp"><img src="docs/images/en/apps-light.webp" alt="A ring for each app. Your browser, your editor and your desktop can each open their own ring." width="407" align="top"></picture></a><a href="https://rondell.app/docs/media-and-system"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/scroll-dark.webp"><img src="docs/images/en/scroll-light.webp" alt="Point and scroll. Change the volume or the brightness from the ring, without opening a menu." width="407" align="top"></picture></a><a href="https://rondell.app/docs/rings-and-shortcuts#rules"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/files-dark.webp"><img src="docs/images/en/files-light.webp" alt="It knows what you selected. Select files, and the ring offers to rename, convert or shrink them. Each kind of selection can open its own ring." width="407" align="top"></picture></a></p>

## What Rondell does

Each button in the ring is called a pill. Pills can:

- Improve, shorten, translate or fix the spelling of selected text, and paste the result over it
- Answer questions about selected text, files or pictures in a [chat panel](https://rondell.app/docs/chat-panel) beside your work
- [Find files](https://rondell.app/docs/file-search) by name or by the words inside documents, PDFs and pictures
- Open apps, websites and browser bookmarks
- Bring back things you copied, and type [snippets](https://rondell.app/docs/clipboard-and-snippets) from a short abbreviation
- Keep [notes](https://rondell.app/docs/notes), as sticky notes if you like
- [Copy text from the screen](https://rondell.app/docs/screen-tools), take screenshots and pick colors
- Turn speech into text with a [voice model](https://rondell.app/docs/voice-input) on your PC
- Rename files, and convert or resize images
- Control music, volume and brightness, by click or by scroll wheel
- [Record clicks and typing](https://rondell.app/docs/replay) and play them back

The ring changes with what you selected and with the app you're in, so your browser and your code editor can each have their own.

## Build your own ring

The Settings window shows the ring as it will look. Drag pills onto it from the list on the right, which has Ask AI, Find files, Translate and dozens more ready to use. You can also describe a new pill in the bar under the ring.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-rings-dark.webp"><img src="docs/images/settings-rings-light.webp" alt="Rondell's Settings window: a radial menu with the pills AI, Search, Translate, Change case, Clean up and Note, and a list of ready-made pills to add on the right" width="814"></picture></p>

Rondell turns the description into steps you can read and change before you save anything. The pill below checks how long the selected text is. It sums up a long text in the chat panel, and translates a short one and pastes the translation over it.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-pill-dark.webp"><img src="docs/images/settings-pill-light.webp" alt="The pill builder in Rondell: a pill named TL;DR with an If step that leads to two Ask AI steps and a Paste text step" width="814"></picture></p>

Steps can also call an API, run a program, press keys, move windows or wait for your choice. Rings come as a circle, hexagon, square, row, column or sphere, with a choice of themes.

## Install

1. Download `RondellApp-win-Setup.exe` from the [newest release](../../releases/latest) and start it.
2. The installer isn't signed, so Windows warns you: click **More info**, then **Run anyway**. Smart App Control, which is on in some copies of Windows 11, can block Rondell, and Windows has no way to allow a single app there.
3. Follow the welcome window. You can skip any step.
4. Select something, hold `Ctrl + Space` or the key you chose, move toward a pill and let go.

The installed version updates itself from GitHub. You can also [build Rondell from source](#build-from-source).

## Choose your AI

| Option | What you need | Where your text goes |
| :--- | :--- | :--- |
| Built-in model | A download in Settings: Qwen3.5 in three sizes | Stays on your PC |
| Ollama or LM Studio | One of them running, with a model | To the server you set, by default on your PC |
| Your own API key | A key from Anthropic, Google Gemini, OpenAI, DeepSeek, Mistral, xAI, Groq or another provider on the list | Straight to that provider, which bills you directly |
| Antigravity CLI | Google's program, installed and signed in | To Google, under your own sign-in |

[Models and providers](https://rondell.app/docs/models-and-providers) explains how to set each one up.

## Privacy

There is no tracking and no analytics. Your settings, answers, notes and search index stay on your PC.

Your text leaves your PC only when you use something that sends it:

- A cloud AI pill sends it straight to the provider you chose.
- The pill builder sends your description, the open pill, your rings with their keys, rules and pill names, and your list of models to Google, with your own key or through the Antigravity CLI.
- A ring rule that asks an online AI model sends your selection when you press the ring's key.

<details>
<summary>What the Antigravity CLI keeps, and the update check</summary>
<br>

What you send through the Antigravity CLI goes to Google under your own sign-in of that program. Rondell never sees that sign-in. The program keeps a copy on your PC. Rondell deletes it five minutes after the last answer, or when you close Rondell. Anything left after that, for example after a crash, goes at Rondell's next start.

The installed version looks on GitHub once a day for a newer one and installs it by itself. A version you built doesn't.

</details>

[What Rondell can see](https://rondell.app/trust) lists every other call it makes.

## Questions

### Is Rondell free?

Yes. The installer and the code are free, and there is no paid version.

### Do I need an AI subscription?

No. Opening apps, notes, snippets, music and file search work without AI. For AI you can download a model that runs on your PC, or pay a provider for what you use with your own key.

### Does it work offline?

Yes, apart from pills that go online, such as web search or a cloud AI. Built-in models need the internet only for their download.

### What is a radial menu?

A menu whose items sit in a circle around the cursor, also called a pie menu. Every item is the same short distance away, so after a while you pick by direction without reading.

### How does it compare with PowerToys, PopClip or AutoHotkey?

These pages compare them feature by feature: [PowerToys](https://rondell.app/powertoys-alternative), [PopClip](https://rondell.app/popclip-for-windows), [AutoHotkey](https://rondell.app/autohotkey-alternative), [Kando](https://rondell.app/kando-alternative), [Raycast](https://rondell.app/raycast-alternative) and [more](https://rondell.app/compare).

### Is there a version for Mac or Linux?

No. Rondell is written for Windows 10 and 11.

## Documentation

- [Getting started](https://rondell.app/docs/getting-started) and the other [guides](https://rondell.app/docs)
- [Manual](docs/manual.md): every setting and every step
- [Developer docs](docs/README.md): how Rondell works inside
- [Release notes](CHANGELOG.md)

## Build from source

You need Windows 10 or 11, [Git](https://git-scm.com/downloads/win) and [Rust](https://rustup.rs) with Microsoft's [C++ build tools](https://rust-lang.github.io/rustup/installation/windows-msvc.html). Then run this in PowerShell:

```powershell
git clone https://github.com/toobi-jpg/rondell
cd rondell
cargo build --release
```

Copy `target\release\rondell.exe` to a folder of its own and start it. It has every feature, but it doesn't update itself. [Build and test](docs/build-and-test.md) has the details.

Rondell is a native Rust program. The ring is drawn with Slint and Windows Composition. Settings and the chat panel are WebView2 pages.

## Contribute

Bug reports, fixes and ideas are welcome: [open an issue](../../issues/new/choose). Issues are public, so leave out API keys and anything private. [CONTRIBUTING.md](.github/CONTRIBUTING.md) says how to send a change.

## License

Rondell is free software under the [GNU General Public License 3.0](LICENSE). The libraries, fonts, icons and models it uses keep [their own licenses](assets/Rondell.notices.txt). The license covers the logo files too, but it gives no trademark rights: you may share unchanged copies as Rondell, and a changed version needs a name and a logo of its own.

<p align="center"><sub>© the Rondell authors</sub></p>
