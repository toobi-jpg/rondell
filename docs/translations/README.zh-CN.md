<br>

<p align="center"><a href="https://rondell.app"><img src="../images/icon.svg" alt="Rondell 标志：一圈按钮" width="104"></a></p>

<h1 align="center">Rondell</h1>

<p align="center"><b>光标旁的一圈工具。</b><br>免费开源的 Windows 径向菜单，用 AI 处理你选中的文字和文件。</p>

<p align="center"><a href="https://github.com/toobi-jpg/rondell/releases/latest"><img src="https://img.shields.io/github/v/release/toobi-jpg/rondell?label=release&color=315D63" alt="最新版本"></a> <a href="https://github.com/toobi-jpg/rondell/actions/workflows/check.yml"><img src="https://img.shields.io/github/actions/workflow/status/toobi-jpg/rondell/check.yml?branch=main&label=checks" alt="构建与测试"></a> <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-315D63" alt="许可证：GPL-3.0"></a> <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-315D63" alt="支持 Windows 10 和 11"></p>

<p align="center"><a href="https://rondell.app/download"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/download-dark.webp"><img src="../images/zh-CN/download-light.webp" alt="下载 Windows 版" height="44"></picture></a></p>

<p align="center"><sub><a href="../../README.md">English</a> · <a href="../translations/README.es.md">Español</a> · <a href="../translations/README.pt-BR.md">Português</a> · <a href="../translations/README.fr.md">Français</a> · <a href="../translations/README.de.md">Deutsch</a> · <a href="../translations/README.ru.md">Русский</a> · <a href="../translations/README.uk.md">Українська</a> · 中文 · <a href="../translations/README.ja.md">日本語</a></sub></p>

<br>

Rondell 是一款适用于 Windows 10 和 11 的径向菜单（也叫环形菜单或饼状菜单）。选中文字或文件，按住按键，光标旁就会打开一圈操作。移向其中一个，然后松开。Rondell 可以原地改写或翻译文字、就选中的内容向 AI 提问、重命名文件、打开应用，或者运行你自己搭建的一系列步骤。

它几乎可以在所有 Windows 应用中使用。无需账户，也没有跟踪。AI 是可选的：可以使用在你电脑上运行的模型，也可以使用你自己在 Anthropic、Google、OpenAI 等服务商的密钥。

<p align="center"><a href="https://rondell.app/docs/appearance"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/shapes-dark.webp"><img src="../images/shapes-light.webp" alt="选择形状。圆形、六边形、方形、横排或球形，大小和主题随你喜欢。" width="407" align="top"></picture></a><a href="https://rondell.app/docs/workflows"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/build-dark.webp"><img src="../images/build-light.webp" alt="说出你的需求，Rondell 就会做好按钮。" width="407" align="top"></picture></a></p>

<p align="center"><a href="https://rondell.app/docs/models-and-providers"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/ask-dark.webp"><img src="../images/zh-CN/ask-light.webp" alt="选中就能问。选中内容，然后提问。答案会显示在你的工作旁边，由你电脑上的模型或你自己的服务商提供。" width="407" align="top"></picture></a><a href="https://rondell.app/docs/file-search"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/find-dark.webp"><img src="../images/zh-CN/find-light.webp" alt="找到任何文件。按文件名搜索，也可以按文档和图片里的文字搜索。索引只保存在你的电脑上。" width="407" align="top"></picture></a><a href="https://rondell.app/docs/getting-started"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/text-dark.webp"><img src="../images/zh-CN/text-light.webp" alt="原地改写。选中文字，按住按键，然后选择改进或翻译。新文字会直接替换原文。" width="407" align="top"></picture></a><a href="https://rondell.app/docs/rings-and-shortcuts"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/apps-dark.webp"><img src="../images/zh-CN/apps-light.webp" alt="每个应用都有自己的圆环。浏览器、编辑器和桌面都可以打开各自的圆环。" width="407" align="top"></picture></a><a href="https://rondell.app/docs/media-and-system"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/scroll-dark.webp"><img src="../images/zh-CN/scroll-light.webp" alt="指向并滚动。直接在圆环上调节音量或亮度，无需打开菜单。" width="407" align="top"></picture></a><a href="https://rondell.app/docs/rings-and-shortcuts#rules"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/zh-CN/files-dark.webp"><img src="../images/zh-CN/files-light.webp" alt="知道你选中了什么。选中文件，圆环就会提供重命名、转换或压缩。每种选中内容都可以打开各自的圆环。" width="407" align="top"></picture></a></p>

## Rondell 能做什么

圆环上的按钮在应用里叫作“pill”。它们可以：

- 改进、缩短、翻译选中的文字或修正拼写，并用结果替换原文
- 在你的工作旁边打开[聊天面板](https://rondell.app/docs/chat-panel)，回答关于选中的文字、文件或图片的问题
- [查找文件](https://rondell.app/docs/file-search)，按文件名，或按文档、PDF 和图片里的文字
- 打开应用、网站和浏览器书签
- 找回复制过的内容，并用简短的缩写输入[常用文本](https://rondell.app/docs/clipboard-and-snippets)
- 保存[笔记](https://rondell.app/docs/notes)，也可以显示为便笺
- [复制屏幕上的文字](https://rondell.app/docs/screen-tools)、截图和取色
- 用你电脑上的[语音模型](https://rondell.app/docs/voice-input)把语音转成文字
- 重命名文件，转换图片格式或调整图片大小
- 控制音乐、音量和亮度，点击或滚动滚轮都可以
- [录制点击和键盘输入](https://rondell.app/docs/replay)，然后回放

圆环会随你选中的内容和所在的应用而变化，所以浏览器和代码编辑器可以各有自己的圆环。

## 搭建自己的圆环

设置窗口会按实际效果显示圆环。从右侧的列表把按钮拖上去即可：Ask AI、Find files、Translate 等几十个按钮都已经做好。你也可以在圆环下方的输入栏里描述一个新按钮。

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/settings-rings-dark.webp"><img src="../images/settings-rings-light.webp" alt="Rondell 的设置窗口：径向菜单上有 AI、Search、Translate、Change case、Clean up 和 Note 按钮，右侧是可以添加的现成按钮列表" width="814"></picture></p>

Rondell 会把描述变成一个个步骤，保存之前你都可以查看和修改。下面这个按钮会检查选中文字的长度：长文字会在聊天面板里给出摘要，短文字则会翻译，并用译文替换原文。

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../images/settings-pill-dark.webp"><img src="../images/settings-pill-light.webp" alt="Rondell 的按钮生成器：名为 TL;DR 的按钮，If 步骤分别通向两个 Ask AI 步骤和一个 Paste text 步骤" width="814"></picture></p>

步骤还可以调用 API、运行程序、按下按键、移动窗口，或等待你做出选择。圆环可以是圆形、六边形、方形、横排、竖排或球形，并有多种主题可选。

## 安装

1. 从[最新版本](../../../../releases/latest)下载 `RondellApp-win-Setup.exe` 并启动。
2. 安装程序没有签名，所以 Windows 会发出警告：点击**更多信息**，再点击**仍要运行**。部分 Windows 11 电脑开启了智能应用控制，它可能会阻止 Rondell，而且 Windows 无法单独放行某一个应用。
3. 按照欢迎窗口操作，任何一步都可以跳过。
4. 选中内容，按住 `Ctrl + 空格` 或你设定的按键，移向某个按钮，然后松开。

安装的版本会从 GitHub 自动更新。你也可以[自己编译 Rondell](#自己编译)。

## 选择你的 AI

| 方式 | 需要什么 | 文字发送到哪里 |
| :--- | :--- | :--- |
| 内置模型 | 在设置中下载：Qwen3.5，有三种大小 | 留在你的电脑上 |
| Ollama 或 LM Studio | 运行其中一个，并装好模型 | 你设定的服务器，默认就在你的电脑上 |
| 你自己的 API 密钥 | Anthropic、Google Gemini、OpenAI、DeepSeek、Mistral、xAI、Groq 或列表中其他服务商的密钥 | 直接发送给该服务商，费用也由它直接向你收取 |
| Antigravity CLI | Google 的程序，已安装并登录 | 用你自己的登录发送给 Google |

每种方式的设置方法见 [Models and providers](https://rondell.app/docs/models-and-providers)。

## 隐私

没有跟踪，也没有使用统计。你的设置、回答、笔记和搜索索引都保存在你的电脑上。

只有当你使用会发送文字的功能时，文字才会离开你的电脑：

- 云端 AI 按钮会把文字直接发送给你选择的服务商。
- 按钮生成器会使用你自己的密钥或通过 Antigravity CLI，把你的描述、当前打开的按钮、你的所有圆环（按键、规则和按钮名称）以及模型列表发送给 Google。
- 如果圆环规则需要询问在线 AI 模型，那么在你按下圆环按键时会发送你选中的内容。

<details>
<summary>Antigravity CLI 会保留什么，以及更新检查</summary>
<br>

通过 Antigravity CLI 发送的内容，会用你自己在该程序中的登录发送给 Google。Rondell 不会看到你的登录信息。该程序会在你的电脑上保留一份副本。Rondell 会在最后一次回答五分钟后，或在你退出 Rondell 时将其删除。之后如果还有残留（例如因为崩溃），Rondell 会在下次启动时删除。

安装的版本每天在 GitHub 上查找一次新版本，并自动安装。自己编译的版本不会。

</details>

其他所有网络请求都列在 [What Rondell can see](https://rondell.app/trust) 页面上。

## 常见问题

### Rondell 有中文版吗？

暂时没有。应用、网站和文档目前都是英文的。

### Rondell 免费吗？

免费。安装程序和代码都不收费，也没有付费版本。

### 需要订阅 AI 服务吗？

不需要。打开应用、笔记、常用文本、音乐和文件搜索都不依赖 AI。如果想用 AI，可以下载在你电脑上运行的模型，或者用自己的密钥，按实际用量向服务商付费。

### 可以离线使用吗？

可以，但需要联网的按钮除外，例如网页搜索或云端 AI。内置模型只在下载时需要联网。

### 什么是径向菜单？

径向菜单的选项围绕光标排成一圈，也叫环形菜单或饼状菜单（pie menu）。每个选项离光标都一样近，用一段时间后，凭方向就能选中，不用再看文字。

### 它和 PowerToys、PopClip 或 AutoHotkey 有什么不同？

这些页面逐项比较了各自的功能：[PowerToys](https://rondell.app/powertoys-alternative)、[PopClip](https://rondell.app/popclip-for-windows)、[AutoHotkey](https://rondell.app/autohotkey-alternative)、[Kando](https://rondell.app/kando-alternative)、[Raycast](https://rondell.app/raycast-alternative) 和[更多](https://rondell.app/compare)。

### 有 Mac 或 Linux 版本吗？

没有。Rondell 是为 Windows 10 和 11 编写的。

## 文档

以下文档均为英文。

- [Getting started](https://rondell.app/docs/getting-started) 和其他[指南](https://rondell.app/docs)
- [使用手册](../manual.md)：每一项设置和每一种步骤
- [开发文档](../README.md)：Rondell 的内部结构
- [版本说明](../../CHANGELOG.md)

## 自己编译

你需要 Windows 10 或 11、[Git](https://git-scm.com/downloads/win)，以及 [Rust](https://rustup.rs) 和微软的 [C++ 生成工具](https://rust-lang.github.io/rustup/installation/windows-msvc.html)。然后在 PowerShell 中运行：

```powershell
git clone https://github.com/toobi-jpg/rondell
cd rondell
cargo build --release
```

把 `target\release\rondell.exe` 复制到单独的文件夹，然后启动它。它包含全部功能，但不会自动更新。详细说明见 [Build and test](../build-and-test.md)。

Rondell 是用 Rust 编写的原生程序。圆环由 Slint 和 Windows Composition 绘制，设置和聊天面板是 WebView2 页面。

## 参与贡献

欢迎报告问题、提交修复和提出想法：[提交 issue](../../../../issues/new/choose)。issue 是公开的，请不要写入 API 密钥或任何私人内容。如何提交更改见 [CONTRIBUTING.md](../../.github/CONTRIBUTING.md)。

## 许可证

Rondell 是自由软件，采用 [GNU 通用公共许可证 3.0](../../LICENSE)。它使用的库、字体、图标和模型保留[各自的许可证](../../assets/Rondell.notices.txt)。许可证也涵盖标志文件，但不授予商标权：未经修改的副本可以用 Rondell 的名称分享，修改过的版本则需要自己的名称和标志。

<p align="center"><sub>© the Rondell authors</sub></p>
