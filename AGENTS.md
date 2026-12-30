# Notes for coding agents

Rondell is a Windows app in Rust, with pages in plain HTML, CSS and JavaScript. Read [docs/README.md](docs/README.md) before you change code: it lists the parts, their files and their pages. [CONTRIBUTING.md](.github/CONTRIBUTING.md) applies to you too.

## Commands

Run them in Git Bash, from the root.

```bash
bash tools/check.sh                 # Rust tests and all page tests
bash tools/check.sh settings notes  # Rust tests, and the page tests with these words in their name
bash tools/check.sh --no-rust menu  # only the page tests with this word in their name
bash tools/check.sh --exe           # also builds target/fast/rondell.exe, to try the change
bash tools/check.sh --all           # all that a pull request needs
node tools/check-docs.js            # the docs: paths, links, rule numbers
```

Each stage prints one line. The full logs are `target/check-*.log`.

## Rules

- Use the default profile or `--exe` while you work. `cargo build --release` takes minutes and tests nothing more.
- One Cargo build at a time.
- `tools/live.ps1 start` opens windows on the user's screen and catches their hotkeys. Ask first, and always run `stop` afterwards. Never close the user's own Rondell without asking.
- Never write a key, a prompt, a selection, a file name or note text to a log (N3, N38, N46, N52, N71).
- `settings/icons*.js`, `src/core/launcher/winsettings.json`, `vendor/lingua/` and `src/core/answers/openui-prompt.txt` are generated. Change their generator in `tools/`.
- A change in behaviour also changes its page in `docs/`.
- Say what you did not test.
