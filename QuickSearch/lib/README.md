# QuickSearch/lib

Everything the Quick Search pages load. Nothing comes from a CDN: pages in `QuickSearch/Answers` load `../lib/…`
from disk, and Rondell serves the same files at `http://qs.localhost/lib/…` (`panel.rs`). The page's
Content-Security-Policy (`template.html`) takes scripts, style sheets and fonts only from here. Two things come from the
web: the sources' icons (Google's favicon service; Settings → Chat panel → Source icons turns them off), and an answer's
images and media after a click.

## Ours

| File | What |
| :--- | :--- |
| `qs-page.js` | The page: answer, follow-ups, streaming (`window.qsStream`), history |
| `qs-theme.js` | Picks light / dark before the page paints |
| `look.css` | Empty; Rondell serves RustyFiles' look under this name in the copy of its store (`src/look.rs`) |
| `menu.js`, `menu.css` | The popup and the list, shared with Settings. The files are `settings/menu.js` and `settings/menu.css`; Rondell serves and copies them under this name |

## Vendored

Copied unchanged from npm (`npm install <name>@<version>` in a scratch folder, then the files below). To update: same,
bump the version here, run `node tests/panel.test.js`, `node tests/stream.test.js` and `node tests/content.test.js`.

| File | Package | Version | License |
| :--- | :--- | :--- | :--- |
| `marked.umd.js` | `marked` (`lib/marked.umd.js`) | 18.0.14 | MIT (`licenses/marked.LICENSE`) |
| `purify.min.js` | `dompurify` (`dist/purify.min.js`) | 3.4.16 | MPL-2.0 or Apache-2.0 (`licenses/dompurify.LICENSE`) |
| `highlight.min.js` | `@highlightjs/cdn-assets` (`highlight.min.js`, common languages) | 11.12.0 | BSD-3-Clause (`licenses/highlight.js.LICENSE`) |
| `mermaid.min.js` | `mermaid` (`dist/mermaid.min.js`), loaded only when an answer has a diagram | 11.17.2 | MIT (`licenses/mermaid.LICENSE`) |
| `fonts/source-serif-4-*-opsz-{normal,italic}.woff2` | `@fontsource-variable/source-serif-4` (latin, latin-ext) | 5.3.1 | OFL-1.1 (`licenses/source-serif-4.OFL.txt`) |
| `katex.min.js`, `katex.min.css`, `fonts/KaTeX_*.woff2` | `katex` (`dist/`; only the woff2 fonts: the CSS lists woff / ttf after them, which WebView2 never asks for), loaded only when an answer has math | 0.19.0 | MIT (`licenses/katex.LICENSE`); the fonts OFL-1.1 (`licenses/katex-fonts.OFL.txt`) |
| `openui-bundle.min.js`, `openui-styles.css` | `@openuidev/browser-bundle` (`dist/`; downloaded as the npm tarball, no install script run; were one run, `OPENUI_TELEMETRY_DISABLED=1 DO_NOT_TRACK=1`), loaded only for a Rich answer; then `node tools/openui-prompt.js` and `node tests/openui.test.js` | 0.2.1 | MIT (`licenses/openui.LICENSE`) |
| `fonts/newsreader-*-400-italic.woff2` | `@fontsource/newsreader` (latin, latin-ext) | 5.3.0 | OFL-1.1 (`licenses/newsreader.OFL.txt`) |
| `fonts/geist-{latin,cyrillic}-wght-normal.woff2` | `@fontsource-variable/geist` (latin, cyrillic; the files Settings ships) | 5.3.0 | OFL-1.1 (`licenses/geist.OFL.txt`) |

Mermaid is 11.10 or later on purpose: older versions have a known XSS in diagram labels.
