# Release notes

## 1.2.0 (2026-12-31)

**RustyRing**, a light version of Rondell for the file manager RustyFiles.

- RustyRing has the ring, the pills and their actions, AI, the chat panel, notes, clipboard history, dictation, music, volume and brightness. It has no file search, because RustyFiles has its own.
- It needs no WebView2: every window is a native one.
- It keeps its own settings and never touches Rondell's. You get it from RustyFiles' add-on store.
- Rondell itself is unchanged.

## 1.1.0 (2026-12-31)

Rondell can now be an add-on of the file manager RustyFiles.

- As an add-on, Rondell follows RustyFiles' theme, colors, font, text size and glass, and changes with it. **Follow RustyFiles** in Settings, Theme, turns that off.
- RustyFiles updates and removes the add-on. An update takes over from the running version the next time you open Rondell. Removing it also removes its **Start with Windows** shortcut and the `rondell://` link. Your settings, notes and answers stay.
- A PC without Microsoft's WebView2 Runtime now gets a clear question instead of a short note.
- Rondell itself no longer needs Microsoft's Visual C++ runtime. The built-in models still do.

## 1.0.0 (2026-12-30)

The first public version.

- A ring of pills at your cursor: hold a key, move toward a pill and let go. The ring can change with the app or website you're in and with what you selected: text, files or nothing.
- A ring also opens by a mouse button or a mouse gesture, and a pill by a hotkey or an abbreviation that you type.
- Text pills: rewrite, translate, change case and clean up, in place.
- File pills: rename many files, convert and resize pictures, copy paths.
- Find files by name, by the words inside them or by meaning. The index stays on your PC.
- Notes, clipboard history, dictation, text from the screen, a color picker, bookmarks, windows, music, volume and brightness.
- Record clicks and typing once, and replay them with a pill.
- Every pill is a list of actions that you can read and change. **Build with agent** makes one from your description, with your own Gemini key or Google's Antigravity CLI.
- AI is optional: a model on your PC, Ollama, LM Studio, your own key for an online provider, or the Antigravity CLI.
- No account, no tracking and no analytics.
- The installer isn't signed, so Windows warns you about it. Installed copies get new versions from the Releases page by themselves.
