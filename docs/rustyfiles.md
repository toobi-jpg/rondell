# RustyFiles add-on

[RustyFiles](https://github.com/gelenmedya/rustyfiles) is a file manager with a store for add-ons. An add-on is a separate program: the store downloads a ZIP, starts what is in it, and updates and removes it. The one in that store is RustyRing, the light build ([light-build](light-build.md)). Full Rondell can be an add-on too, with the same `rondell.exe` that the installer has. Where the exe lies tells it that it is the store's copy. This page names Rondell's folders and files; RustyRing's have `rustyring` and `RustyRing` in their place (`src/brand.rs`).

## Key files
- `src/rustyfiles.rs` — the store's copy: where it is, taking over after an update, `--uninstall`
- `src/look.rs` — RustyFiles' look: reading, following and mapping it ([native-ui](native-ui.md))
- `src/update.rs` — `register_link`, `forget`, `delete_leftovers`
- `tools/installer.ps1`, `.github/workflows/release.yml` — build the ZIP and attach it to the release ([releasing](releasing.md))

## How it works

### The store's folders
`<root>` is `%LOCALAPPDATA%\rustyfiles-addons`, or `addons` in the data folder of a portable RustyFiles.

| Path | What |
| :--- | :--- |
| `<root>\look.json` | RustyFiles' look, written again at each change |
| `<root>\rondell\installed.json` | the installed version |
| `<root>\rondell\<version>\` | the unpacked ZIP |
| `<root>\rondell\current` | a junction to that version's folder; a portable RustyFiles has none |

- `rustyfiles::home` is `<root>\rondell` when the exe lies two folders below a `rondell` folder that has RustyFiles' record of the installed version; for any other copy it is `None`, and nothing on this page applies.
- The store's copy is an install (`paths::is_install`). It shares its settings, notes, answers and models with a Rondell from the installer. Only one of them runs at a time.
- It never updates itself: `UpdateManager::new` fails without Velopack's files.

### The ZIP
- `rondell-<version>-x64.zip` has `rondell.exe` at its top level, and Microsoft's `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll` beside it.
- The release build links the C++ runtime into `rondell.exe` (`+crt-static`), because the exe loads its DLLs from System32 only and a ZIP can't install any. The DLLs are for the built-in models' `llama-server`, which gets their folder at the end of its `PATH` (`clean_env` in `src/core/builtin/server.rs`).
- Without the WebView2 Runtime, opening Settings asks whether to open Microsoft's download page (`offer_webview2` in `src/app.rs`).

### Start
- RustyFiles' **Open** passes `--theme` and `--lang`. Rondell takes the theme from `<root>\look.json` instead, and is English only. `rustyfiles::opened` sees `--theme` and opens Settings, since a tray icon alone looks as if nothing happened. The first run shows the welcome window as always.
- **Start with Windows**, the `rondell://` link and the tray's Restart use `rustyfiles::steady_exe`, the path through `current`, so an update doesn't break them. In a portable RustyFiles they break at an update until Rondell is opened once.

### Update
RustyFiles unpacks the new version beside the old one and leaves a running Rondell alone. The next start of the new version asks the old one to exit and takes its place (`rustyfiles::ends_older`). A start of an older version never does that.

### Remove
RustyFiles starts `rondell.exe --uninstall` and waits up to 120 seconds. Then it ends what still runs in the folder and deletes it. `rustyfiles::uninstall`:
1. asks the store's running copy to save and exit, and waits up to 10 seconds
2. deletes the Startup shortcut and the `rondell://` link, if they start this copy
3. deletes the copies of chats that a crash left, and asks about the downloaded models and the file search index (N102); with an installer's Rondell on the PC it does neither, because that one uses them

`%APPDATA%\Rondell` (settings, answers, icons) and the notes in `%LOCALAPPDATA%\Rondell` stay. A second call does nothing.

### Get a version into the store
1. Publish the release ([releasing](releasing.md)). The ZIP must be the one that GitHub built.
2. Read its size and SHA-256: `gh release view v<version> --json assets`.
3. In a fork of RustyFiles, add the entry below to its add-on list, or change `version`, `url`, `size`, `sha256` and `icon` in it.
4. Run RustyFiles' own check of the list, `.\scripts\cargo-guard.cmd test -p rf-app --lib addons`.
5. Open a pull request, "RustyRing joins the add-on list" or "RustyRing in the add-on list is `<version>`". A reviewer reads the tagged source and has VirusTotal scan the ZIP.

To try a ZIP before that, set `RUSTYFILES_ADDONS_MANIFEST` to a list of your own with the ZIP's path as `url`, and start a test copy of RustyFiles, as its add-on guide describes.

```json
{
  "id": "rustyring",
  "name": "RustyRing",
  "version": "1.2.0",
  "license": "GPL-3.0-only",
  "source": "https://github.com/toobi-jpg/rondell",
  "by": "community",
  "author": "toobi-jpg",
  "experimental": true,
  "files": {
    "x64": {
      "url": "https://github.com/toobi-jpg/rondell/releases/download/v1.2.0/rustyring-1.2.0-x64.zip",
      "sha256": "<64 hex digits>",
      "size": 0
    }
  },
  "uninstall": "--uninstall",
  "icon": "https://raw.githubusercontent.com/toobi-jpg/rondell/v1.2.0/assets/light/rustyring.png",
  "summary": "A ring of actions at your cursor for selected text and files.",
  "description": "Select text or files, hold a key, and a ring of actions opens at your cursor: rewrite, translate or fix text in place, rename files, convert pictures, take notes, reuse what you copied. Each action is a list of steps that you can change, and every app can have its own ring. RustyRing is the light version of Rondell, made for rustyfiles: native windows, no WebView2, and no file search, because rustyfiles has its own. It follows rustyfiles' theme, colours, accent, font, text size and window material. It has no account and no telemetry, and rustyfiles updates it. It goes online only for what you use: an AI action sends your text to the provider you chose with your own key. Search and Translate open your browser. Models for your PC come from Hugging Face and GitHub when you click Download. They also start by themselves when you use a rule on what the selection is, or follow-ups to recent answers. RustyRing uses a keyboard and mouse hook for its hotkeys. It registers rustyring:// links for your Windows user, and starts with Windows only if you turn that on. Remove takes both away.",
  "usage": "Press Open: Settings opens, where you pick the hotkey and, if you want AI, a provider. Afterwards RustyRing stays near the clock: press Open again, or double-click its icon, for Settings. Settings and answers are in %APPDATA%\\RustyRing, notes and models in %LOCALAPPDATA%\\RustyRing. They stay when you remove RustyRing, which only asks whether to delete the models.",
  "screenshots": []
}
```

## Rules
- **N136** What the store's copy leaves outside its folder must go with `--uninstall`: a new shortcut, registry key or scheduled task needs its line in `update::forget`. It deletes only what starts this copy, never another copy's.

## Related
- [releasing](releasing.md) · [architecture](architecture.md) · [native-ui](native-ui.md) · [build-and-test](build-and-test.md)
