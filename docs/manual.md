# Rondell manual

Rondell is a Windows app. Hold a hotkey over highlighted text, a link or files, and a ring of pills opens around the
cursor. Each pill runs actions, such as searching, rewriting text with an AI model, starting a program or finding a file.

The default hotkey is **`Ctrl + Space`**. A side button of your mouse works too (see [Mouse setup](#mouse-setup)).

## Contents

- [What the stock rings do](#what-the-stock-rings-do)
- [The UI](#the-ui)
- [Settings](#settings)
- [Jev](#jev)
- [Build with agent](#build-with-agent)
- [Model APIs](#model-apis)
- [Mouse setup](#mouse-setup)
- [Pen and touch](#pen-and-touch)
- [Start from other tools](#start-from-other-tools)
- [Configuration & Requirements](#configuration--requirements)

---

## What the stock rings do

Highlight something and press **`Ctrl + Space`** (or your mouse button). The table shows what the stock settings do then.
You can change every ring, pill, model and hotkey in the Settings window (see [Settings](#settings)). The one stock
hotkey is `Ctrl + Space`. Stock rings and pills have no keys of their own. A ring can have its own hotkeys and mouse
gesture, which open that ring where its rules match (anywhere for a ring without rules). A pill can have a hotkey and a
gesture that run it at once. A pill in your library, or a ready-made one, can have a hotkey too, which works everywhere
([`hotkeys-and-gestures.md`](hotkeys-and-gestures.md)).

| Input Type | Trigger Condition | Routed Pill | Result |
| :--- | :--- | :--- | :--- |
| **Copied files** | Files copied in Explorer | Copy path / Copy name / Rename / To JPG / Note / Summarize / Ask | **Copy path** and **Copy name** copy one a line, folders too. **Rename** asks for the new name first; several files get "Name", "Name (2)", and each keeps its type. **To JPG** saves a JPG beside each picture. **Note** adds the files to the current note. **Ask** opens the prompt bar and asks the strong model about the files, **Summarize** has the fast model summarize them in the chat panel once you click **Send** on "Send 3 files to Anthropic?" (see **Sending files**). |
| **Quick Search** (**Ask** in the AI ring) | Any highlighted text | Ask your fast model, with web search; the answer is a page | Type a question about the selection (Enter alone explains it). The page opens at once in the chat panel with your question, and the answer streams in as the model writes it. Several searches can run at once. With Claude, Gemini or the Antigravity CLI the model can search the web (Claude: at most 10 searches). The page shows source chips and, under each answer, the sites' icons with "N sources". The icons come from Google's favicon service; with Settings → Chat panel → **Source icons** off, sources show their first letter and Google isn't asked. |
| **Any Highlighted Text** | Words, sentences, paragraphs | Search / Translate / Change case / Clean up / Note | **Search** and **Translate** open Google with the text (Translate into your browser's language). **Change case** asks which (Sentence case, lowercase, UPPERCASE, Title Case) and **Clean up** takes out extra spaces and joins hard-wrapped lines, keeping lists and paragraphs; both paste over the selection. **Note** adds the text to the current note. None needs an AI key. |
| **Any Highlighted Text**, then **AI** | Words, sentences, paragraphs | **Spelling** / **Improve** | Sends the highlighted text, with a fixed instruction, to your `fast` model and replaces the selection with the reply. When it can't be pasted, the result is left on the clipboard. |
| **Nothing selected** | Nothing highlighted | Previous / Next / Play or pause / Ask / Chat panel / Find files / Programs / Notes | A ring of round icons. **Programs** opens a row with File Explorer, Browser, Notepad and Calculator. |

---

## The UI

**The welcome window** opens once, the first time Rondell starts: six short steps, any of which can be skipped
(**Skip**, or × to stop); anything you choose can be changed later in Settings. It offers no built-in chat model: those are in Settings; with file search on, Rondell downloads the search model by itself (~0.6 GB). It starts with *Try it*, which needs no AI key: you tidy a messy text with **Clean up** in the real ring, open
the ring with a tap, and draw a circle with the mouse. Only the text in the window changes meanwhile; pills that would open
something or ask an AI only pretend to. Then come the hotkey (**Ctrl + Space** on a new install), **File search**
(Recommended, Choose folders or Not now), **Your languages** and **Start with Windows** (on). The last, *Add AI*, takes your
own key for a provider (Anthropic, Google Gemini, OpenAI, Mistral, DeepSeek or xAI) and gives the premade AI
pills its models (its fast and strong ones become the `fast` and `strong` presets they use; what you changed stays; more
providers can be added later in Settings). **Finish** closes the window and opens your ring at the mouse. While the window
is open, the hotkey and gestures work only for the practice in it.
Settings → System → **Welcome** opens it again.

Rondell draws its own UI as live glass shapes in the theme you chose.

- **Ring of pills** around the cursor: Search, Translate, Change case, Clean up, Note and AI for selected text (the stock **Text selected** ring), clockwise from the top
  right. **AI** opens a ring with Spelling, Improve, Ask and Reply. A pill that calls a model shows that model's or its provider's logo. Hold the hotkey and
  move towards a pill (pie-menu style, no need to reach it; in a **Row** or a **Column** move along the line to the
  pill, or across it at the pill; in a **Hexagon** or a **Square** move to the pill, the nearest one is picked), release to pick it; releasing without a choice closes the ring. When another program
  takes the foreground during the hold (Alt+Tab, Win+Shift+S's snipping overlay), when no window has it (UAC,
  Ctrl+Alt+Del, the lock screen), when Windows let go of one of the hotkey's keys that the hook never saw go up, or
  after a minute, the ring closes without a choice. The hotkey keeps working afterwards. Esc or a click
  outside closes any ring, held or not. After a quick tap (shorter than the **Hold time**, 300 ms by default) the ring stays open for clicking; it also closes
  when another program comes to the front. The hotkey's key may come up before its modifiers: holding only the modifiers
  keeps the ring until they come up or another key goes down (Ctrl+V right after a `Ctrl + F8` ring). A ring's own hotkey  works the same way
  (hold, tap, the wheel) but opens only that ring, and only where one of its own rules matches (other rings' rules
  aren't asked; a ring without rules opens anywhere); in an app none of its rules is for, the key reaches the app; a key
  already taken by the global hotkeys or an earlier ring is skipped and named "(taken)" in the "Invalid hotkey" status
  pill, and so is a pill hotkey any ring already has. Settings asks before it adds a hotkey that is a Windows shortcut
  (Rondell takes it over, so Win + V would no longer open the clipboard history) or one another program holds (Use anyway
  or Cancel), marks it after with a warning sign ("Windows uses this", "Another app uses this"), and refuses Win + L and Ctrl + Alt + Delete,
  which Windows keeps. While it records a hotkey, Rondell catches the keys itself, so pressing Win + V there records it
  instead of opening the clipboard history.
- **Near a screen edge** the ring moves to stay inside the screen (the work area: never under the taskbar), and the
  cursor moves with it to its centre, so a pick is still a move from the middle in any direction (like Kando's "Move
  pointer to the menu center"). It moves only once the press is a hold (the **Hold time** a tap has is up; until then the pick
  counts from where it will be): a quick tap never moves the mouse. Where you release it, it stays. The direction is
  always measured from the ring's centre, with a 26 px dead zone.
- **Sub rings** (a folder pill: one whose only action is **Open a ring**): while the hotkey is held, resting on a folder
  pill for its sub ring's **Hover time** (300 ms by default; its tint deepens meanwhile) opens that ring beside the
  ring you're in, on the folder pill's side: a half circle beside a circle, a hexagon or a square (out past a grid's
  outer pills), a row above or below a row and a column left or right of a column, on the side the pointer is on (below
  or right when it's on the middle line; the other side at the screen's edge); the sub ring's pills keep their size, gap
  and animation, whatever its own shape. The ring you came
  from stays where it was, dimmed, its folder pill lit, and the pointer doesn't move. Release over one of the sub ring's
  pills to run it, with the first press's selection; folder pills in it nest the same way. Pointing back at the ring it
  came from goes back to it (with **Swipe back** or **Back arrow** on; there's no arrow beside it): onto one of its
  pills, or 20 px past the 26 px dead zone that way. Its pills light again as you move over them, and one motion goes
  back one ring; **Back from the middle** works too, round where the sub ring opened. **Open beside** (the sub ring's
  own switch; on by default) decides this. A sub ring never opens beside a Sphere: there the switch shows off and can't
  be changed. With it off, under a Sphere, no room beside it, or a Sphere sub ring, the
  sub ring opens in the ring's place instead, centred where the pointer is (moved into the
  screen like any ring, the pointer moving by as much); the ring closes with its own animation and the sub ring opens
  with its own. There, three switches, the sub ring's own, take you back to the ring it came from, where it was:
  **Swipe back** (on by default): the sub ring looks exactly as Settings shows it, and the way back
  goes toward that ring (seen from its folder pill, wherever on the pill it opened) when that passes between two
  pills with room, else through the gap between pills nearest that way (on a row or column with that ring along the
  line, across it on that ring's side); a short move that way (20 px past the 26 px dead zone) goes
  back; nothing lights up on the way. The pointer stays where it is, short of the parent's pills; the folder pill it
  came from stays unlit until the pointer leaves it, and one motion goes back one ring (the next waits until the pointer
  pauses short of that or moves out a way other than the one it came). The way is the middle 72 % of the room between the pills beside it
  (as the ring picks its pills by direction), so aiming at a pill beside it never goes back.
  **Back arrow** (off): a pill with a back icon takes a place of its own toward that ring instead (on a row or a column, as
  far past the end on that side as the pills there are apart; in a hexagon or a square, the free cell nearest that
  way); moving into it goes back as the ring picks (resting on it
  for the hover time, dragging past it, or with Swipe back on, out past it), and releasing on it or clicking it opens
  that ring again for clicking. A sphere has neither (it picks by turning), nor a sub ring that opens on Release without
  dragging past. **Back from the middle** (off, Hover only): resting in the sub ring's centre for the hover time (once
  the pointer has left it) goes back; a Sphere sub ring always goes back this way (it has no switch). Releasing in the centre closes. **Sub ring opening** and **Hover time** are the sub ring's own (on its page). With **Release**, its folder opens it only when released
  over it, and it stays open for clicking. **Pick by dragging past** (off by default): once the pointer is **Distance**
  past the hovered pill's outer edge (along its direction from the centre; the pill is still picked by direction), that
  pill runs at once, as if released there, and a folder opens its sub ring on that circle where the pointer crossed it,
  whatever Sub ring opening says; in a ring left open for clicking (a sub ring opened on release, a tap) it works with
  nothing held, and a folder dragged past opens as clicked (the marking idea comes from Kando, credited in the licenses).
- **Mouse gestures** (the global one is a clockwise circle to begin with, with a margin of 25 % and a time margin of 100 %; a ring's or a pill's is off until you record one): move the mouse in a shape you drew in Settings (a circle, a zigzag, an
  L; no button or key held) and a ring opens at the cursor for clicking, as after a quick tap (its tap pill doesn't
  run; it always opens with the Orbit motion over 700 ms, whatever its look), or a pill runs, with the selection copied as for a pill's own hotkey. The global gesture opens the
  ring the rules pick, a ring's own that ring, a pill's own runs that pill as its
  hotkey does (a prompt pill opens its bar); pill gestures are checked first, then ring gestures, then the global one.
  You draw it on the whole screen (Settings covers its monitor while you record). The shape counts at any size from
  60 px (at 100 % scaling) and within the gesture's **Time margin** of the recording's time (60 % by default for a new gesture: 0.6-1.6 ×);
  with **Size** on, only at about the size you drew it, measured against the screen's height so it is the same on any
  monitor, within its **Size margin** (50 % by default). It must be drawn in the same direction and,
  for a closed shape (a circle), starting anywhere along it; how far it may stray is the gesture's margin (5-40 % of its
  size, 20 by default). Nothing is watched while the hotkeys are paused, a ring is open, a hotkey is held, a Record and
  replay action records or replays, or Rondell's own window (Settings) is in front; after a match nothing matches for 0.8 s ([`hotkeys-and-gestures.md`](hotkeys-and-gestures.md)).
- **Prompt bar**: the search pills grow out to the right into the pill-shaped input bar. Enter sends, Escape or a click
  elsewhere cancels (also while it listens), and Escape also stops what that opening of the bar started (a run from an
  earlier opening of the same pill's bar keeps going). A pill's own hotkey pressed again closes its bar.
- **Follow up recent answers** (an Ask AI action's **Follow up recent answers**, shown with **Show in the chat panel**; off unless set): a question
  typed in that pill's bar, with nothing selected, can go into a recent conversation instead of starting a new one
  (**Continue chats**, Settings → Chat panel: 15 minutes, 1 hour (the default), 4 hours or 1 day).
  A moment after you stop typing (300 ms) Rondell checks it on this PC against the 10 most recent conversations
  active in that time on the provider of the pill's Ask AI action that shows the chat panel (their title, question and summary from the history; not
  a failed one, nor one a turn is still writing; built-in and local models each count as a provider of their own, so a
  question never goes to a provider the pill doesn't use): the embedding model (Multilingual E5 small) finds the most
  similar one (below a cosine of 0.75 the question is new without asking), and the small built-in model (Qwen3.5 2B
  where the 4B is recommended, else the 0.8B; the other one when only that is downloaded) answers one yes/no: does the
  question continue it? If it does, the first Enter shows an option under the text instead of sending,
  **Continue: <title>** and the conversation's model ("· Claude Opus 5.5"): Enter again or a click sends the question
  into that conversation as a follow-up (its page opens in the panel and the turn runs on that conversation's own model,
  with the bar's files), ← sends it as a new search, Escape hides the option (Escape again closes the bar). An Enter
  before the check is in waits for it up to 0.7 s (the bar's runner line), then sends as new; typing meanwhile cancels
  that Enter. No match, a bar with a selection (it asks about that), or a model that isn't downloaded: Enter sends as
  before. A pill with a Jev *Answer it* action before its chat-panel Ask AI action routes too: a question sent into a conversation
  skips Jev (Jev doesn't see the conversation; the action's *not sure* lane runs), a new one goes to Jev first as before.
  The small model is used only while it's loaded: the bar starts it as it opens, into an empty chat slot only, never in
  another model's place (until then nothing is offered), and a request of yours for another built-in model takes the
  slot at once (the check gives way). A conversation that can't be continued when the question goes (a turn runs on it,
  it's being deleted or gone, its model can't take the files) gets a new search instead. Nothing about the question is
  logged. While a model is missing, the action's editor offers the download (**Recent answers**).
- **Find files** (a pill whose first action is a `files` action for what you type; a `files` action later in a pill opens the
  same list on its query when it gets there): the prompt bar grows down into a list of files as you type (searched on a
  worker a moment after you stop typing; only the latest query runs), best first (a file named what you typed before the rest;
  among close matches, the files you open often or lately, from the bar or elsewhere in Windows, and the newest, though
  a file found only by meaning never passes one whose name has all your words that way), up to 30 (within a moment the search in
  your other languages (**Your languages**, two or more: the query translated by the built-in chat model that's loaded,
  Qwen3.5 2B or 4B, on this PC, where the reranker runs on a graphics card) may bring files the list didn't have, and
  the built-in reranker puts the first ones in a better order, unless you've moved in the list, the pointer is on it or
  it's been there over 0.6 seconds; a list of the newest files by date, "pdf from last week", stays newest first): the
  file as Explorer shows it (a photo's or video's thumbnail, a program's own icon, else its type's icon; the kind's
  glyph until it's made; a cloud, offline or network file only gets its type's icon, so nothing is downloaded), the name
  with the query's words in brighter text, then folder · date · size and a line of the file's text, starting a word or
  two before the first word you typed, on one quiet line; "More matches" divides what the query's filters kept from what its words found without them. A typo in a word of a file's
  name or folder ("invioce", "pyhton", in any script) still finds it. Exact syntax works beside the words: `ext:pdf`
  (or `ext:jpg,png`), `*` and `?` in a name (`report*`, `IMG_????`), `-draft` leaves out files with that word,
  `"quarterly budget"` finds those words in that order, and a size: `>10mb`, `<500kb`, `size:>1gb`; a year on its own
  ("budget 2024") means files changed that year, unless a file the words find has the year in its name. Folders whose
  name has the words are listed among the files with a folder icon; Enter, a click or Open opens one in Explorer. Installed apps and Windows settings pages whose
  names match well ("calc", "bluetooth", up to 4) come first, with their own icon and "App" or "Settings · System", also
  while file search is off; Enter or a click starts one, Ctrl+Enter shows an app's file in its folder. With a selection it opens on that (its first line, selected so
  typing replaces it). ↑ / ↓, Page Up / Down, Home and End move, Enter shows the file in its folder, Ctrl+Enter opens it
  (a program or script is shown in its folder instead, never started), Ctrl+C copies its path (unless text is selected
  in the bar), Tab puts its path in the bar, Escape closes. Typing a path (`C:\`, `D:/`, `~\`, `%USERPROFILE%\`,
  `\\server\share\`) lists what's in that folder, the names starting with what follows the last `\` first, also while
  file search is off (a share only once you've typed in the bar: a selected share path is searched for, not opened); Tab on a folder goes into it. Before you type, it lists the files and folders you opened from it
  lately and your newest changed files, newest first. A click shows it in its folder, and the picked or hovered row has Open and Copy path.
  Ctrl+K (the picked row) or a right-click on a row opens its list: Open, Open with…, Show in folder, Copy path, Copy file,
  Rename, Delete and More options (Windows' own menu); a program, script or shortcut has no Open, Open with… or More
  options, a folder no Open with…, Show in folder or Delete, an app Open and Show in folder, a settings page Open. F2
  renames the picked file in its row (Enter keeps the new name, Escape doesn't); Delete moves it to the Recycle Bin at
  once and Ctrl+Z in the bar brings it back.
  **Preview**: a panel beside the bar shows the picked file and follows the arrows: a picture (with its size and
  when it was taken), a PDF's first page and page count, a text's lines around the first word you typed (marked), a
  folder's first entries; apps and settings pages hide it. F1 or the picked row's eye shows or hides it for that bar;
  Settings → File search **Preview** (on unless set off) decides whether it opens shown. Files in the
  cloud that aren't on this PC, offline and network files are never read for it: they show their icon. Five
  and a half rows show (the half row says there's more), then the list scrolls. File search off, no index yet or nothing
  found: a line says so (off: with **Open Settings**; no match while the search-by-meaning model isn't installed: "Search by meaning isn't installed", or "Search by meaning is downloading", with **Open Settings**, and the search used words only). While that model is still loading, what the words find shows at once and what it
  finds by meaning is added under it. The bar grows down from where it opened and never past the screen
  (the list scrolls). See [`find-files.md`](find-files.md).
- **Status pill**: the other pills turn into a status pill that shows progress ("…" = busy) and results. It lets clicks
  through and stays while a pill is still running; only while it asks before a pill sends files (**Cancel** / **Send**,
  see **Sending files**) does it take clicks, and on its × while a pill runs. The × stops every running pill, and so does
  Esc (alone, no Ctrl, Alt, Shift or Win) while the × shows and no ring is open (in the prompt bar or the chat panel
  Escape is theirs). A pill run by its own hotkey, a quick tap or a gesture shows the busy status pill at the cursor
  once it has run for 0.7 s (not one that opens a bar, shows the chat panel or only controls media).
- **Chat panel**: after a search the bar becomes the panel's header, which slides to the panel's place: by default where you left it (**Where answers appear** → **Where I left it**; its place and width are kept across restarts, a height only if you dragged it;
  nothing kept yet: the right edge), or the **Right edge** of the screen you pick, or **At the cursor**. It shows the
  title: "Quick Search", or the pill's own label (when the label isn't just the model's name, e.g. *Summarize*); until
  the page shows, seconds and a busy indicator sit on the right, then a History button (clock) and ×, and the title
  shimmers while a turn runs. As soon as the search starts the panel grows downward to show the page, and the answer
  streams into it as the model writes it (status line: thinking, the search's query, Stop); the panel follows the text
  down (screen height at most, then it scrolls, following the end only while you are there; scrolled up, a round button
  or End takes you back), and each turn's status line counts its seconds. The history page opens at least half the
  screen tall. The panel has its own window, so it stays on its monitor while the ring follows the cursor. Drag the header to move the panel (the header stays on screen; dropped on
  another monitor, the panel moves there and keeps its size at that monitor's scale), and its left, right or bottom edge
  to resize it (the text scales with its width; the width is kept for the next answer, a dragged height until a new
  search); × or Escape (or Alt+F4) closes it, and so does a click outside it once you've clicked in it (see below); web
  links open in the browser; the header's History button and past answers open inside it. WebView2 runs only while answers are shown and is released a
  minute after the panel closes.
- **Copy**: under every answer (and follow-up) a Copy button puts the answer on the clipboard as Markdown, with the
  sources it cites listed after it; it shows "Copied" for a moment. Code blocks keep their own Copy. Beside it (advanced
  view) a quiet stats line: the model (on the first answer, or a fallback), time, tokens (a follow-up shows its cache
  reads) and cost; hover it for effort, searches and the full token counts. A model with no known price shows no cost. A
  page's total cost is in History.
- **History** (the list of past answers, kept in `answers.db` in the `Answers` folder; if that file is damaged,
  Rondell sets it aside as `answers.db.bad` and starts again): each answer's line shows its title, a summary under it and
  the pill label, date, files, follow-ups, sources and cost; hover the title for the whole question. The search box matches
  the title, summary, question, pill label, attached file names and date. **Titles** are written on this PC by the small built-in
  model (Qwen3.5 2B on a PC the 4B is recommended for, else the 0.8B, or the other one when only that is downloaded;
  only when one is, Settings → Models → Built-in models), never by the answer's model and never with its system prompt:
  its instructions are `panel.titlePrompt` in the settings file (not shown in Settings), and Rondell adds the conversation and asks for JSON with a title (80 characters at most) and a summary (400). A new answer gets
  its title as soon as it's written, a follow-up a new one; older answers get theirs in the background while the PC is
  idle (no keyboard or mouse for a minute, on AC power, the CPU not busy), newest first. The model runs only when it's
  loaded or nothing else is (it's never put in another model's place, and a request of yours for another built-in model
  stops a title being written, which is asked again later) and never on battery; until then, or without it, the line
  shows the question's start. Each entry has a delete (trash) button, and "Clear all" asks first. Deleting removes the page, its saved
  conversation and its attachments, never one a turn is still writing. "Clear all" also removes leftover files in the
  `Answers` folder and clears the panel's browsing data. While Remove, Clear all or the age limit works, the pages it takes are marked: a follow-up on one is refused ("this answer is
  being deleted"), and no turn can claim it. The list shows the first 100 matches ("Show more" adds the next 100).
  Answers whose last activity (a follow-up counts) is older than **Keep answers** (Settings → Chat panel: 30 days, 90 days (default), 1 year, Forever = 0) are deleted when a new search runs (a page that can't be
  deleted yet is tried again by the next search). In a plain browser the page can search but not delete.
- **Follow-ups** (Claude, Gemini, OpenAI, Antigravity CLI and local answers): a prompt bar sits at the end of the answer, so it rides the
  panel's bottom edge as the panel grows and stays in view once the page scrolls; it's laid out as the floating prompt
  bar (40 px, paperclip and send) and filled as the pill builder's bar in Settings. Enter sends (Shift+Enter adds a
  line); while the answer streams in the composer is disabled and its button stops the turn (one follow-up at a time per
  page), and the header shows the busy indicator. Pick files with the paperclip, or paste or drop them on the composer,
  to send them with the question (chips with ×; files alone ask to explain them); the conversation's model must take
  them, by the prompt bar's rules (kinds, image and total size), or the question and its files come back with the
  reason. They're kept next to the page with the first answer's and sent again with every later follow-up. Escape closes
  the panel, but not while the composer holds a draft. A question longer than 8 lines is folded, with **Show more**.
  When Claude's code execution makes files (a chart, a CSV), Rondell fetches them with the Files API after the answer and
  shows them in it (an image, or a Save chip; 10 MB a file, 20 MB an answer, else a note says why). A failed turn has
  **Retry**, which asks again in its place; a stopped turn keeps its partial answer and can be followed up. Each conversation is saved next to its page, without the API key. Attachments are copied next to the page on the first answer, so follow-ups don't depend on `%TEMP%` (a copy that
  fails fails the search, with the reason on the status pill). A follow-up that ends at the length or search-step limit
  still continues the conversation. Follow-ups keep the model,
  effort, system prompt and web search of the first question, so Claude reads the earlier turns from the prompt cache.
  Past answers opened from "History" can be followed up too. Each search and follow-up adds a line to `worker.log` in the `Answers` folder (started, HTTP status and time, retries, or the error; rotated at 1 MB). The log
  never holds what was asked or attached: a page is named by its time and a short hash of its name ("2025-03-14
  101500 #3fa2"; a page's name starts with its question), an attachment by its number, and a provider's error by its
  first 160 characters with any run of 12 or more characters that the request held left out (an API can quote what it
  was sent); a turn that fails, or panics, writes the error
  into the page instead of leaving it waiting, and pages left pending when Rondell quit are marked failed at the next
  start. Exit and logoff stop every running turn, so each page keeps what had arrived and isn't
  left pending. More detail: [`answer-panel.md`](answer-panel.md).
- **Pin** (on by default): the pin at the top left of the panel's header. Pinned (the pin in the accent), the
  panel stays up when you click elsewhere. Unpinned (a crossed-out pin), a click outside closes it, as described next.
  Clicking the pin applies at once and is saved. Settings → Chat panel → **Pinned** is the same switch.
- **Intelligent UI** (off by default): Settings → Chat panel. New chats ask the model for an
  OpenUI answer (cards, tables, charts, tabs, steps) instead of Markdown, with every provider, built-in and local models
  too, and the panel draws it. A reply that isn't one, or draws nothing, shows as Markdown. Copy copies the text it
  shows; titles and follow-up matching read its text. It costs about 2,450 more input tokens a request (Claude's count),
  and small built-in models often get the format wrong. A follow-up keeps its chat's format.
- **Source icons** (on by default): Settings → Chat panel. On, each source shows its site's favicon
  from Google's favicon service (Google sees which sites an answer cited). Off, each shows the site's initial and the
  page makes no favicon request at all; turning it off also removes the icons from an open panel.
- **Keep ready** (off by default): Settings → Chat panel. On, the panel's page view is made a few
  seconds after Rondell starts and kept hidden after each close, so the first answer after a pause opens as fast as the
  next one. It holds about 100 MB of memory while the panel is closed and uses no CPU. Off, the panel lets it go a
  minute after it closes and makes a new one for the next answer; turning it off lets a kept one go at once.
- **Font** (Geist by default): Settings → Chat panel. The typeface of the answers (prose, headings,
  Intelligent UI text); buttons, labels and chart text stay Geist. The list has Rondell's own Geist and Source Serif 4, then
  every font installed on the PC (for all users or just you), each drawn in its own face, with a search box. Only a
  bundled or installed family's name reaches the panel; a font that is missing later shows as Geist.
- **Click outside** (unpinned): the panel opens without taking the focus, so you can keep typing where you were and it
  stays. Once you click in it (the page, the composer, or the header, which then gives the page the focus) it is
  *engaged*, and when the foreground then goes to any other window (a click anywhere outside, the taskbar, Alt+Tab) it
  closes with its usual animation. It doesn't close: between the panel's
  own windows (header, page, WebView2's windows, a dialog the page owns); while the header is held or an edge is being
  dragged; when the browser comes up after the panel opened a link (the first foreground change within 3 s after a link,
  which also sets the panel back to not engaged); when Rondell's own prompt bar or Settings takes the foreground (also
  back to not engaged, so the panel waits to be clicked again). A follow-up still streaming doesn't keep it open: its
  turn goes on writing the page, which is in History (and **Last answer**).
- Rings open on the monitor with the cursor; a ring or prompt bar still open on another monitor closes (the chat panel
  stays).
- **Chat panel look** (Settings → Chat panel): **Where answers appear** (**Where I left it**, the default, **Right
  edge**, with a **Screen** to pick, or **At the cursor**), **What the panel shows** (**Full details**, the default: the
  sources, time, tokens and cost under each answer; **With the model**: the questions, the model above each answer and the
  answers; **Just the answer**), **Light or dark** (**System**, the default, **Light** or **Dark**) and **Text size** (four
  sizes; the second is the default, answer text 16 px at the panel's default width). A change applies to an open panel at
  once; light or dark applies to the next answer. A page opened in a browser has a top row with the title and "History →".
  The page loads nothing from the web on its own, only the sources' icons from Google unless **Source icons** is off.
  Answers show Markdown: headings, nested and task lists, `> [!NOTE]` / `> [!WARNING]` callouts, footnotes, `<details>`,
  math (`$…$`, `$$…$$`, `\(…\)`, `\[…\]`; "$5 and $10" stays money), tables (a wide one scrolls sideways in its own box,
  a long one under a header row that stays), code (highlighted once the turn is done, with Copy and Save; an ` ```svg `
  block shows as its image, an ` ```html ` block has a Preview in a sandboxed frame without scripts) and mermaid
  diagrams. Nothing in an answer loads from the web before you click it (an address could carry data out): a web image is
  a box with its alt text and host until clicked, YouTube and Vimeo links get a card (a YouTube one opens the video in
  the browser, a Vimeo one becomes the player with do-not-track), and links to video and audio files get the page's own
  player. An embedded `data:` image, and an image the model made, shows at once (click: larger, with Save); a `data:` file
  is a chip with its name and size. Save asks where in the Windows Save dialog (starting in Downloads, and asking before
  replacing a file); nothing is written anywhere else. The page honours **Reduce motion** and announces its status line to
  screen readers.
- Images attached in the prompt bar get their thumbnails on a background thread (a blank square until then). A chip
  turns red for a file the pill's model can't take (kind, OpenAI audio only as WAV or MP3, image and total size), and
  the file picker offers only what it can. Files can also be dropped on the bar or pasted (copied files). A bitmap
  pasted with Ctrl+V is saved as `%TEMP%\Rondell paste <ms>.png`; it's deleted when its chip is removed or the bar is
  cancelled, and pastes that were sent are swept a day later (at startup and every hour).
- With Voice input (Settings → Models) on and downloaded, an empty prompt bar's button is a microphone: click it and talk (with **Hold to
  record** on, hold it). Words show dimmer as you speak and go in as plain text at the caret once heard; a wave shows
  your voice. Click Stop or type to stop; Escape closes the bar and stops listening; Enter sends what's in the bar (words not yet in are dropped). Once
  there is text the mic sits beside Send. Right-click the mic to pick the microphone or switch Hold to record. An Input
  action with *Listen right away* opens its bar listening.

---

## Settings

Tray menu → **History** shows past answers in the chat panel, **Last answer** the newest one, ready for follow-ups.
Tray menu → **Settings…** (also the tray icon's double-click, or starting `rondell.exe` again) opens the Settings window
(a web page in WebView2), a normal window with its own taskbar button (Alt+Tab,
other programs go above it when clicked, its taskbar button minimizes it). Its pages are listed on the left: **Rings**
(opened into your rings, and the current ring into its pills, so one click opens a pill), **Models** (one row per
provider, Jev included, those in use first; a provider's models and **Add model** are in its pane), **Shortcuts** (every key and gesture in one place, the same ones you can set
where they belong: **Global** (the **Hotkeys** and the gesture that open the ring the rules pick, the **Hold time** and the **Copy wait**), **Rings** (the rings with
their own keys or gesture; **Add a ring** lists the others to give one a key, and **New ring** makes one; a row's × takes
its keys and gesture away; a turned-off ring's rows, and its pills', say **Off** and their shortcuts do nothing), **Pills** (a pill's key and gesture; **Add a pill** picks one from a searchable list of ring pills, your
library, the basic pills (**New**) and ready-made pills; a basic or ready-made one becomes a new library pill and opens its editor right there,
and **Build with agent** at the foot of the list opens an empty one with the cursor in its **Build with agent** bar
(**Back to Shortcuts**; it's kept once you save it, with a key or without; left untouched, it's dropped); a library pill's name opens the same editor; a library pill takes a key only, also from its
card's **Key…**; a copy of it put in a ring has none; a row's × (on hover) takes its key and gesture away); a ring's page has them at the end of its trigger sentence and under **Keys** in
its pane (a ring a rule can open also has a **Shared keys** row above it: the **Global** ones, quieter and without a
remove button, a click goes to Shortcuts, and a switch, on by default; off, they never open this ring: the next ring
whose rules match opens instead, and its own keys still open it where its rules match), a
pill's panel in its **Shortcut** row; a gesture is a shape you draw once in a small recorder, with a margin of error)
and **Settings**, whose sections are listed under it, one page each: **Chat panel** (where answers appear, text size, font,
how long answers are kept, how recent a chat a new question may continue, pinned panel, rich answers, source icons, light or dark, details), **Notes** (where the notes panel appears, by the cursor or where you left it; Pinned), **Theme**, **File search**, **Media** (the default
player, the volume's keys, step, look, overlay time and sound), **System** (Start with Windows, **Your languages**, **Excluded apps**, **Step aside in full screen**, **Keep result on clipboard**, **Appearance**, **Messages stay**, **Reduce motion** (off by default; on turns off movement in rings, panels and Settings), **Done sound** and **Error sound**: a light chime as a pill finishes without an error, a soft low tone as one stops with an error, both off by default; nothing plays for a pill you stop, a question you dismiss, a chat answer you stop or one that only opens a ring or the Find files bar) and **Backup** (**Export… / Import…** of the settings file, **Import chats…** from ChatGPT, Claude and Gemini, and **Reset to defaults**) and **About** (the **Version**, **Third-party licenses** and **Diagnostics** → **Copy diagnostics**, which puts the versions and the end of the log, scrubbed, on the clipboard for a bug report). It saves as you go, except in a ring or a pill: leaving one you changed asks **Save**, **Don't save** (back to how it
was) or **Cancel**, and while it holds changes **Discard** and **Save** sit at the canvas's bottom right; each has its own **Undo** (at its bottom left, or Ctrl+Z outside a text field). Under it, while file search is on, a row says how far its index is ("Finding files",
"Indexing files 31k / 50k", "Indexing paused", "Index up to date"; the card's full line in its tooltip) with a pause button; a click opens **File search**.
Rondell applies a save right away. Closing the window saves a pending edit first; if that save fails the window stays and
says so.

- **Rings** fills the window: a title row with the ring's name and its ⋯ menu beside it, each ring's trigger as one
  sentence (**Opens when** text has todo in notepad, or any text, and its keys; its **Edit** button opens it in the right pane: a line
  per condition in words (**When**, then **Or**) that opens its rows, **Selected**, **App**, **Site** (host names such as `youtube.com`, its subdomains too; a pasted link keeps its host; empty: any site; Rondell knows the site from copied web text, or else from Chrome's address bar), **Cursor at**, **Cursor over** and its words, pattern or question; **+ Or**, **Not in**, **Shared keys**, **Keys** and
  **Order** Earlier / Later (or drag the ring up or down the list on the left, or Alt+Up / Down on it), and an **Active** switch that turns the ring off),
  the ring itself (at the real ring's size), under it the quick tap's own slot (**Quick tap** and the tap pill as a full
  pill, label and icon, even in an icons-only ring; it works like any pill: click edits it, right-click Edit / Replace…
  / Remove, drag it into the ring and the ring has no tap pill, drop a ring pill or a card on it to make that the tap;
  with no tap pill a `+` beside its name that picks one or makes a new tap pill; a sub ring shows the slot only once it has a key
  or gesture of its own, as its pill ignores the quick tap; the ring's centre shows nothing, and the real
  ring never shows the quick tap) and the **Build with agent** bar, and on the right a pane that is always open with two
  tabs, **Add pill** and **Edit ring** (the ring's look and settings, below); **Replace…** takes the pane's place with a
  back button on top, and a pill's editor takes the whole page (below).
  - **The ring has no empty spots** and no `+`: its pills sit evenly around the centre in their order, whatever their
    number (1-10), as the real ring draws them and at its size (smaller only when the window is). **Add:** the **Add
    pill** tab lists your **Library** (pills and rings you saved: a click adds a pill or brings a ring back,
    right-click removes one), **Basics** (Ask AI, Rewrite, Open a website, Run a program, Press keys, Record and replay, Find files,
    Media, **Ring**, **Bookmarks**, **Clipboard**) and **Ready-made** pills (**Improve**, **Spelling** and **Translate** first, then the other recipes) as two columns of cards.
    The Ready-made pills also cover: **Paste plain text**, **Clean up pasted text**, **Clean a list**, **Pull out links or emails**,
    **Calculate**, **Insert date and time**, **Plain language**, **Action items**, **Draft an email**, **Check the tone**,
    **Search with…** (Google, YouTube, Maps or Wikipedia), **Dictate here**, **Dictate and polish**, **Copy text from screen**,
    **Translate screen text** and **Explain what I'm seeing** (you drag a box around part of the screen), **Screenshot to note**, **Copy a color**, **Copy file paths**,
    **Save clipboard as a file**, **Images for sharing**, **Better file names** (shows the new names first and asks),
    **Undo last rename**, **Always on top**, **Mic mute**, **Switch sound output**, **Keep awake**, **Light or dark mode**,
    **Rewrite as…** (pick Formal, Friendly, Shorter, Simpler or Confident), **Pick at random** (one line of the selection), **Format JSON**,
    **Copy clean link** (without `utm_…`, `fbclid` and other tracking parts), **Hold this** (holds the selected text; with
    nothing selected, pastes it), **Add to journal** (Journal.md in Documents, with the date), **Sort into lists** (Jev
    adds the text to Ideas.md, Tasks.md or Questions.md in Documents), **Open in Maps**, **Email this address**,
    **Meeting mute** (sound and mic, always together), **Picture to text** (copies the text in a copied picture), **Save a screenshot** (in
    Documents), **Snap left**, **Snap right**, **Night mode** (dark mode and 30% brightness), **Wi-Fi on or off** and
    **Bluetooth on or off**. They are
    ordinary pills built from the same actions, so you can change any of them. Each card is drawn as the ring's pill: a task icon (never a provider's logo) and the name. Search also matches a card's
    description. **All** | **AI** | **No AI** under the search shows every card, only those with an Ask AI action (Jev's
    too), or only the rest; a search looks through all of them and filters both lists; **Paste** and **Blank** are
    at the foot. **Ring** is a sub ring: a pill named **Ring**, with the ring icon, that opens a new ring of its own
    named Ring, or Ring 2… when the ring has one already (for more pills than the ring holds); dragged in, it adds that empty ring. A
    click, Enter or right-click on **Ring** lists **Empty**, **Copy of** each ring (a sub ring of its own, with copies of
    its pills), **Link to** each other ring (the pill opens that same ring, so its edits show wherever it opens) and
    the library's rings. A library ring's card dragged into the ring lands as a sub ring copy; a ring dragged from the
    left nav onto the ring asks **Copy here** or **Link here**; the nav ring's right-click has **Copy as sub ring** and
    **Link as sub ring**, into the ring shown. A click (or Enter) on a card adds its
    pill at the end of the ring; dragging it onto the ring puts it in at the spot nearest where you drop it. **Dragging**
    (a card or a ring pill, pointer events: picked up after a few pixels, so a click still clicks): a real glass pill
    follows the pointer; a card over the ring makes the others glide apart round the ring to leave a gap where it would
    land, a ring pill over another makes that one glide round to its place; dropped, it settles into its spot with a
    short spring; on the tap slot it becomes the quick tap and the ring closes up; anywhere else, or
    Escape, it flies back and nothing changes. A full ring (10 pills; a Hexagon 36, a Square 48) takes no new pill: it shakes, and a card's click,
    **Paste**, **Duplicate** or the builder's **Apply** offers **Save to library** instead (a dragged card, a library card
    or the **Ring** card is just refused). **Alt + the
    arrow keys** on a focused ring pill move it one place (announced, e.g. “Formal, 2 of 6”); with reduced motion
    (**Reduce motion** on) the pills still glide, sooner and with no overshoot. A pill from a card wears that card's icon (the Basics' **Ask AI** keeps *auto*: its
    model's logo); **Translate** adds a pill that translates into English (change the language in its prompt), **Google
    Translate** one that opens English (`tl=` in its URL). An 11th pill is refused: the ring shakes and a toast says a
    Ring pill holds more. **Drag a pill onto another** to swap the two; dropped on the tap slot (a pill or a
    card) it becomes the quick tap and leaves the ring, which closes up; the tap pill dragged onto the ring goes in
    there. **Clicking a sub ring's pill opens that ring's page** (Enter too); right-click it for **Edit** (the pill
    editor), **Replace…** or **Remove**. In the left nav a sub ring (a ring some pill opens that has no conditions of
    its own) is listed under the first ring whose pill opens it, one level in, and further down for a sub ring inside a
    sub ring; a ring with its own conditions stays on top. Right-click a ring in the left nav for **Edit** (its Edit ring
    tab), **Rename** (type the name in its row; Enter keeps it, Escape doesn't), **Duplicate** or **Delete**. Its page's title is just its own name (the nav nests it
    under its parent); its card reads *Opens from **Tools** in Text* and its pane's **From** opens that pill. Going into
    a sub ring and back up to its parent doesn't ask to save: the changes are kept. A sub ring and its pill share one
    name: renaming the ring (Edit ring → **Name**) renames the pill, and renaming the pill renames the ring when it is
    the only pill that opens it (with several, the ring renames those named as it was). **Remove** on the pill takes an empty sub ring with it (Undo brings
    both back) and asks first when the ring has pills (**Keep the ring** / **Remove both**); *Delete ring* on a sub ring
    removes its pill too (its toast's Undo brings back just the ring and its pills; other changes made meanwhile stay).
    A ring with conditions of its own keeps its name apart from the pills that open it.
  - **The pane** keeps the tab you were on. **Clicking a ring pill** opens its editor over the whole page (the ring and
    its pane give way; the pill morphs into the editor's first card), with a back button top left (Escape too) that
    returns to the ring with the tab you were on, the focus on the pill. **Replace…** and the quick tap's **New tap
    pill…** show the Add pill list with a back button and the title **Replace** or **Quick tap** in place of the tabs;
    picking a card does it and goes back. **Blank** starts empty (and opens its editor).
  - **Rings → Edit ring** (the right pane's second tab; each ring has its own; its glass is its **Look** row, see Looks) sets how that ring looks: the layout, whatever the number of pills, clockwise from the top: one pill
    at the top, but 2, 6 and 10 a pair either side of it (**Circle**, the default: evenly on a roundish oval as
    small as the gap allows, each pill the gap from its neighbours and from the cursor's dead zone; **Row**: one row
    through the cursor, left to right, the gap apart, only for an icons-only ring (it can't be picked otherwise, and a
    row ring with a pill that isn't round is laid out as Circle until it is); **Column**: one column through the cursor,
    top to bottom; **Hexagon**: round pills in a honeycomb around an empty middle the size of one pill (the cursor),
    six around it, then the next ring from the top clockwise; **Square**: the same on a square grid, eight around it,
    then the next ring; both only for an icons-only ring, as Row, and the only layouts past 10 pills (a Hexagon holds
    36, a Square 48, the others 10: a layout that holds fewer than the ring has is dimmed, its tooltip says how many it
    holds); **Sphere**: a ball of round discs, the ring's pills on the ones in front and faint ghosts on the
    rest, that turns with the mouse while the hotkey is held, the pill in front being the one picked (see **Sphere
    ring** below)), how the ring opens and closes
    (**Open/close animation**: **Fade**, it grows out of the cursor and fades; **Spring**, the default, it springs out
    clockwise and is drawn back into the cursor; **Liquid**, one blob splits into pills that stretch as they fly and are
    pulled back in; **Frost**, it appears in place as the glass frosts over; **Orbit**, it swings in along the ring and
    swings on as it fades) and its **Duration** (how long the open takes, 100–1500 ms, whatever the style and the number of pills: each
    is sped up or slowed down to fit it, and the close by the same factor; 740 ms by default, Spring's own for 6 pills), the pill width and height (one
    **Size** slider instead while the pills are round: Icons only, Row, Hexagon or Square), **Between pills** (on Circle: **Roomy**,
    the default, from 5 pills keeps a middle of half a pill's width plus half its height; **Medium** two thirds of
    that; **Snug** only the gap past the cursor's dead zone; each grows when the pills need more room; on Row, Column, Hexagon and Square a slider, the gap between neighbours, 4–40 px, 12 by default) and the distance from the centre (Circle and Sphere only: the others hide it; picking Row or Column sets it to 0, and a
    Row or Column saved with one gets the gap that keeps its length instead). A stage plays the picked motion once with the ring's own pill names (open, hold, close,
    then back to the ring held open): as it comes on screen, when a chip is picked, hovered or focused, on Replay and
    when the Duration slider is let go; it plays with reduced motion too, as the ring does. The ring on the page changes
    as you drag (it doesn't play the motion). The real ring uses the same layout. A duplicate ring starts with its source's look, a sub ring with the look of the ring it sits in. **Magnetic pills** (in Pills, on by default) makes a hovered pill with a name
    lean toward the pointer and stretch after it, **Magnetic icons** (off by default) a round
    icon-only one; off, only its colour and edge show the hover, as with reduced motion. **Hover
    border** (in Pills, 1–4 px in halves, 1 px by default) is how wide the hovered pill's border is
    drawn in its colour; the others keep their 1 px border. Reset puts the
    sizes, spacing and hover back and keeps the layout, the motion and the duration. The pills' glass is
    Settings → **Theme**'s. Where Windows can't blur the desktop (Windows 10, Transparency effects off, battery saver) Flat is used instead, and the Theme page says why. **Sound** is the click a pill makes as the
    hover reaches it (once per pill, never as it leaves): **Off** or one of six (**Clink** by default), at one **Volume** for all of them (50 % by default) with a
    ▶ to hear it; picking a sound or letting go of the volume plays it too. Under it, **On open** plays a soft rise as
    the ring opens (once a press; not as a sub ring opens or you go back from one) and **On choose** a soft pop as you
    choose a pill in it (an Input action's choice ring plays neither), both at that volume and off by default; turning one on plays it once. **Picking** (between the sizes and Sound): on a sub ring's page **Sub ring opening**, **Hover** (the
    default, with its **Hover time**) or **Release**, and on every ring **Pick by dragging past** with its **Distance**
    (40 px when switched on); on a sub ring's page **Swipe back**, **Back arrow** and **Back from the middle**, each shown
    only where it can act; see **Sub rings**.
  - **Look → Cursor → Hide while a ring is open** (off unless set) hides the mouse cursor while
    the ring is open: every system cursor is swapped for a blank one, and your own come back as the ring closes, however
    it closes (a pill, release, Escape, another window taking over), and when Rondell exits. A tap ring (stays open for
    clicking) shows it. If Rondell was killed while it was hidden, the next start brings it back (when any ring hides
    it).
  - **Position** (Edit ring, under Icons only; Row, Column and Square only): **Cursor** (the default) opens the ring
    at the cursor, **Fixed** at a spot on the screen (the middle until one is picked): **Pick on screen…** shows the ring
    on screen to move into place, then **Done** keeps it and **Cancel** or Escape doesn't.
  - **Icons only** (Edit ring, under the layouts) makes every pill in that ring a round, icon-only pill (a pill without an icon keeps its label). A Row, Hexagon or Square (drawn only when every pill is round) and a
    Sphere (discs with just the icon) are always icons only, so on those layouts the switch shows on and disabled; picking
    one never changes the ring's own choice, which is the switch again on Circle and Column (off unless you turned it on). While the pills
    are round, **Background** (in Pills, on by default) turned off leaves each round pill only its
    icon: its glass shows only while the pointer is on it (and as it is chosen). **Show name on hover** (in Pills, on by default) shows the pill's name in a small glass tag beside the hovered icon, on its outer side
    (away from the ring's middle; above a Row, right of a Column), or on a side clear of the other pills when one is
    there, kept on screen; it fades in and out and never takes a click.
  - **Sphere ring** (a layout you pick): a ball of 32 round discs lying on its surface around the cursor (a disc toward the rim is an ellipse along
    the outline; the back ones are hidden). The ring's pills take the discs nearest the front at rest, spread apart and
    numbered clockwise from the top; the others are faint dashed ghosts, so the ball is always whole (3 pills are 3
    glass discs among 29 ghosts). A disc shows only its pill's icon (a pill without one is a plain disc); the selected
    one takes the pill's colour, grows 14 % and has the largest icon, and its icon and name show in a glass pill just
    under the ball. The pointer's offset from where the ring opened turns it: moving toward a pill brings it to the
    front (0.72° a px sideways, 0.55° up and down, nothing inside 10 px); back at the start it is at rest with a gap in
    front, so nothing is selected. The pill in front is the hover (tint, sound, folder dwell and sub rings as in the
    circle), so a release runs it; resting the mouse a moment settles the ball exactly onto the selected pill, and it
    stays there until the mouse moves on (a shaky hand doesn't pull it to the next one). It opens out of the cursor on
    its own spring and closes as Spring does (every disc drawn into the cursor as it fades; closed without a pick, the
    selected one grows a little and goes last); the ring's Open/close animation and Duration don't apply, Pick by
    dragging past is off, and neither do the pill width and height (Edit ring hides all of them while Sphere is picked):
    the ball is 150 px a radian at the front (about 235 px across) plus the distance from the centre, and the discs'
    size follows from it. Tapped (left open for clicking), it stays as it is and any disc you can see is clicked where
    it is drawn (the front one where they overlap). The ring on the Rings page draws the ball at rest too (the same
    discs as the Sphere layout card, at the native size: the ring's pills with their real icons and glass on the front
    slots, dashed ghosts on the rest; hover or focus a disc for its tint, +14 % and its name in a glass pill under the
    ball). Click a disc (or Enter) to edit its pill, right-click and Alt+arrows work as on the circle; a dragged pill
    (or a card from Add pill) lands on the nearest disc's place and the discs re-seat on the drop, the others don't
    glide. Ring order is clockwise round the ball at rest.
  - A pill with no spot in the ring (**Take out of the ring** in the pill's card in the editor, offered only while
    its shortcut or the quick tap still reaches it) isn't listed under the ring any more: pick it from the **Quick tap** slot
    under the ring (it lists the pills), or add one with **New tap pill…**. A quick tap pill another one replaces goes into
    the ring (a full ring with no room for it refuses the new one), and a full ring's pill that nothing reaches loads
    into the library (not a Ring pill: it stays, listed by the quick tap).
    For one pill: the editor's **Only the icon**.
  - **Right-click a pill** for **Edit**, **Replace…** (the Add pill list opens in the pane; the new pill takes its place
    and its quick tap; on a Ring pill its sub ring goes too, asked first when it has pills), **Move to library** (out of the ring, kept in your library) or **Remove** (asks first; Undo brings it back).
  - **Edit ring → Add** has **Paste…**
    (a pill someone shared; a ring goes in through **New ring**).
- **The pill editor** (a workflow builder, like Zapier or Make): clicking a pill (in the ring or the left nav, or
  right-clicking it in the real ring) opens it over the page. The title row has **‹ ring name** (back, or Escape) and the
  pill's name. Below, a row with where the pill is picked from
  (**Picked from** its ring **or with** its shortcut: a key and a gesture), then the pill's flow on a dotted canvas: first the pill itself (click it for its name, icon, colour and rules), then its actions top to bottom as cards, each
  with a **+** on the line above it to put a new action there and one more **+** at the end. A **+** turns the inspector
  into the action picker, laid out like **Add pill** (a back button, **Search**, the actions as cards under *Ask*, *Logic*,
  *Screen*, *Text*, *Files*, *Open* and *Do*, and first *Suggested* by the action before it: after a Screenshot, Find on
  screen; after Find on screen, Render element and Click; after an AI action, Paste text and Copy to clipboard; after a Text, Paste
  text and Copy to clipboard with its text; after Read a file, Ask AI on its text); a card goes in at that **+** and
  opens its editor, and Back or Escape shows what the inspector had. An If, Jev or yes / no Input action's lanes (**If
  yes** / **If no**, or **If Jev answers** / **If not sure**) fork from its card, each named on its line (**Yes** /
  **No**) with a **+** on every stretch of line; a lane that ends the pill (a Stop, Find files or Open a ring action last)
  stops at that card, the others meet again at a dot under the card, and what you add below the dot runs after them.
  Lanes nest up to 3 levels, and when they're wider than the window the canvas scrolls sideways. Click a card to pick it: its fields show in the **inspector** on the right. The pill's card has the pill as
  it looks, its **Name**, then **Icon** (Auto, None, a provider logo, icons from the Iconoir, Lucide, Tabler or Brands (Simple Icons, in one colour) library with search,
  or **Your icons**: upload a PNG, JPG, SVG or ICO, scaled to 96 × 96 and kept in Rondell's `Icons\` folder; until you pick one, naming a ready-made or Auto-icon pill after a well-known site or app, say YouTube, gives it that icon; the popup's **Colour** gives the icon a colour of its own), **Only
  the icon** (a round pill without its name), **Hover colour** (the tint it takes while hovered), **Look** (its glass: the ring's, Global or a named look; see
  Looks), **Show it when** (what it tests and how: see **Show only for some text** below),
  **Show it in**, **Where** and **Under**, then **Duplicate**, **Copy as text**, **Take out of the ring** (or **Put in the ring**),
  **Save to library**, **Move to library** (the library keeps one card per pill or ring: saving the same one again adds none)
  and **Delete pill** (a whole ring: Edit ring → **Save to library**); an action's card has its fields (**The bar says** sits in the action that asks for what you type; an Ask AI action's
  **Show in the chat panel**, **Search the web**, **Send the selected files**, **Don't ask** and **Follow up recent answers** sit side by side (an
  ai action has the second and third), and the files switch is off in a ring for when nothing is selected). A pill opens
  on its own card. A pill with no name shows just its icon, centred, on the ring and in the editor (screen readers,
  menus and dialogs call it by its first action, or **Pill**). Drag a card by its grip (or use its arrow keys and menu) to
  move it, also into or out of a lane; its trash removes it. The **Build with agent** bar sits under the canvas and
  changes the open pill. There is no "ask me to type first" switch: the bar opens when an action uses what you type
  (`{prompt}`, or an Ask AI action showing the chat panel with no question of its own), and the pill then asks for what you type. Where a pill sits is
  set on the Rings page (drag it; or **Take out of the ring** / **Put in the ring** on the pill's card). Hover or focus an
  action's card for its **Run** button (▶, beside the trash): it runs the pill up to and including that action, with the
  text you last copied as the selection; a pill that asks for what you type opens Rondell's prompt bar first, as its ring
  pill would (Enter runs, Escape cancels). An If, Jev or Input action on the way still checks, then takes the lane that
  leads to that action (its line says so when it would have gone the other way). AI, Jev, If, Text, Set a value and Read
  a file actions run for real (Input takes its first choice and doesn't ask for typing; Find files searches too, and
  Screenshot, Find on screen and Render element run as in a pill: the picture is taken and sent to TypeSafe, the box
  shows), everything that would paste, type, click, open, run, download, save or play is only described. Each card then shows
  how its action went (✓ and its time, a check's answer, ✗, or **Skipped** for an action the run didn't reach; the action it
  runs to says **Running** while it goes), the inspector opens on that action, and its **Last run** lists the picked
  action's lines (the pill's card: the whole run), with the result under the action it came from. **Copy as text** shares
  the pill, up to 128 KB (no id, spot, hotkey or uploaded icon; it names the models the pill uses, so a paste can
  match them). Details: [`pill-editor.md`](pill-editor.md).
- **Share a whole ring.** Right-click a ring in Settings' list and pick **Copy as text**. The text holds the ring, its
  sub rings, and its **Opens when** rules: what it opens on, in which programs, and where the pointer is (up to 128 KB).
  The review names what a pasted ring opens on, such as "Opens on links". A pill that only a key opens is left out, and so are keys,
  gestures, uploaded icons, where the ring appears on screen, a password in a link and a token by its name in a link, the words a pill writes out, a program's
  arguments or a Set value. **Paste…** takes a pill; for a ring, use **New ring**, open the **Paste** tab, paste the text and press **Add ring**. A pasted ring lands off, with no
  keys or gestures, until you turn on **Active**. Its sub rings land off too, and turning on **Active** on the ring
  turns them on.
- **Paste and import are reviewed.** A pasted pill, a pasted ring and an imported file get the same review as the agent's preview
  (for a ring, one line per kind of action with how many pills have it, and programs and hosts named):
  actions that run a program, send keys (Win, a chain or typed words show their keys; one shortcut is just "Sends keys"), click on the screen (Click), open a link that isn't a web address, send text to a website, send a screenshot
  to TypeSafe (Find on screen), write outside Documents (a script, the Startup folder, a full path), close windows (a
  Window action) or read or write a file (named, and a Save that opens what it saved says so) are listed in the confirm dialog (**Add anyway**). An open action whose URL carries `{clipboard}`, `{selection}`, `{result}` or `{prompt}`
  is listed as "Sends your clipboard to example.com" (the host; "a website" when the URL starts with a variable), a value the pill set by where it comes from. A program is
  listed with its arguments, what they carry, every host they go to and whether it can run code. A link shows where it really goes: a lookalike host in
  punycode, a browser's own scheme whole, one it makes as it runs by where it comes from. A pill's own text that it pastes or copies, every text it can come to,
  a setting it changes (Wi-Fi, the theme, the sound output), a note it adds and the clipboard sent to Jev are listed, and so are the
  programs a ring opens in instead of your other rings. What runs comes first. A long line keeps its two ends with **Show all**, and
  **+N more** opens what folded. A pasted text with half a character in it (a broken emoji) is refused: saving couldn't read it. An
  import also lists any provider whose key would now come from another environment variable, or none.

- **The settings file** (Rondell.settings.json): your settings, written only by Rondell (the Settings window, the chat panel's and notes
  panel's pins, tray → Start with Windows). If it is missing, Rondell uses the stock settings: a **Text selected**, a
  **Nothing selected**, a **File selected** and a **Programs** ring, with the rules that pick them. "Reset to defaults"
  brings them back. Every section the file lacks comes from the stock settings, and the file is read leniently (comments,
  trailing commas, `1`/`0` for true and false). A file that can't be read at all is never replaced: Rondell runs on the
  stock settings, the status pill says so, and Settings shows the error and **Try again** and saves nothing.
- **Providers**: `anthropic`, `google` (Gemini), `openai`, `local` (an OpenAI-compatible server on this PC, see **Local
  models**), `builtin` (a model Rondell runs itself, see **Built-in models**; no key), `antigravity` (see
  **Antigravity CLI**; no key), the cloud providers that speak
  OpenAI's Chat Completions (see **More providers**), and `typesafe` for Jev (see **Jev**). A key is an environment
  variable (`keySource: "env"`, looked up in the process environment, then the user's, then the system's; the Settings page lists only variables whose name contains KEY, TOKEN or SECRET) or a pasted key (`"paste"`, stored DPAPI-encrypted
  for your Windows user, so the file is useless on another account). Only a pasted key is kept in the file: **Remove**
  deletes it, and switching to Variable or Off drops it. Keys are never logged or sent
  anywhere except to their provider. For models, Rondell calls only the providers listed here (`typesafe` for Jev): a model whose provider is anything else is read as `anthropic` when the settings load, so no other provider's key goes to it. A variable key is read only if it is one
  Settings lists (the KEY / TOKEN / SECRET rule above); any other name gives "<name> not set".
- **Models**: named presets (the premade AI pills use `fast` and `strong`, which exist once a provider is added; until then an AI action says "Add an AI provider in Settings", and with presets present but the named one missing, "Model not found: …") with provider, model id, effort (every provider but the Antigravity CLI, whose model names hold one; for a local model
  Low turns its thinking off, and a new local model starts at Low) and (Claude) server-side fallback.
- **Local models** (`provider: "local"`): a model on an OpenAI-compatible server on this PC: Ollama
  (`http://127.0.0.1:11434/v1`, the default), LM Studio (`http://127.0.0.1:1234/v1`), llama.cpp's `llama-server` or
  anything else that speaks OpenAI's Chat Completions. Settings → Models → **Local** sets the address
  (`providers.local.baseUrl`) and, only if the server wants one, a key (**No key** by default). The address is only ever
  this PC: `localhost` is written as `127.0.0.1` (localhost tries `::1` first, which cost about 2 s per request), an
  address without a path gets `/v1`, and any other host falls back to the default. A request goes to the server directly, never through a proxy (a PAC file could pick one). At Ollama's port (11434) a request goes
  only when the program listening there is `ollama.exe`, else it fails with "Another program, not Ollama, listens at
  127.0.0.1:11434" (Ollama in WSL or Docker is listened for by another program: give it another port). An import that changes the address says so
  in its review ("Local: server at …"); no environment variable is guessed for its key. The model list (**Test**, the
  add-model dialog) is `GET <address>/models`, asked by Rondell; every model the server lists is shown. Requests are the OpenAI ones at the server's address: `ai` actions,
  Quick Search streaming (the reasoning shows as "Thinking…"; no web search, as for OpenAI) and follow-ups.
  Low effort sends `reasoning_effort: "none"` (Ollama) and `chat_template_kwargs: {enable_thinking: false}` (llama.cpp)
  for Qwen and other hybrid thinking models. A server that isn't running says so at once ("Local model: Server isn't
  running at 127.0.0.1:11434"), and Quick Search waits up to its 10 minutes for the first byte (a server may load the
  model first). Files go to the local server without a question first: a model that runs on this PC keeps them here, but
  one of Ollama's cloud models (its name ends in `cloud`) sends them on to Ollama. It takes images and text files.
- **More providers**: cloud providers that speak OpenAI's Chat Completions
  (`POST {base}/chat/completions`, `Authorization: Bearer <key>`, streamed), each with a key in `providers.<id>` like
  the others (off by default) and its fixed https address: `deepseek`, `mistral`, `xai` (Grok), `groq`, `moonshot` (Kimi), `minimax`, `zai` (Z.ai, GLM), `together` (Together
  AI), `fireworks`, `huggingface` (Hugging Face's inference providers, `HF_TOKEN`), `vercel` (Vercel AI Gateway) and
  `nvidia` (NVIDIA NIM). Settings → Models shows the ones switched on as rows; the rest fold under **More providers**,
  which opens them, and the add-model dialog offers only the ones that are on. **Variable** picks the name each
  provider's own tools read (`MISTRAL_API_KEY`, `ZHIPU_API_KEY`, `AI_GATEWAY_API_KEY`, …). Their model list comes through Rondell, and the key stays in Rondell. Hugging
  Face's list is public, so its key is checked first and Test means it; NVIDIA's isn't checked
  by Test. A request carries only the model, the messages, `stream` (with `stream_options.include_usage` where the
  provider takes it), `response_format` for a JSON action and `reasoning_effort` for an OpenAI reasoning model's own name,
  plus `reasoning_split` for MiniMax (its M2 models' thinking stays out of the text); no output limit is sent (Claude's request sets `max_tokens` 16000; these Chat Completions providers send none). They read text files and images only (a PDF, audio or video is left out and the answer says so), and
  answer without web search. Being in the cloud, their files are asked about like OpenAI's. A pill's logo follows the model's name after its last `/` (`anthropic/claude-…` on `vercel` is Claude's,
  with Claude's colour), else the provider's logo.
- **Antigravity CLI** (`provider: "antigravity"`): Google's own program for the terminal, if you have it and are signed in
  to it. Rondell starts it without a window when a pill, a chat or the pill builder uses it, and it ends five minutes after
  its last use, and with Rondell. It needs no key. Rondell looks for it in `%LOCALAPPDATA%\agy\bin`, then in the folders of
  `PATH`. Settings → Models shows its row once it's found: **Signed in** or **Not signed in**. To sign in, run `agy` in a
  terminal. **Not found** shows only while models of it are saved. **Add model** lists the models the program offers; their
  names hold the effort.
  What you send goes to Google through your own sign-in of that program, so Rondell asks before it sends files, as for the
  other cloud providers. Rondell never sees that sign-in. The program keeps a copy of your questions, files and answers on
  your PC. Rondell gives it a folder of its own for that, so your own chats there stay as they are, and your settings and
  hooks of that program don't count here. Rondell deletes everything in that folder but a random installation id when it
  ends the program: five minutes after the last answer, or when you close Rondell. Anything left after that, for example
  after a crash, goes at Rondell's next start.
  It takes images, PDFs and text files, and can search the web when the pill allows it (**Search the web**). It has no other
  tools: it can't open your files or run anything. It makes no pictures, sound or video.
- **Built-in models** (`provider: "builtin"`, `model` = a catalog id such as `qwen3.5-2b`): small open models Rondell
  runs itself, with no Ollama or other server, through llama.cpp's `llama-server.exe` (the Vulkan build: it uses a GPU
  through Vulkan, else the best CPU code for the processor). Nothing is bundled: Settings → Models → **Built-in models**
  lists the catalog's models, each once with its size and licence and what else it does as badges (**Used for Find
  files** on the embedding model, which finds files by meaning, and on the 2B and 4B, which translate a search into your
  languages; **Used for rules** on the embedding model, which tells what a selection is for **the selection is …**, see
  **Rules**; **Used for chat titles** on the small model; each job also works without it) (**File search**'s reranker isn't listed: it downloads with the
  embedding model while file search is on, whose row then counts both), marks the one **Recommended** for this PC (the
  4B with a GPU of 6 GB or more, or 16 GB of memory and AVX2; else the 2B; the 0.8B is the **Minimal** choice, never recommended), and **Download** fetches the model and its vision file and, the first time, the
  runtime (~32 MB) into `%LOCALAPPDATA%\Rondell`. A download shows its progress and **Cancel**; a cancelled or broken one
  resumes where it stopped (**Resume**, HTTP Range into `<file>.part`), and nothing gets its name before its sha256
  matches the catalog. What a feature that's on needs, Rondell downloads by itself, with the same progress and
  **Cancel**: for file search the embedding model, the reranker and the runtime (~0.6 GB), for a rule **the selection is
  …** and for **Follow up recent answers** the embedding model and the runtime (~170 MB). Without internet it waits and
  goes on later; one that would leave less than 200 MB free on the disk doesn't start; after **Cancel** it doesn't start again until you click **Download** or turn that feature on anew, and a model
  you switched off is never fetched. Downloads follow the system's proxy and up to 5 redirects (Hugging Face and GitHub
  hand over to their CDNs), https only, and carry no key. A downloaded model has a switch: off, Rondell never loads or uses it
  (the embedding model's takes the reranker with it) and its files stay, so on again needs no download;
  File search and **Follow up recent answers** offer **Turn on** for one that's off. Only while it's off does
  **Delete** show, which asks first and deletes its files (only in this PC's folder; the embedding model's takes the
  reranker with it); a download turns it on. **Recommended**'s tooltip names this PC's memory and GPU. Settings → System → Built-in models has the **Models folder**
  row, which sets where the files are (a full path, also a network share; empty = `%LOCALAPPDATA%\Rondell\models`); the **Runtime** row says what runs and has **Licenses**. A
  file there whose size and sha256 match the catalog counts as downloaded, whoever put it there, so IT can copy the
  files (under their catalog names, plus the runtime's zip for a PC without internet) into a shared folder and
  point Settings at it. **That folder must be write-protected for users**: Rondell hashes a file there once per session
  before it first loads it (only this PC's folder keeps its checks in models.verified.json); from a network folder
  it loads a model only as a copy in this PC's folder, hashed as it's copied (so the first load copies the file; those
  copies are removed from this PC's folder, with the folder set back to empty and **Delete**), copies
  the runtime's zip into its own folder before it checks and unpacks it, and never removes files from it. An imported
  settings file never changes the models folder. The runtime's files are checked against what was unpacked once a
  session before a model starts; a changed, added or missing file gets the runtime installed again from its pinned
  zip, never run. A check that can't read a file
  says why under the model and isn't retried on its own until the file changes (Download tries again). Once a model is
  downloaded and on, the add-model dialog offers it under **Built-in** (at effort Low, like Local).
  - **The server**: started on a model's first use and loaded while the status pill says "Loading model..." (then the
    pill's name until the answer is in; Quick Search: "Loading model…" in the page). It listens only on this PC, with a new
    random key each start, no window and no web UI, and it ends when Rondell does. It gets no API keys or other secrets.
    One server runs the chat models: a request for another model replaces it once nothing uses it. The embedding model, file
    search's indexing and its reranker run in servers of their own, so a search never waits behind a batch. After 10 minutes
    without a request a server stops (the embedding model's after 60; the reranker's after 3). **Free memory** (Settings →
    System → Built-in models) changes the first two: **Sooner** 2 and 10 minutes, **Normal** (the default) 10 and 60,
    **Later** 30 minutes and 3 hours. If a server crashes, the next request starts it again. `rondell.log` records starts,
    stops and exits, never a prompt. Built-in models think off at Low effort and never ask before files are sent.
  - **The catalog**: Qwen3.5 4B, 2B and 0.8B (Apache-2.0) with their vision files, multilingual-e5-small (MIT) for
    embeddings and bge-reranker-v2-m3 (Apache-2.0) for file search's reranking, all on llama.cpp `b12008`, and the model
    Voice input uses.
- **Pill icons** (`icon` on a pill): `"auto"` (the default) shows the first AI action's model logo (Claude,
  Gemini, OpenAI, by the name after its last `/`; a local model: `server`; a built-in model: `box`; a model of the Antigravity CLI: `terminal`; another model of a
  provider under **More providers**: that provider's logo; another model: a chat bubble), else the icon of its first
  action that has one (media: play, skip back / forward, volume; open → globe, run → the program's own icon, keys, append, copy, paste, notify,
  history, last answer, find files → page-search, open a ring → color-wheel (the ring icon, also on the Open a ring action, the Rings page and library rings), show bookmarks → bookmark, clipboard history → paste-clipboard, screenshot → frame-simple, render
  element → square-dashed, note → notes; a Jev action: the TypeSafe logo, or its model's icon when the action has a model), else none.
  `""` = none; `"claude"` / `"gemini"` / `"openai"` or a provider id under **More providers** (`"mistral"`, …); an
  Iconoir name (`"play"`); `"lucide:<name>"`, `"tabler:<name>"` or `"brand:<slug>"` from the other libraries; or `"file:<name>.png"` from `Icons\`. `iconOnly: true` draws a round, icon-only pill.
- **Show only for some text** (`showIf` on a pill): `{test: "link" | "email" | "number"}`,
  `{test: "contains" | "not-contains", values}`, `{test: "regex", pattern}`, `{test: "longer" | "shorter", n}` or
  `{test: "above" | "below" | "equals", n}` on the selected text; a pill that fails it (or with nothing selected) is
  left out of the ring. With a `source` it tests something else, as an `if` action does: `"clipboard"` (the same tests),
  `"title"` (the window in front's title), `"panel"` (`open` / `closed`), `"app"` (`is` / `is-not` one of `apps`),
  `"site"` (`is` / `is-not` one of `sites`: `youtube.com` also covers `m.youtube.com`) or `"time"` (`weekday` `days`, `between` `from` and `to`); it's judged as the ring opens, so there's no file test. `apps` on a pill (**Show it in** in its editor) does the same for programs: the ring shows it only in those apps; `at` and
  `under` (**Where**, **Under**) for where the mouse is and what it's over, as a rule's. Its own hotkey and the ring's
  tap still run it.
- **File search** (`files`, Settings → File search; off by default, `on: false`): Rondell indexes your files so a pill
  can find one by what you ask for (the **Find files** pill, the `files` action: the Add pill tab's *Find files* (a
  Basic), or the card's **Add pill** while file search is on, which puts it in the ring for nothing selected; its
  results show under the prompt bar). On, it walks the **Folders** (`roots`: full paths on this PC's drives, never a
  network share or mapped network drive (dropped, and file search turns off if only those were set), added with the
  folder picker; none = your home folder, a row of its own, and the first folder you add keeps it until
  you remove it) in seconds, so names and paths are searchable at once, then reads each file's text (text and code, web
  pages, RTF, mail, Word / Excel / PowerPoint, OpenDocument and EPUB files, PDFs through Windows' own PDF filter in a
  helper process; up to 1 MB of characters for prose, 256 KB for the rest), so a word deep in a document finds it, and a
  document's meaning is searched in pieces of about 1,000 characters and, once the built-in embedding model is
  downloaded (with the reranker that orders the Find files list and their runtime: one download, ~0.6 GB, which starts
  by itself when file search is turned on, shows on the card with its progress and **Cancel**, and stops when file
  search is turned off), embeds them for search by meaning, newest first.
  Then Windows' own text recognition (OCR, in the same helper process) reads the text in pictures and scanned PDFs, so
  a screenshot is found by its words: png, jpg, bmp, gif, tif, webp and heic files of 30 KB or more and at least 200
  pixels on the short side and 500 on the long one, never in folders named textures, sprites, icons, materials or ui or
  in Unity, Unreal or Godot projects, and the first 3 pages of a PDF with almost no text of its own; screenshots first,
  then Pictures, Desktop, Downloads, Documents and the rest, newest first, each once, in the first of **Your languages**
  Windows has an OCR language for (else Windows' own; with none installed nothing is read until one is). A picture
  that's only in the cloud (freed up by OneDrive), offline or on a network share is never fetched for it. It runs only
  after everything else is read and embedded: one picture every half second while you work, back to back while you're
  away, never on battery (unless **On battery** is Full speed), short of memory, paused or stopped by a game or
  full-screen app.
  It skips what nobody searches (AppData, program and system folders, caches, `node_modules`, build output and Python
  virtual environments only where a project file or a `pyvenv.cfg` marks them (a `build`, `out` or `env` folder of your
  own is searched), Unity's caches, hidden files, links), plus
  **Skip** (`exclude`: a full path, or a name or pattern like `*.iso`). **Preview** (`preview`, on; shown while file search is on) opens Find files with a panel
  beside the list that shows the picked file; F1 or the eye button on the picked row shows or hides it. Reading and
  embedding run at idle priority, side
  by side, on the graphics card when it passes a short self-test (integrated graphics too), else on the CPU, and never
  stop for long: while you use the keyboard or mouse (the last minute), while other programs keep the CPU busy and on
  battery (reading only) they go on slowly, one file and one small batch at a time; while you're away, as fast as the PC
  allows (every physical core but one); only a game, a full-screen app or Battery Saver stops them. **On battery**
  ( the card's last row) picks what happens on battery: **Pause** (nothing is read until the PC is
  plugged in), **Light** (the default: reading only, slowly, as above) or **Full speed** (as when plugged in); Battery
  Saver and full-screen apps still stop it. After the first
  pass, watchers keep it current and each start compares sizes and times. The card shows how far it is ("12,340 of
  50,000 files · paused for a full-screen app"), **Pause** / **Resume** while there's work left or it's paused (also the
  tray's **Pause file search**; until Rondell restarts) and **Delete index** (turns it off and deletes
  `%LOCALAPPDATA%\Rondell\index\files.db`, which holds the first 500 characters of each file it read, the words of the
  rest, a document's text in pieces, and `opened.db` beside it, which files you opened from the Find files bar; your
  files stay; it stays on the card while file search is off, as long as there's an index). Without the embedding model,
  names and text count as done and the card offers the download; if embedding keeps failing, the card says why and
  Rondell tries again less and less often. Nothing about your files goes to the log. How it works: [`file-index.md`](file-index.md).
- **Your languages** (`languages`, Settings → System): the languages that count as ordinary text for a ring's **the
  selection is …** (text in any other is "in another language"), and, two or more of them, the languages a **Find
  files** search is also translated into (see [`file-index.md`](file-index.md)). ISO 639-1 codes, picked
  from the 21 Rondell tells apart (English, Czech, Danish, Dutch, Estonian, Finnish, French, German, Icelandic,
  Italian, Latvian, Lithuanian, Norwegian Bokmål and Nynorsk, Polish, Portuguese, Romanian, Russian, Spanish, Swedish,
  Ukrainian); none (the default) = Windows' display languages, whichever they are (a Windows language outside the 21, say Japanese, is named and kept too), else English. The button
  names them ("German, English · Windows"); its list shows the ones in use first, checked, a pick starts from them,
  **Same as Windows** clears it.
- **Excluded apps** (`excludedApps`, Settings → System; none by default): while one of these programs is in front,
  Rondell stays out of its way: every hotkey (the global ones, rings' and pills') goes to the program untouched, as if
  Rondell weren't running, so a game gets its keys, and mouse gestures do nothing there. Exe names, compared without
  case, picked from the open and installed apps or with **Browse…** (an .exe).
- **Step aside in full screen** (`fullScreenAside`, Settings → System; on by default): while a game, video or slideshow
  fills the screen, Rondell acts as for an excluded app: hotkeys reach the program untouched, gestures do nothing and no
  ring opens; Esc goes to it even while an action runs. Full screen means the window in front covers its whole monitor
  and has no title bar, or Windows reports it as a full-screen game or presentation. Rondell's own windows and the
  desktop never count.
- **Appearance** (`appearance`, Settings → System; System by default): the colour of Settings. **System** follows Windows' app colour mode, or pick **Light** or **Dark**. The ring, prompt bar and panels stay dark.
- **Messages stay** (`noticeMs`, Settings → System; Normal by default): how long the status pill shows a short message
  ("No text selected", "Done"): **Short** 0.8 s, **Normal** 1.1 s or **Long** 3 s. An error or warning stays its own
  time (1.5 to 4 seconds) or this time, whichever is longer.
- **Theme** (`theme`, Settings → Theme): the glass of the ring's pills, the prompt bar and the chat panel (the
  Settings window is always Acrylic; inside it only the Theme page's preview and the Rings page's ring, in the ring's
  look, show the theme). **Clear** (the default: the desktop blurred under a light black tint, 20 %, nothing else; the light chat panel is 80 % white),
  **Acrylic** (the desktop blurred under a darker, warm tint, a little more saturated), **Liquid glass** (clearer and more saturated, with a rim light, a sheen and a soft
  shadow) or **Flat** (an opaque surface with a shadow), each with its own values: the panel and pill tint (Flat:
  lightness), blur (30 px, the system's own, up to 60), saturation and border (not Clear), and Liquid glass's rim light, highlight and
  shadow (pills: the ring and the status pill; panels: the prompt bar, Find files and the chat panel). The **Pills**
  section holds the pills' own tint (Flat: lightness) and **Same as panels** (`pillsInherit`, off by default, per theme):
  on, the pills take the panels' tint strength above instead. Its **Colour** (`theme.pillColor`, one for all four themes)
  tints every pill in a colour of your own instead of the theme's (**Theme**, the default; Flat keeps the colour's hue at
  the pills' lightness), whatever the switch says; **Hover colour** (`theme.hoverColor`) is every pill's hover tint instead
  of its AI's colour (**Model**, the default), unless the pill sets its own. A named look keeps its own pair. Changes apply
  as you drag, to what's on screen too; **Reset** puts the theme's values back. Liquid glass's Bend and Bend width are kept but not drawn: the app can't bend the desktop yet.
- **Follow RustyFiles** (`rustyfilesLook`, Settings → Theme; on by default): only in the copy from the store of the file
  manager RustyFiles. Rondell takes its light, dark or black theme, colours, accent, font, text size and glass, and
  changes with it at once. Theme's own values, **Appearance** and the chat panel's light or dark can't be changed
  meanwhile; a ring or pill with a look of its own keeps that look's glass, over RustyFiles' window colour. Off:
  Rondell's own look.
- **Looks** (`looks`, Settings → Theme → **Look**): **Global** is the theme above; **New look…** (the list's footer)
  copies the look shown as a named look (`{id, name, theme}`, "Look 2" and on, renamed in its **Name** row), and
  everything under Look then edits it; **Used by** counts the rings and pills that wear it; **Delete look** puts them
  back on Global or their ring's look. A ring picks one in **Edit ring → Look** (`lookId`; Global unless picked; its
  footer **Edit looks…** opens Theme on it), a pill in its own **Look** row (**Ring’s**, the default, Global or a
  look). A pill wears its own look, else its ring's, else Global; a prompt bar a pill opens wears the pill's,
  and so does its status pill while it shows that pill's messages (another message puts it on Global). The chat
  panel, notes and a Find files list an action opens always wear Global. A shared pill or ring naming a look this PC doesn't have wears its
  ring's or Global.
- **Pill colors**: a hovered pill takes a translucent tint (30 %, with a same-hue hairline) of the color of the AI it
  calls, `pillColors` `claude` (`#d97757`), `gemini` (`#4285f4`), `local` (`#9bd8a9`, a local or built-in model),
  `openai` and `jev` (white: frosted grey glass), `none` (no AI: the primary `#eeeae3`), in the settings file
  (`pillColors`; not shown in Settings: each pill sets its own). A pill's own `color` (`#rrggbb`, its Hover colour row in
  Rings) overrides it; without one it's Auto: the Hover colour of the theme the pill wears (Settings → Theme), else its
  AI's.
- **Rings**: any number of named rings (`id`, `name`). Each has up to 10 pills (a Hexagon 36, a Square 48) and a **tap** pill. A pill's `slot`
  (top, top-right, right, bottom-right, bottom, bottom-left, left, top-left, ninth, tenth, then 11 to 48; `""` = tap-only) is its rank:
  the ring shows its pills clockwise from the top in that order, laid out by their count, so a
  pill that doesn't show (its apps, `showIf`) leaves no gap; adding or moving one in Settings gives the k-th pill the
  k-th name. The tap pill: `"ring"` (the ring
  stays open for clicking) or the id of one of its pills to run. The stock rings are **Text selected** (Search, Translate, Change case, Clean up, Note, and AI, which opens the ring
  **AI**: Spelling, Improve, Ask, Reply), **File selected** (Copy path, Copy name, Rename, To JPG, Note, Summarize, Ask),
  **Nothing selected** and **Programs**, each with `"ring"`.
- **Rules**: an ordered list; on every press Rondell copies the selection, and the first rule that matches picks the ring
  (no match: nothing happens). `when` is `"any"` (anything selected, or nothing: **Anything**), `"nothing"` (nothing selected), `"text"` (any selected text), `"files"` (files
  are copied, e.g. in Explorer; with `types`, a list of extensions such as `["pdf", "docx"]`, only when every copied
  file is one of them, any case, so a folder or another type falls through to the next rule: **pdf, docx files are
  selected** in Settings, typed as chips on the condition's row; none = any file), `"contains"` (the text contains any
  of `values`, case-insensitive in any script), `"regex"` (the text matches `pattern`, a PCRE regex with AutoHotkey's
  option prefix such as `i)`; a pattern that doesn't compile never matches), `"kind"` (**the selection is …**: `kind` is
  `url` a link, `email`, `phone`, `address` a street address, `date` a date or time, `math`, `code`, `foreign` in
  another language, `prose` ordinary text; see below) or `"jev"` (Jev answers yes to `question` about the selected text;
  the ring then opens after Jev answers; with `model`, a built-in or local model's preset, that model answers instead:
  **Qwen3.5 2B says yes to …**, see **Jev**). Copied files also count as text (their paths), so an earlier "any text"
  rule catches them. A rule's `apps` (**App**, missing = Any app) limits it to those programs; a ring's `notApps` (**Not in**, in the
  trigger's pane; missing = none) skips its rules while one of those programs is in front, so the next rule is checked,
  and its own keys and gesture do nothing there (the keys reach the app). Both are exe names, compared without case.
  A ring's `shared: false` (**Shared keys** off, in the trigger's pane; missing = on) skips its rules for the global
  keys and gesture, so the next rule is checked; only its own keys and gesture open it. A ring's own keys and gesture
  open it only where one of its own rules matches (Shared keys aside); a ring without rules opens anywhere.
  A rule's `at` (**Cursor at**, missing = Anywhere) limits it to where the mouse is as the press begins: a screen corner
  (`{area: "corner", corner: "top-left"}`…), an edge (`{area: "edge", edge: "top"}`…; a corner counts for both its
  edges), one monitor (`{area: "monitor", monitor: "\\.\DISPLAY2"}`) or a **Drawn area** (`{area: "region", monitor,
  rect: [x0, y0, x1, y1]}`, fractions of that monitor: **Draw** covers the screen, drag a rectangle, let go to keep it,
  Escape cancels); its `under` (**Cursor over**, missing = Anything) to what the mouse is over: `{what: "taskbar" | "desktop" |
  "titlebar"}` or an app's window (`{what: "app", apps}`). A monitor that isn't connected never matches.
  - **The selection is …** is worked out on this PC, with no key and no network:
    pattern rules first (links, email addresses, phone numbers, dates, code, math; a bare host
    is a link only with a path or a known domain ending, not "report.pdf" or "John.Smith", and a phone number needs a +,
    a leading 0, a dash or brackets or a word like "Tel", not "1234567"), then the built-in embedding model
    (Multilingual E5 small, Settings → Models → **Built-in models** → **Rules**) compares the selection with about 90 built-in examples, and for ordinary text
    against another language, [lingua](https://github.com/pemistahl/lingua-rs) (21 European languages, built in) decides by **your languages** (Settings → System → **Your languages**; none = Windows' display languages; Bokmål and Nynorsk count as one; text
    without letters is never "another language", nor is text lingua can't place unless it's mostly in a script none of
    the 21 use or has 20 letters or more, so "OK" and "5 kg" stay ordinary; with one of your languages outside the 21,
    only a language lingua names counts as another). All the rules of one press share one guess. A ring never waits for
    the embedding model to start: while it's loaded (60 minutes after its last use) a press waits at most 300 ms for it
    (~10 ms on a CPU); when it isn't, the pattern rules and lingua answer at once (addresses then go unrecognised) and the
    model starts in the background for the next press. Rondell downloads the model by itself once such a
    rule is on; until it's here, the rules and lingua are all there is, and the condition's row in Settings says so.
    Any rule can also carry `apps` (exe names, e.g. `["notepad.exe"]`;
    **Any app** / **notepad** on its **App** row in Settings, picked from the apps open now or typed): it then matches only
    while the hotkey is pressed in one of those programs, so a ring can be just for one program. Several rules can point at
    the same ring; a rule whose ring doesn't exist is skipped. Any other `when` never matches; Settings keeps it as
    written and shows it as "Unknown condition". In Settings each ring shows its rules as **Opens when**, and the ring
    tabs are in the order of each ring's first rule (the order they are checked in). Settings never reorders the rules on its own: when another ring's
    rule sits between a ring's rules, the trigger's pane shows it in place (a click opens that ring); **Order** Earlier / Later moves a
    ring's rules as a block, and a new ring's rule goes before the first "anything" / "any text" / "nothing" rule. When an app copies
    slowly, the nothing-selected ring opens first and swaps to the text's ring once the text arrives (also after a quick
    tap left it open, or when a pill was picked before the text came); when that is the same ring (always for a ring's
    own hotkey), it stays where it is and shows the pills for the text.
- **Copying**: a press sends Ctrl+C (in terminals, where Ctrl+C would interrupt the running program, Ctrl+Insert in
  conhost, Windows Terminal, mintty, ConEmu and PuTTY, Ctrl+Shift+C in WezTerm and Alacritty) and watches the clipboard's sequence number, so the clipboard is never cleared; it is
  put back only when the copy changed it. A whole line that VS Code or Visual Studio copies from an empty selection
  counts as nothing selected. The copying app still adds what it copied to Windows' clipboard history (Win+V): that
  write is the app's, not Rondell's. **Pasting** a result (the `paste` action) goes to the window the selection came from
  with Ctrl+V and puts your clipboard back afterwards (with **Keep result on clipboard** on, `keepPasted`, Settings →
  System, the result stays on the clipboard instead). A terminal gets Shift+Insert (WezTerm, Alacritty: Ctrl+Shift+V),
  without trailing line breaks, and a result of several lines is only copied, since the terminal would run each line.
  Tabby, Hyper, Warp, Wave and other terminals running a Windows pseudoconsole get Ctrl+V under the same rule.
  VS Code and JetBrains IDEs hold terminals too and Rondell can't tell which part has the focus: a result pasted there
  loses its own trailing line breaks (the selection's are kept) and gets Ctrl+V. A failed model action leaves your
  clipboard as it was.
- **Hotkeys**: written in AutoHotkey's key notation (`!0`, `^F8`, `XButton1`), caught by
  Rondell's own keyboard and mouse hooks (a mouse program that sends a hotkey works too). Holding one opens the ring, a tap
  runs the tap pill, the wheel while holding changes the default player's volume by `media.volumeStep` % per notch,
  with a tick each notch (see **Music player**). Two spellings of the same key and modifiers count as one hotkey. Custom
  combinations (`XButton1 & a`) and key-up hotkeys (`F8 up`) can't be held like a trigger and are refused ("Invalid
  hotkey", shown when the list of bad ones changes). The hotkeys are rebuilt on every save. A pill runs on its own
  worker thread, so the hotkey works again while a slow pill waits for its model.
- **Hold time** (`holdMs`, Settings → Shortcuts → Global; 300 ms by default): a press of a ring's hotkey shorter than
  this is a tap, a longer one a hold. 250 to 1000 ms in steps of 50: not shorter, since an ordinary key tap lasts 100 to
  200 ms and would count as a hold (the ring near a screen edge would move the mouse).
- **Copy wait** (`copyWaitMs`, Settings → Shortcuts → Global; 0 ms by default, up to 1000 in steps of 100): extra time
  for slow apps (browsers, Electron apps) to copy the selection. A ring press opens the nothing-selected ring after 50 ms
  and lets text that lands within 200 ms more take over; a pill's own hotkey or gesture waits 250 ms once. Copy wait
  is added to both. With nothing selected, a pill picked in that ring or started by its own hotkey starts up to that
  much later, and the same hotkey pressed again before then is ignored.
- **Music player** (`media.player`, Settings → Media → **Default player**): where the wheel's volume and every `media`
  action that doesn't pick its own go (an action's **Player**, `player` on the action, takes the same values; none = the
  default), through Windows only (no player's own API). `"now-playing"` (the default): the app Windows' media controls
  show as playing; its sound is found by its app id (a Store app's own id, else the exe's path, name or stem: `Chrome`
  is chrome.exe), else the loudest sound playing. `"system"`: the Windows volume (the default output). An exe file name
  (`"spotify.exe"`, `"chrome.exe"`; any case, Store or desktop copy): every audio session of that
  exe, or of a child of it (browsers play from a child process), on every active output, all set to one level. A player
  with no sound changes nothing and the status pill says "Spotify isn't playing" ("Nothing is playing" for now
  playing; "Volume · no audio device" with no sound output); it never falls back to another target. Play / pause and
  tracks go to the player's media session, else (an exe) to its window, else as media keys. Now playing and the Windows
  volume always send the key (a paused player Windows has no media controls for resumes on it) and say "Nothing is
  playing" when Windows knows of no player; an exe with no window and no sound gets no key and says it isn't playing. Settings' picker lists Now playing, Windows volume, the apps with sound right
  now (each with its program's own icon; the picked app keeps its icon while it's quiet, taken from a running copy of
  it, else its App Paths entry) and **Browse…** (an action's picker lists **Default player** first) for an .exe (a Store
  app's folder can't be browsed: pick it while it plays). Each volume
  change (the wheel, a volume up / down / mute action) shows the volume overlay beside the cursor in **Volume look**
  (`media.volumeLook`, Settings → Media): `"card"` (the default), the song card (its art, title and artist) with the
  level as its line, and after play / pause, next or previous how far the song has played on that line (none when the
  player gives no position); with nothing playing it shows the round. `"round"`, a glass circle with the level as a near-white ring around
  the speaker and the number, and the player's own icon in a small circle on its left; or `"bar"`, a glass capsule
  filling from the bottom, the number on top and the player's icon at the bottom. The Windows volume has no player icon
  (the bar shows a speaker instead). Muted: the ring turns grey, the bar empties and shows a crossed-out speaker. It
  fades **Overlay time** after the last change (`media.overlayMs`, Settings → Media; 0.9 s by default, 0.5 to 5 seconds
  in tenths; the song with it and the brightness wheel's overlay too) and lets clicks through. With **Show song** on (`media.showSong`, the default) the
  song the player's media session has, playing or paused, shows with it in **Song look** (`media.songLook`, for Round and Bar): `"pill"`
  (the default), its art, title, artist and how far it has played in a glass pill beside the volume; `"card"`, one glass
  card in the volume's place, with the level as its line; `"tray"`, a tall glass tray with large art sliding out beside
  it. Without art the player's own icon stands in; muted, the played line turns grey. Nothing playing and the Windows
  volume show the volume alone. A play / pause, next or previous action shows only the song, at once, and fills in the
  new title and art as the player sends them; with no song to show the status pill says what was pressed. After play /
  pause the card shows a play or pause sign over the art once the player has done it; the keyboard's Play / Pause key
  shows the same card (not in an excluded app; play or pause from the player's own window shows nothing). Each volume change is logged with its target (never the song). Each wheel
  notch and volume up / down action plays **Volume sound** (`media.volumeSound` `{sound, volume}`, Settings → Media: Off
  or one of the ring sounds, **Tick** at 50 % by default); a notch while it plays cuts it off and starts it again, so a
  fast scroll never piles up. The Media page shows the volume's keys as chips, "Hold [Ctrl + Space] + scroll" (the first
  global hotkey; a click goes to Shortcuts).
- **Brightness wheel**: hold the same hotkey and **Brightness**'s key (`media.brightnessWheel`, Settings → Media:
  **Off** by default, **Shift**, **Ctrl** or **Alt**) and scroll: the screen under the mouse gets brighter or darker by
  **Brightness step** (`media.brightnessStep`, 1-10 %, 5 by default) a notch, shown in the volume overlay's look with a
  sun. An external monitor needs DDC/CI (most do; some have it off in their own menu), a laptop's own panel goes
  through Windows; a screen with neither says "Brightness · this screen can't change it".
- **Dial pills**: a pill set to **Runs on: Scroll** (its settings in the pill editor; `dial: {notch}`) is turned, not
  clicked: scroll over it in the ring and its actions run with `{scroll}`, the notches turned × **Per notch** (up +, down
  −), while the ring stays open. It fills to the level its last action gives (a volume action's or Brightness's) and shows
  the number (a round, icon-only one fills from the bottom); it reads that level as the ring opens. A turn that can't act
  (the player isn't playing, the screen can't change its brightness) says why on the status pill. The pointer hides
  while you turn it and comes back when the mouse moves. Ready-made: **Volume dial** (Change volume by `{scroll}`, the
  Windows volume) and **Brightness** (the screen under the mouse up by `{scroll}`).
- **Pill shortcuts** (`hotkey` and `gesture` on a pill, **Shortcut** in its panel): run that pill on the current
  selection without the ring (Rondell copies it like a ring press); a prompt pill opens its prompt bar. A ring has its
  own `hotkeys` (any number) and `gesture`. A key or gesture another ring, the global ring or a pill already has is
  marked in Settings by a warning sign beside it, its message on hover ("Text ring uses this", "Improve uses this",
  "Global uses this"; a gesture counts as taken when a
  stroke could match both, tested at the larger of the two margins) but not refused; Rondell skips the later owner's key.
  A copied ring or pill (Duplicate, Copy as text, Paste) gets none ([`hotkeys-and-gestures.md`](hotkeys-and-gestures.md)).
- **Abbreviations and snippets** (`abbrev` on a pill, **+ Abbreviation** beside its key): typing the abbreviation
  anywhere (`;addr`, 2–32 characters, no spaces, case counts) erases it and runs the action; one that starts with a
  letter or digit counts only at the start of a word (`sig` doesn't fire inside "design"; Chinese, Japanese and Thai
  ones count anywhere). The **Snippet** card on the
  Ready-made shelf is an action with one Paste text step: give it the abbreviation and the text, and typing the one
  puts the other in its place. Settings shows when two actions share an abbreviation or one starts with another's
  (the longer never runs). Rondell keeps what you type only while an action has an abbreviation, only in memory and
  only one character more than the longest one; a click, a key that types nothing or another window clears it. Nothing
  happens in a password field, an app running as administrator, a remote desktop or virtual machine window, an
  excluded app or a full-screen app, while an input method (Japanese, Chinese, Korean) is composing, or when you click
  before it's erased. Keys you type right after it wait and follow the action's text (1.5 seconds at most). Characters
  typed with a dead key (´ then e) aren't seen.
- **Sending files**: a pill whose `ai` action has **Send the selected files** on sends the files copied in
  Explorer (folders aren't sent, only the files selected with them). When it would send them without a prompt bar
  showing them (a ring pill that doesn't open the bar, a tap pill, a pill hotkey, a Jev check's pill end), the status
  pill first asks "Send 3 files to Anthropic?" (every provider its file actions use, lanes included) with **Cancel** /
  **Send**, and nothing runs until you click **Send**. Cancel, a click anywhere else, or 10 seconds without an answer
  ends the pill quietly. The status pill takes the click without taking the focus, so a paste or keys action after it
  still goes to your window (there are no Enter / Escape keys for it for the same reason). A prompt bar never asks: its
  chips show what goes, and you press Enter. An action's Run in Settings never asks, and neither will models that run on this computer (the `local` and `builtin` providers). **Don't ask** next to the files switch (the pill's
  `dontAskFiles: true`; missing = ask) turns the question off for that pill. A pasted or shared
  pill never brings it along.
- **Export… / Import…** (Settings → Backup): the Windows Save / Open dialogs. The file has the settings' shape without
  API keys (pasted keys are emptied); an import is checked like the settings file (but keeps its own rings, see **Ready-made rings after an update**), shows the review above,
  asks first (saying what it replaces), keeps the keys saved here and saves. What the file leaves out stays as it is: a
  file with only `hotkeys` keeps the rings, models and services.
- **Import chats…** (Settings → Backup → Chats): your conversations from ChatGPT (Settings → Data controls → Export
  data: the ZIP, or its conversations.json), Claude (Settings → Privacy → Export data: the ZIP or
  conversations.json) and Gemini (Google Takeout → My Activity → Gemini Apps: the ZIP, MyActivity.json or
  MyActivity.html) go into the answer history, read on this PC (nothing is sent anywhere): each chat is an answer page
  (its first question and answer, the rest as its follow-ups) listed in History with its date, the source's title (else
  the small model's, as for any answer) and "ChatGPT · <model>" (or Claude, Gemini), and opens and continues like
  Rondell's own: follow-ups go on with your first model on that chat's provider (OpenAI, Anthropic, Google), else your
  first model, with the whole chat sent as the conversation (a long chat costs that many tokens; with no models at all
  it can be read, not followed up). Text, Markdown and code are kept; images and attached files become a short
  placeholder ("[Image]", "[Attached: report.pdf]"); a ChatGPT chat keeps the branch you were on (an edited question or
  regenerated answer leaves the others out), Claude's the newest branch; Gemini's prompts, which Takeout lists one by
  one, are one chat while they're less than 30 minutes apart (the HTML page's times only in English). The line says how
  it went ("1,204 chats imported", "Already imported", or why not). Importing the same export again adds nothing: a chat
  lands on the same page every time, which is replaced only when the export's updated time is newer and you haven't
  followed it up here. Imported chats count as answered on the day you import them (**Keep answers**) and are never offered by *Follow up recent answers* until you follow one up ([`answer-history.md`](answer-history.md)).

### Pills and their actions

A **pill** runs its **actions** in order. Text fields are templates with `{selection}`, `{prompt}` (typed in the prompt
bar of an `input: "prompt"` pill), `{clipboard}` (before Rondell copied), `{result}` (the newest text an earlier action gave: an AI
action's answer, a Text or Read a file action's text, or what Input gave),
`{link}` (the first `http(s)://` URL in the selection, or the whole selection), `{date}`, `{time}` (`HH:MM`), `{uuid}`
(a new one each run), `{files}` (the copied files' paths, one per line; the prompt bar's when it has them) and `{app}`
(the app in front, by its exe's name: `notepad`); unknown names stay as written. Every action has an `id` (`s1`, `s2`, …,
given on load) and a later action can use what it gave, field by field: `{s2.x}` is the field `x` of action `s2` in this
run, empty when that action didn't run or gave no such field (numbers plainly: pixels whole, fractions with at most 4
decimals). Screenshot gives `picture`, `area` (its place, a spot) and `screen`; an Ask AI find question `q1` (where it
found it, a spot), `q1_found` (Yes / No) and `q1_confidence` (Confidence, a whole percent: `85`). A spot is a place on the screen as
`"812, 340, 160, 48"` (left, top, width, height in screen px), with its parts beside it as numbers: `{s2.spot_cx}`,
`_cy` (the centre), `_left`, `_top`, `_right`, `_bottom`, `_width`, `_height`. An `ai` action gives
`answer`, or per question its id and `_confidence`; Jev's
*Answer it* `decision` (Yes / No) and `confidence` (Confidence, a whole percent: `85`); Text and Read a file `text`;
Set a value `value` (and `{its name}`); Input `choice`, or Type it's `text` and `number`; Window `window` (the app and title as one text,
`Notepad · notes.txt - Notepad`) with its parts `app` and `title` beside it. The short names (`{result}`, `{decision}`, `{confidence}`) mean the latest action that gave them. A number field (Wait, Click's moves, an
If's number, Window's custom place, Keep awake's minutes, Brightness) takes a number or one value, such as what you
type: the first number in it counts (`20 min` is 20; any script's digits; `20,5` and `20.5` are 20.5), kept within the
field's range, and a value with no number stops the pill and names the field. More detail: [`data-flow.md`](data-flow.md) and [`steps.md`](steps.md). In `open` URLs the values are URL-encoded, except a
variable the URL starts with (`{link}`), which goes in as
it is and must be a web link (`http(s)://` or `www.`, with a host, no spaces or backslash); a URL that doesn't start
with a variable must name its scheme itself (`https://…`, `mailto:`, `spotify:`), so a selected word never runs as a
program. Never `file:`, a drive letter (`C:\…`), or a UNC or rooted path (`\\server\…`, `/…`), which would open files
and programs. A link always opens through the shell's "open", never as a program. In `run` actions the program is never a
template. The args template is split into arguments as `CommandLineToArgvW` splits them, each `{var}` is filled inside
its own argument and the argument is quoted again whole, so the selection can't add arguments. A value that would start
an argument with `-` or `/` (an option) is refused ("Run: text can't start with -, / or @") unless the template has a `--`
argument before it, or the argument itself starts with that character (`--name={prompt}`). A value that would start an
argument with `@` (a response file, which some programs read as options) is refused the same way, even after `--`. Shells, interpreters and
tools that run or fetch what they're given (`cmd`, PowerShell, `wscript`, Node, Python, `rundll32`, `msiexec`,
`certutil`, `curl`, `git`, `ssh`, …) get no variables at all.

| Action | Fields | Does |
| :--- | :--- | :--- |
| `ai` | model; writing: instruction (system prompt), message (default `{selection}`); asking: input (*Looks at*: one text or picture, default `{selection}`, a Screenshot's `{s1.picture}`), questions (each an id `q1`…, a kind `yesno`, `sort` with 1–255 choices (a name, an optional `about`), `rate` with 1–10 levels (lowest first) or `find`, its wording `text` (a template; pictures put in it are `rondel-pic-N`, kept in `pics`) and a `name`), ifNotFound (find questions: `"stop"`, the default, or `"continue"`), and with exactly one yes/no question yesSteps / noSteps (lanes, as `if`'s) and sure (*Sure at*, a whole percent, default 80) | *Ask AI*: its **Model** decides what it does. A writing model calls the model; the text becomes `{result}` and the action's `answer` (`{s1.answer}`). Busy HUD while it runs. A model that makes pictures, sound or video gives its `picture` or `file` (`{s1.picture}`, `{s1.file}`) beside `answer`, and each run costs money: its Prompt says what to make, the run's Screenshots go along when the model takes pictures, and it doesn't search the web or follow up. A Paste, Copy, Save as a file or Note with only `{s1.answer}`, `{s1.picture}` or `{s1.file}` uses what it made. Try it only says what it would generate. The *Make with AI* recipe adds an Input, this action and a Paste; you pick the model. Jev, the one model that decides, answers its questions about what it looks at: *Yes or no*, *Sort into* (one of your choices), *Rate* (one of your levels) and *Find* (where it is in a picture; only when it looks at one; with **Find by** *Text*, `by: "text"`, written text found on this PC, no screenshot sent). Each answer is the question's id (`{s2.q1}`: Yes / No, the choice, the level, or a Find's spot with its parts and `q1_found`) with `q1_confidence` (*Confidence*, a whole percent). With exactly one yes/no question it branches: yes when the answer is yes and Jev is at least *Sure at* sure, else no (not sure counts as no); with more questions its lanes are kept but don't run. A Find that finds nothing ends the pill, or with *If not found* **Carry on** gives `found` No and goes on. A model on this PC writes like any other model. The action picker's *Check*, *Sort into*, *Rate* and *Find on screen* add it asking Jev one question of that kind. See **Jev**. With **Show in the chat panel** (`panel`) the action is Quick Search in the chat panel: instruction (empty = the standard prompt, spelled out in Settings' **System prompt** so you see and edit what the model gets), message (empty = `{prompt}`, plus the selection as context), `web` (**Search the web**), `continue` (**Follow up recent answers**, above; missing = off). The pill waits for the answer, gives it as `answer` and `{result}`, and the actions after it run; an empty, failed or stopped answer ends the pill quietly. What the panel shows around it is Settings → Chat panel's. For instant yes/no answers, see the *Quick yes/no* recipe under **Jev**. The action picker's *Show an answer* adds an Ask AI with the panel on. |
| `screenshot` | capture (missing = the whole monitor under the cursor; `"window"` = the window that was active at the press, as it shows, cut to its monitor; `"all"` = every screen; `"region"` = *A region I drag*: the screens freeze under a dimmed layer and you drag a rectangle, its size showing; Esc or a right click cancels and ends the pill; any shape works, but Jev can't read one over about 5.6 times as wide as tall and says to drag a less narrow area; Try it only says it would) | *Screenshot* (Settings: **Capture**: *Screen under the cursor*, *Active window*, *All screens*): that area (Rondell's status pill and red box hidden first), kept in memory for the actions after it: *Find on screen*, an `ai` action (it sends it with its message, from memory: Rondell never writes it to disk; the Antigravity CLI keeps a copy until Rondell empties its folder); its place on the screen is its `area`. Sends nothing itself. See [`jev-and-find-on-screen.md`](jev-and-find-on-screen.md). |
| `box` | where (a spot: normally `{s2.spot}`, a Find on screen's, or a fixed `"x, y, width, height"` in screen px); its look: color (`#rrggbb`, default `#e5484d`), thickness (px, 3), radius (px, 8; 0 = square), animation (`"draw"`, the default: the stroke traces the outline; `"fade"`; `"none"`), stays (seconds, 5) | *Render element* (Settings: under **Takes**, **Where**: the Found spot of the nearest Find on screen before it, filled in when the action is added, a list only when two could be meant; **More options**: its look): a rounded frame around that spot, just outside it, at the monitor's scale, until its time is up, Esc or the next pill; a **Pick one** right after it keeps it until that is answered; click-through, never focused; drawn and animated by the compositor (as the ring is). No place to draw stops the pill with a message; Settings warns on the action when no Find on screen comes before it, with a button that adds one. |
| `click` | where (as `box`'s), part (`"centre"`, the default; `"left"`, `"right"`, `"top"`, `"bottom"`: an edge's middle; `"topleft"`, `"topright"`, `"bottomleft"`, `"bottomright"`), button (`"left"`, the default, `"right"` or `"double"`), dx / dy (pixels right / down, may be negative; default `"0"`) | *Click* (Settings: **Where** as Render element's, **Which part**, **Button**: *Left click*, *Right click*, *Double click*; **More options**: *Move right (px)*, *Move down (px)*; after a run, a close-up of the found spot in the Screenshot with the point it clicks): hides Rondell's status pill and any box, then clicks that point of the spot (edge points just inside it), moved by dx / dy. No spot: "Click: no place to click", and the pill stops. Try it only says where it would click ("Would left click at 892, 364"). Gives nothing. A pasted, imported or agent-built pill with it is flagged *Clicks on the screen*. |
| `paste` / `copy` | text (default `{result}`) | Replaces the selection (or types into the focused field), then puts your clipboard back; in a terminal it pastes with the terminal's paste keys, without trailing line breaks, and several lines are only copied (a terminal would run each one) / puts the text on the clipboard; a Screenshot's picture alone in Text (`{s1.picture}`) puts the picture there at its own size. What a model made, alone in Text, is pasted or copied as itself: a picture as a picture, a sound or video as a file. |
| `stop` | none | *Stop*: ends the whole pill here, from inside a lane too. An action's Run in Settings says *Stopped the pill*. |
| `notify` | text | Shows the text in the status HUD (a long one wraps, up to 4 lines as wide as the prompt bar). |
| `media` | action: playpause, next, previous, volup, voldown, mute, volume (by amount, −100-100; data too), mic, output (device: an output's id, empty = the next one; deviceName: its name when picked) | Controls the action's own **Player** (`player`: now-playing, system or an exe), else the default player (**Music player**); volup / voldown by `media.volumeStep` %, with the volume sound; the volume ones give `level`, mute also `muted` (Yes or No). *Mute or unmute the mic* mutes or unmutes the default microphone and gives `muted` (Yes or No). *Switch the sound output* makes the picked **Output** (or the next one after the current) the default for all sound; an output that isn't connected changes nothing. Neither uses a player. Try it only says what it would do. |
| `open` / `run` / `keys` / `wait` | url / command + args + newCopy / keys (`Send` syntax) / ms | Opens a URL, runs a program, sends keys, waits (0–60 s). A lone letter or digit in `keys` (`1`, or the `x` of `^kx`), or one with a modifier (`^1`), presses that key on any keyboard layout, with just the modifiers written (a capital adds Shift). Next to a `{key}`, a space or other typed characters (`hello`, `y{Enter}`, `C#`) it's typed as text, as symbols are, on the keyboard layout of the window in front. A `run` action brings a program that already has a window to the front (restored if minimized) and starts nothing; with no window it starts the program. It always starts when it has arguments, when it names a document, batch file or shortcut file, or with **New copy each time** (`newCopy`) on. A Store app or Start menu app is matched by its app id, as are `calc.exe` and `wt.exe`, which only start theirs. A program named by its full path counts only that file's windows, so another version's window doesn't stop it starting; a bare name counts any program of that name. In Settings, `run`'s **Program or file** is picked by name from the apps open now and the installed ones (the exe's name when that name alone starts it, else its path; `shell:AppsFolder\<id>` for a Store app or a Start menu shortcut with arguments), chosen in File Explorer with *Browse…* (programs, shortcuts and scripts, or any file), or typed with *Type a path…*. While the pill's icon is Auto it wears the program's own icon as Windows shows it (a Store app's: the one Start shows; a desktop app picked from Start: its program's; a shortcut's: its own icon, else its target's; a program that isn't found: the app icon). The *Google Translate* recipe is an `open` action: `https://translate.google.com/?sl=auto&tl=en&text={selection}&op=translate`. A URL that starts with a variable (`{link}`) opens only as an `http(s)` address with a host, in the browser; a link is never started as a program, and `file:`, drive letters and UNC / rooted paths are refused (`mailto:` and `spotify:` work when the template names them). `run`'s program is never a template; `%VARS%` (`%USERPROFILE%`) typed in the program or args are filled in, never ones a variable's value holds; a program Windows doesn't find is named ("Run: x.exe wasn't found"); each variable in args is filled inside its own argument, which is quoted again whole (a filled-in value can't start an option, `-` or `/`, unless a `--` argument comes before it or the argument itself starts with that character; for a PowerShell script (`-File`) a value can't start with any dash, `–` and `—` too, even after `--`; a value that makes an argument name a network share is refused), and variables go only to a program file (`.exe`, `.com`) that isn't a shell, interpreter or similar tool (cmd, PowerShell, Python, Node, rundll32, msiexec, certutil, curl, …): batch files, documents and those programs take none. The one exception is a PowerShell script: `powershell.exe` / `pwsh.exe` with args `[switches] -File <script> <arguments…>` takes variables in the arguments after the script, which PowerShell hands to the script as plain strings; before `-File` only `-NoProfile`, `-NoLogo`, `-NoExit`, `-NonInteractive`, `-Sta`, `-Mta`, `-ExecutionPolicy <word>` and `-WindowStyle <word>` (or their short forms), without variables, and the script path is literal (`-Command`, `-EncodedCommand` and inline code stay refused). A batch file runs through `cmd.exe /e:ON /v:OFF /d /c`. A console program (a command-line tool, a script) opens in a console window of its own, which closes when it ends. |
| `api` | method (`GET`, the default, `POST`, `PUT`, `PATCH`, `DELETE`), url (a template), headers (a template, one `Name: value` per line), body (a template; not for `GET`), fields (paths into a JSON reply, like `data.items.0.name`) | *API call* (Settings: **Method**, **Web address**, **Body**; **More options**: **Headers**, **Reply values**): sends the request and gives `status` (*Status*), `text` (*Reply*) and one value per path, named by it (`data.items.0.name` is `{s1.data_items_0_name}`: lowercase, `_` for other signs). Try it never sends it, whatever the method (a `GET` can act too, like a webhook): it only says what it would send ("Would send GET to example.com"). A key goes in as a reference, `{key.<name>}` (**+ Add data** lists them as *Key · github*): a key saved under **Settings → Models → API keys**, or a provider's own (`{key.openai}`); it is filled in only as the request is sent, and only to that key's host (Try it says "API call: no key named github" or "API call: the key github is only for api.github.com" instead). A provider's key (`{key.openai}`) goes only in the address or a header, never the body, and so does a saved key whose host is a model's (a provider's, or this PC's own, where a local model answers): a model there could be asked to hand the key back in another form, so such an action doesn't run ("API call: a model's key goes only in a header or the address"). A saved key for any other service (Pushover, Slack) may also go in the body. A key pasted into the address, headers or body shows a warning with **Save as a key**, which moves it to a saved key named for the host and puts the reference in its place (in the body only off a model's host; there the warning shows alone). A shared pill, an export and the pill builder's view of your pill leave out every value under a secret-looking name (`Authorization:`, `api_key=`, `apiKey`, `appid`, a JSON or form body's `client_secret`) and every key-like value (20 or more letters, digits, `_` and `-` mixing upper case, lower case and digits), so a key stays on this PC; a shared pill says "Keys left out", the builder's edits keep your own values, and a header left without its value marks the action to fill in. A pasted, imported or agent-built pill with it is flagged *Sends a request to example.com* (or what it sends, *Sends the selected text to example.com*). |
| `files` | query (template; empty = what you type, else the selection) | *Find files*: searches **File search**'s index and lists the files under the prompt bar, best first (see **Find files** above): kind words ("pdf", "slides"), time words ("yesterday", "last week", "in March"; these words are English) and a folder ("in Downloads") in the query become filters when they stand alone ("video call notes" stays words), and the files they keep come first, then what the words find without them. A pill whose action asks for what you type opens the bar empty (or on the selection) and searches as you type; one with a query of its own (`{selection}`) searches it and opens the bar on it. Enter or a click shows a file in its folder, Ctrl+Enter or its Open button opens it (a program or script is shown in its folder instead, never started); Copy path. Ends the pill. With file search off the bar says so, with **Open Settings**. See **File search** and [`find-files.md`](find-files.md). |
| `ring` | ring (a ring's id) | *Open a ring*: a folder. Opens that ring's pills right at the cursor, for clicking (its quick tap is ignored), with the same selection; ends the pill. A pill with only this action is a folder: a held ring can open it on hover or by dragging past (**Sub rings**). The **Ring** card (Add pill) makes a ring without rules (only its pill opens it: a sub ring, listed under its parent in Settings) and a pill that opens it, for more than 10 pills. |
| `bookmarks` | browser (`""`, the default: Windows' default browser; `front`: the browser in front; or one browser profile), folder (`bar`, the default, `other`, `mobile`, `menu`, then folder names joined by `/`) | *Show bookmarks*: reads that folder from the browser each time (Chrome, Edge, Brave, Vivaldi, Opera, Opera GX, Firefox) and opens it as a ring at the cursor, for clicking, in the browser's order (more than 10: pages of 8, turned in place by **Previous** and **Next**, the first led by **Search**: type to see the matches in this folder and the folders in it, Enter opens the first); a folder in it opens as its own ring, a page opens in the browser and profile it came from. Each page wears its site's icon from the browser's own store (never the web; off with **Source icons**), else its site's initial. Ends the pill; gives nothing. A pill with only this action is a folder: a held ring opens it beside it on hover or by dragging past (**Sub rings**). Pick the browser and folder in the action's pane, or click the **Bookmarks** card (Add pill, Basics) to pick them first; dragging the card adds the default browser's Bookmarks bar. **Make an editable copy** turns the pill into an **Open a ring** pill whose sub ring holds the folder's web pages (http and https only; other links are left out) as **Open a website** pills (a folder in it becomes a pill with a sub ring, three levels deep); each ring takes 10, the rest are left out. **Undo** brings the live folder back. |
| `clipboard` | show (`panel`, the default, or `ring`; Settings: **Show as**) | *Clipboard history*: **Panel** opens your recent copies in a panel at the cursor (or where you last moved it by its top edge): a search field, then pinned copies, a line, and the rest, newest first; text in two lines (code in a code font, a link on one), a picture as a thumbnail with its size, files by their names (+N past five). Type to search (every word, any case or accents, text and file names; pictures show only with an empty search), **↑**/**↓** to pick, **Enter** or a click to paste, **Esc** (or a click elsewhere) to close; the picked or hovered copy has **Pin** and **Delete** (also the **Delete** key), and **Clear all** at the bottom removes the unpinned ones. **Ring** opens them as a ring at the cursor, for clicking: text by its first line, a picture as a small image, files by the first one's name; pinned ones first, then the newest (more than 10: pages of 8 with **Previous**, **Next** and **Search**, which matches text by its words and files by name); right-click a copy to pin or unpin it. Pasting puts that copy into the window you were in and moves it to the top. Pinned copies (25 at most) are kept across restarts, encrypted for your Windows account; the rest (the newest 50) live only in memory and are gone when Rondell exits. **Clear history** in the action's pane removes the unpinned ones. Rondell keeps copies only while a ring that is on, or a library pill with a key, has this action, and skips copies a password manager marks private. Ends the pill; gives nothing. A pill with only this action shown as a Ring is a folder: a held ring opens it beside it on hover or by dragging past. The **Clipboard** card (Add pill, Basics) adds one. Try it says how many copies it would show, never what they are. |
| `if` | source (`selection`, the default, `prompt`, `clipboard`, `result`, any variable: a built-in, a `set` name or an action's field `s2.x`), test (`contains` / `not-contains` any of `values` (any case), `regex` `pattern`, `link`, `email` (one address), `number`, `empty`, `longer` / `shorter` than `n` characters, `above` / `below` / `equals` / `at-least` the number `n`; on a `confidence` a percent, `80`); or source `title` (the window in front's title, the same tests), `panel` (`open` / `closed`), `app` (`is` / `is-not` one of `apps`, exe names), `site` (`is` / `is-not` one of `sites`, host names); a yes/no answer (an Ask AI question's, `found`) takes only `is` with `values` `["Yes"]` or `["No"]` (Settings: *is Yes* / *is No*; the card reads *If · Drinkable is Yes*), as can a model's text answer (any case, trailing `.!?` and quotes ignored), `file` (`exists` / `missing`, `path`: a template, relative = in Documents, never a share) or `time` (`weekday`: today is one of `days`, `"mon"`…`"sun"`; `between` `from` and `to`, `"HH:MM"`, over midnight when `to` is earlier); several conditions: `match` (`all`, the default, or `any`) and `conds` (2–10 of the condition fields above; one loads as the plain form); yesSteps / noSteps (optional lanes) | *If…*: checks the text (as a number for `above` / `below` / `equals`: a value that isn't one is no), the chat panel, the app or window in front, a file or the time, runs the answer's lane, then the pill goes on (put a *Stop* in the lane to end it). With several conditions (Match: All or Any) yes is every one true or any one; the card shows the first and how many more (*If · Yes or no question is Yes +2*). In Settings a pattern is *Match a pattern* under More options, not a test in the list. A test that can't run (a bad pattern or time) stops the pill with a message. |
| `panel` | action (`open`, the default, `close`, `toggle`, `show`), what (open: `newest`, the default, `history`, `words` with `words`: a template, default `{selection}`), text (show: a template, Markdown, default `{result}`) | *Chat panel*: opens the newest answer, ready for follow-ups as if clicked in History (a search still running, else the newest line of the history, `answers.db`, whose page is there, else the newest page in the `Answers` folder by time; also: tray menu → **Last answer**, the *Last answer* recipe), or the list of past answers (also: tray menu → **History**), with no answers the HUD says "No answers yet"; or the newest conversation whose title or question has all the words (any case; "No conversation has those words" otherwise); closes the panel; toggles (open: closes it, closed: the newest answer); or shows the text as a new answer page without asking an AI (in History, its question line the pill's label; it can't be followed up). |
| `note` | do (`add`, the default, `open`, `close`), note (`current`, the default, `new`, or a note picked by its id; `noteTitle` keeps its name on this PC: a shared pill, an export and the pill builder never get it), what (Add: one datum, default the selection), show (`sticky`, the default, `panel`, or `none` for Add) | *Note*: one action for your notes. **What to do** *Add to a note* puts **Add** into the **Note** you pick (the current one, a new one, or one from the list): the selection goes in as a quote with where it came from (the web page's site, else the app), or files selected in Explorer as shortcuts; an earlier action's text (an AI answer, a Set a value) as new lines; a Screenshot's picture as a saved image; what a model made as a saved image or a file. **Show** opens it as the *Sticky note* by the cursor, in the *Panel*, or *Don't show* (the status pill says where it went; with nothing to add it says so). *Open* shows the note; *Close* closes the note window. A picked note that was deleted says "(it's gone: pick another)". Pressing the pill's hotkey again over the note closes it. The panel moves by its top edge, resizes by its edges and keeps that size until Rondell restarts; its pin (under the ×) keeps it open when you click elsewhere. Try it only says what it would do. Drop or paste files, folders and images into a note: a file or folder stays where it is and the note holds a shortcut to it (a row with its name, folder and size); a pasted screenshot or image with no file is saved by Rondell (25 MB at most). Click a row to open it, or use **Show in folder** on hover; a program or script is shown in its folder, never started. If a file moved, the row finds it again; if it is gone, the row says so. The *Sticky note*, *Summarize into note* and *Open notes panel* recipes add it. Gives nothing. |
| `transform` | op (`upper`, `lower`, `title`, `sentence`, `trim`, `replace`, `extract`, `sort`, `dedupe`, `base64`, `unbase64`, `urlencode`, `urldecode`, `sha256`, `json-format`, `json-minify`, `calc`, `random`), text (default `{selection}`); replace: find, with, regex (find is then a pattern as the `if` action's, with `$1` in with); extract: what (`link`, the default, `email`, `number`, `pattern` with `pattern`) | *Text*: changes the text on this PC (no AI, no key) and gives it as `text` (`{s1.text}`, and `{result}`). Extract gives every match, one per line (a pattern's first group when it has one). In Settings a pattern for Find and replace or Pull out is *Match a pattern* under More options. `calc` works out `+ - * / % ^` and parentheses; `random` picks a line. A bad pattern, base64 or JSON, or a calculation that isn't one, stops the pill with a message. |
| `set` | name (plain words, like `Email subject`), value (template), keep | *Set a value*: `{id}` for the actions after it, where the id is the name itself when it is letters, digits and `_` and no built-in (`mode`), else the name in lowercase with `_` for spaces and other signs (`Email subject` is `{email_subject}`, `Result` is `{result_}`); Settings shows the name, and its + Add data puts in the action's own `{s1.value}`, which survives a rename. Every id a pill's set actions use is empty until set; it gives its `value`. With `keep` the value is kept on this PC between runs, by id for every pill, in `%LOCALAPPDATA%\Rondell\kept.json` (never in the settings file, so it isn't exported or shared with a pill); each run starts with the kept values. An action's Run in Settings never keeps one. |
| `window` | action (`focus`, the default, `close`, `minimize`, `maximize`, `restore`, `top`, `move`, `next`), target (`front`: the window in front at the press; `app`: the app's frontmost window), app (an exe name or path); `top`: onTop (`on`, `off`, missing = switch); `move`: screen (`this`, the default, `main`, `2`, `3`, `4`: the others after the main one, left to right), place (`left-half`, the default, `right-half`, `left-third`, `centre-third`, `right-third`, `top-left`, `top-right`, `bottom-left`, `bottom-right`, `full`, `custom` with left, top, width, height in % of the screen) | *Window*: does that to the window; focus starts the app when it isn't running: only a program (`.exe` or `.com`, by name or full path), never with arguments, from a network share or as a link, so a pasted or imported pill with it is flagged *Runs a program*. *Keep on top* keeps it above other windows, or stops; *Move to* puts it in that place of the screen without the taskbar (a maximized window is restored first); *Next window* brings the app's next window to the front, so running it again goes through all of them. In Settings, **App** is picked by name from the apps open now and the installed ones (it saves the exe's name when that name alone starts it, else its path; Store apps aren't offered, since Window couldn't start them), or typed with *Type a name…*. Gives the window (`window`: `Notepad · notes.txt - Notepad`, the app alone when the title is empty or the same), its parts `app` and `title` picked where they are used. Close asks the window to close, as its X does; never Rondell's own windows, the desktop or the taskbar. |
| `system` | action (`awake`, the default, `theme`, `brightness`, `wireless`); awake: awake (`on`, the default: until turned off, `for` with minutes 1-1440, default 30, `off`), display (bool); theme: theme (`switch`, the default, `light`, `dark`), appsOnly (bool); brightness: change (`to`, the default, `up`, `down`), amount (0-100; 70 for to, else 10), screen (`all`, the default, `mouse`: the one under it, `main`, `2`, `3`, `4`); wireless: radio (`wifi`, the default, `bluetooth`), turn (`toggle`, the default, `on`, `off`) | *System*: Keep awake stops the PC from sleeping (and the screen from turning off with display) until it's turned off, for the minutes, or until Rondell exits; a later run replaces it, and the tray shows it with **Stop keeping awake**. Theme sets light or dark mode for apps and Windows (the taskbar and Start), or apps only, as Windows' Settings does. Brightness sets the screens' brightness (DDC/CI or a laptop panel's own; a screen with neither is skipped and named). Wi-Fi or Bluetooth turns either on, off, or the other way, as Windows' quick settings do; the status pill says the result ("Bluetooth off"), or why it couldn't (Windows blocked it under Settings > Privacy & security > Radios, or the PC has no such radio). Gives `awake` (Yes or No), `theme` (Light or Dark) or `brightness` (the first changed screen's new %). Try it only says what it would do. |
| `ask` | mode (`choose`, the default, `yesno` or `type`), options (choose: templates, the first 10 that aren't empty), yesSteps / noSteps (yesno, as `if`), question (type: a template), listen (type: `true` or left out) | *Input*: Type it opens the prompt bar with the question and gives `text` (and `number`, its first number); closing it ends the pill. With *Listen right away* the bar listens as it opens (Voice input). Otherwise the choices show as pills in a ring at the cursor, in the pill's ring look; a click picks one and the pill goes on with it as `choice` (yes / no runs its lane and goes on as an `if` does). Escape, a click elsewhere, another ring or 60 s without a pick ends the pill. An action's Run in Settings takes the first choice. |
| `readfile` | file (as `append`'s: relative = in Documents, `%VARS%`, a value never adds folders except a Save as a file's `path`, which goes in whole) | *Read a file*: a text file's contents as `text`, only inside Documents and at most 200 KB (UTF-8, UTF-16 with a BOM, else the PC's code page; not a text file, missing or too big stops the pill with a message). |
| `readtext` | picture (missing = the latest Screenshot's; `"attached"` = the attached image; `"copied"` = the copied one) | *Read text*: the text in the picture as `text`, by Windows' own text recognition in your languages (Settings → Time & language → Language & region adds one; without any it says so). The picture never touches the disk. Text from the screen is a Screenshot set to *A region I drag*, then Read text. |
| `pickcolor` | none | *Pick a color*: the screens freeze and a loupe follows the pointer with the color's hex under it; a click gives `hex` (`#1A2B3C`), `rgb` (`rgb(26, 43, 60)`) and `hsl` (`hsl(210, 40%, 17%)`). Esc cancels; Try it only says it would. |
| `append` | file (relative = in Documents and kept there; `/` or `\`; `%VARS%` as written and `{date}` work; a variable's value never adds folders, `..` or a drive, except a Save as a file's `path`, which goes in whole), text (default `{selection}`), stamp | Adds the text and a line break to the end of the file (created, with its folder, if missing), after the date and time with `stamp`. Never a script or program file, never the Startup folder, never a network share (`\\server\…`; "Append: not on a share"). |
| `savefile` | from (text, the default, or `clipboard`), text (default `{selection}`), name (default `Note.txt`; a name, no folders), folder (the folder open in Explorer at the press, the default, the desktop included, or `documents`), open (**Open it when saved**, only true) | *Save as a file*: writes the text, or the clipboard's picture (PNG, or JPG by its name) or text, as a new file and gives its `path`. What a model made, alone in Text, is saved as itself and its name takes that type. Only into that folder or Documents; never over a file (`Note (2).txt`); never a script or program, never the Startup folder. **Open it when saved** opens the file; a type that could run or isn't a document shows in its folder instead. Covers Paste as a file and New file from a template. Try it only says where it would save. |
| `rename` | action (rename, the default, or `undo`), files (default `{files}`), how (pattern, the default: `{name}`, `{n}` from start (default 1), `{date}`, `{ext}`, other references filled in; `replace` with find, replace and regex; `ai` with names, default `{result}`: one per line) | *Rename files*: renames the files in their own folder and gives the new `names`. A pattern keeps each extension unless it has `{ext}` (typed at its end too, it isn't doubled), and so does an AI name without one; never over another file (`(2)`); never into a script or program type. *Undo the last rename* puts back the names the last rename changed (one level, until Rondell restarts). Try it lists the renames it would make. |
| `convert` | files (default `{files}`, or one picture alone), format (`png`, the default, or `jpg`), resize (keep, the default, `long` with px 16-10000, default 1920, never enlarging, `pct` with pct 1-400, default 50, or `same` with like, a picture, default the latest Screenshot), quality (1-100, default 90, JPG only); each number may be a value from data | *Convert images*: saves each picture beside it as `name (converted).png` (never over a file) and gives their `paths`; files that aren't pictures are skipped. One picture alone (a Screenshot's or what an Ask AI made) stays in memory, writes nothing and gives a PNG `picture` for Paste, Copy, Save as a file or Note. `same` gives exactly the size of a Screenshot's area or a generated picture: it scales to cover that size and cuts the edges evenly, never stretching. Transparency becomes white in a JPG; a result over 100 megapixels is skipped. Rename and Convert take local files only, never a network share. No WebP: Windows has no encoder for it. Try it only says it would. |
| `actions` | moves (bool), speed (0.5 / 1 / 2 / 4), actions (recorded: `click` with the UI element under the pointer and a `match` rule, `type`, `scroll`, `move`) | *Record and replay*: replays clicks, typing, scrolling and (with `moves`) mouse movement you recorded, in any app. More detail: [`actions-step.md`](actions-step.md). |

**Record and replay.** Add the action (or the *Record and replay* recipe), open it and press **Record**: Settings hides, the actions
before it run, and Rondell records what you do in any app until you press Esc (or click the status pill). **Record
again** replaces the recorded **Steps**. A click remembers the element under the pointer (a link, a button), so it still lands when
the page moves; with **Which one** a click can mean *This item*, *First in its list* (the first search result, whatever
it says) or *Item with text…* (a template, `{selection}` works). A click on something Rondell couldn't identify keeps
only its spot and shows `position only`. Turn on **Record mouse movement** to replay the pointer's path too (the pointer
otherwise jumps to each click), and pick a **Speed** for pauses and movement. Replay stops at once on Esc or on any
other mouse or key input; the *Build with agent* bar adds the action empty for you to record, and flags it "Clicks and
types in apps". Typing into a password field is never recorded, nor typing whose field Rondell can't tell or that goes
to a console, terminal, Remote Desktop or VMware window; VS Code and JetBrains IDEs count as terminals, since Rondell
can't tell their editor from their terminal panel (it says so under **Record**). What is recorded (window titles, the names of the things you clicked, what you typed) is kept in
Rondell.settings.json and goes with an exported settings file and a shared pill.

**Ready-made rings after an update.** An update changes a ready-made ring only if you never changed it. A ring you
changed in any way stays as it is, and one you deleted doesn't come back. An imported settings file keeps the rings it
holds.

**Branches.** An `if` action, or an `ai` action with one yes/no question, can hold a lane of actions for each answer, `yesSteps` and `noSteps` (full actions, so a
lane can hold another such action with lanes; actions nest 3 levels deep at most, deeper lanes are dropped by Settings
and ignored by Rondell). A lane has no outcome. On an answer: its lane runs with
the pill's variables (`{result}` flows into and out of it), then the actions after the action run. A lane action that ends the pill (a *Stop*, an error) ends the whole pill. A Jev error runs neither lane and carries on. Without lanes
nothing changes. In Settings its lanes fork from its card, *Yes* and *No* on their lines, each with its
own **+** (drag rows within or between lanes, or use a row's grip: arrow keys move it, Enter or a click lists *Into
action N · If yes*, *Out of If yes*, *To If no*); a lane whose last action is a Stop, Find files or Open a ring ends the
pill there, the others meet again at a dot under the card; removing an action with lanes offers Undo. The *Link or summary* recipe: if the selection is a link, open it, otherwise summarize it in
the chat panel. A prompt pill whose chat-panel Ask AI action sits in a lane that isn't taken closes its waiting chat panel.

## Jev

TypeSafe's Jev (System One) answers typed yes/no questions in a fraction of a second. There is no page of its own; it
sits where it's used:

- **Ask AI action** with Jev as its **Model**: Jev answers its questions (yes or no, sort into, rate, find) about a text
  or picture; with one yes or no question, a lane for yes and one for no (a *Show a message* with the answer, a *Stop*, any actions) and how sure Jev must be. A pill with only this action is a Jev pill that asks no other AI; before other actions
  it is a quick check (e.g. *Improve, after a fact check* stops when Jev finds false claims). See the `ai` row above.
- **Answer it** (the *Quick yes/no* recipe): instant yes/no answers, an Ask AI action asking Jev (`quick: true`) about
  what was typed and the selected text (*Looks at* `["{prompt}", "{selection}"]`, sent as `typed_text` and
  `selected_text`, an empty one left out) with three yes/no questions in one request, worded as Jev was tuned
  on: *Yes or no question* (a plain yes or no answers it), *Needs a lookup* (news, prices, versions, live data…) and
  *Answer*. One `if` after it, all of three conditions: when the first is Yes, the second No and the answer's
  *Confidence* is at least *Sure at* (default 90), the answer shows (Jev's green Yes or red No with how sure) and the pill stops; anything
  else carries on to the actions after it. Put it right before the chat-panel Ask AI action of a prompt pill: from the prompt bar the
  answer shows in the bar (the bar stays open while Jev answers) and
  Enter then runs the actions after it, i.e. asks the AI. A quick action passes to the AI without asking Jev when nothing
  was typed or selected or the prompt went into a recent conversation, and when Jev can't be reached or an answer is
  missing (the error shows in the status pill). Without a prompt bar the answer shows in the status pill.
- **Find on screen** (an Ask AI *Find* question, its model Jev): sends the picture it looks at to Jev as a JPEG, with a yes/no "is it there?" and a Box question in one request; where it is
  becomes its spot, which a Render element or Click after it takes as its **Where**. Not there: "Not found on screen",
  or, with *If not found* **Carry on** (`ifNotFound: "continue"`), its `found` is No and the pill goes on. The
  Ready-made pill *Find on screen* (a prompt pill with the `area-search` icon) is a **Screenshot**, an **Ask
  AI** (one Find question: what you type), a **Render element**, a **Pick one** (**Click it** or **Cancel**) and an **If** that clicks the spot: type what
  you're looking for ("Where is the
  settings button"), press Enter, and a red box marks it until you answer; choose **Click it** to click there. The screenshot
  is taken only when the pill runs (or an action's Run in Settings), goes only to TypeSafe and is never saved or logged; a pasted,
  imported or agent-built pill with the action is flagged *Sends a screenshot to TypeSafe* (an `ai` action after a
  Screenshot: *Sends a screenshot to the AI*). With **Find by** *Text* (`by: "text"`; *Look*, the default, is Jev) it
  finds written text by reading the picture on this PC instead: nothing is sent, and the question's wording is the text
  to find (empty: what you type, else the selection). [`jev-and-find-on-screen.md`](jev-and-find-on-screen.md).
- **Jev says yes to …** as a ring's **Opens when** condition: the ring opens when Jev answers yes about the selection.
  The ring waits for the answer.
- Only Jev answers yes/no questions. A ring rule that names a model on this PC doesn't match, and the status pill says
  "Only Jev answers yes/no checks: pick Jev".

The key is the `typesafe` provider under **Models** (stock: the `TYPESAFE_API_KEY` environment variable). Requests go to
`api.typesafe.ai`.

## Build with agent

Settings → Rings has a bar under the ring: describe a pill in your own words ("translate the selection to German with
Google Translate", "ask Jev if it's a scam and show the answer") and a model builds it. Add a Google key under
**Models** (the free tier works): the builder uses Gemini 3.5 Flash Lite. With no key, **Build** says so and offers **Add key**.
If you have the Antigravity CLI (see **Antigravity CLI** under [Settings](#settings)), a list beside **Build** shows who
builds, **Google key** or **Antigravity CLI**, and you can pick the other. Rondell keeps your pick (`buildWith` in the settings file: `"google"`, `"antigravity"`, or `""` for the key if there is one, else the
Antigravity CLI). Either way your description, the open pill, your rings with their keys, rules and pill names, and your list
of models go to Google.
With no pill open it makes a new pill for the current ring; with a pill open it
changes that pill. A library pill's editor on Shortcuts has the same bar: it changes that pill, and fills the empty one **Add a
pill** → **Build with agent** made; ask it for a new pill there and it builds a new library pill, leaving the open one as it
was; the pill stays in your library, in no ring, and runs with its key. While it builds, a soft light circles the bar's edge and a spinner takes **Build**'s place (point at it or tab to it for **Cancel**; Esc cancels too); a new pill
opens in the pill editor right away, empty, and fills in when the build is done (a cancelled or failed build removes
it). The pill opens in the pill editor as a draft, with **Apply** / **Discard** under the
bar, and nothing is saved or put in the ring before Apply (leaving the draft asks *Discard this pill?* first); type again to refine it ("make it use Gemini instead"), or answer the agent's question. Its AI actions use your
default model (your first one in Models) unless you name another of your models. A reply with problems (unknown actions or values) gets one automatic repair request ("Fixing…"). A failed build puts your text back in the bar and says why
in a plain line (no key, key rejected, rate limit with a countdown, the day's limit, offline, too slow, blocked) with at
most one button (**Add key** / **Check key** go to Models, **Try again**); Esc cancels a build; a question from the
agent has **Build anyway** ("Use your best guess."); an action that still lacks something (a program, a recording, an address, a key, words to test…) has a faint yellow rim and a warning sign on its card, and its pane says what under the field to fill in (More options
opens by itself when the field is in it); a key not saved yet has **Add key**. A part no action can do ("send the selected folders to anna@example.com", "post this to our Slack") is still built: the agent adds an empty *API call* (for you to
set up), *Record and replay* (for you to record) or *Run a program* (for you to pick) there, and never writes a request,
program or script itself; on a full ring **Apply** offers **Save to library** (Cancel keeps the draft). How it works: [`pill-builder-agent.md`](pill-builder-agent.md).

## Model APIs

Rondell calls the provider directly, one stateless request per action. Claude: `POST /v1/messages` with adaptive thinking and the model's effort on models that take them (both from 4.6, effort also on Opus 4.5, `xhigh` from 4.7; older models get neither) and, for a preset
with fallback on, Anthropic's server-side fallback (`fallbacks: "default"`, Opus / Fable 5+ and Sonnet 5.5+). Gemini:
`generateContent` with `thinkingLevel` from the effort on 3.x (`minimal` for flash-lite at low effort) and
`thinkingBudget` on 2.5; an empty effort leaves it to the model. OpenAI: `chat/completions` (`reasoning_effort` for
o-series / gpt-5); the providers under **More providers** the same at their own address. Local: the same at the server's
address, with no `Authorization` header unless it has a key (see **Local models**); built-in: the same at the server
Rondell started, with its key (see **Built-in models**). An empty system prompt is left out; an empty message isn't sent
("No text selected"); 429 / 5xx / 529 replies are retried twice (honouring `retry-after`) within the action's time limit
(a hard 300 s without one); an answer cut off at the output limit is an error ("Cut off") and is never pasted. Requests
go through WinHTTP (the system proxy and certificate store, TLS 1.2 / 1.3). A redirect is never followed, so a request's
key can't be taken to another host (only a built-in model's download and the update check follow one, https only, and they
carry no key).
Quick Search on Claude turns on prompt caching (top-level `cache_control`) for questions with web search and for
follow-ups, so each step of the search loop, and each follow-up, reads the earlier search results and turns from the
cache instead of paying for them again; the stats beside each follow-up's Copy show the cached input tokens and the cost
counts cache writes at 1.25× and reads at the model's cache price. Quick Search keeps the key in memory only, never in a
file. A turn streams the answer (Claude and OpenAI `stream: true`, Gemini `streamGenerateContent?alt=sse`) with the same model rules (the dynamic-filtering web search only on Opus / Sonnet 4.6+;
OpenAI's `xhigh` / `max` are sent as `high`), retries 429 / 5xx / 529 twice before anything is shown (honouring
`retry-after`), and stops after 10 minutes. On Gemini, a 429 that mentions grounding means web search needs a paid key,
and the page says so; other 429s show the provider's message. Search the web never fails a pill: Claude,
Gemini and the Antigravity CLI search; any other provider (OpenAI, a local or built-in model, the rest under More
providers) answers without it, and the first answer says "Answered without web search" in one quiet line.

### Keys in pills

Never paste a key into an action or a script: it is saved in plain text. Save it
under **Settings → Models → API keys** (a name, the one host it may go to, the key, kept encrypted) and use it in an API call
as `{key.name}`, or keep it in an environment variable. Shared pills and exports leave out anything that looks like a key,
and a pasted or imported pill that needs a key you don't have says "Needs a key named github for api.github.com".

---

## Mouse setup

A ring, the global ring or a pill can hold **Mouse back** or **Mouse forward**, the two side buttons, like a key: open its
key recorder in Settings and press the button, alone or with Ctrl, Alt, Shift or Win. The button then no longer goes back
or forward in browsers and other programs. The middle button can't be recorded.

For another button, or when the mouse's software takes the side buttons first (nothing is recorded), set the button there
to send a hotkey Rondell listens for, such as **`Ctrl + Space`** or one you add under **Settings → Shortcuts**, and save
the setting to the mouse. Keys the mouse software sends count like real ones.

---

## Pen and touch

A ring, the global ring or a pill can hold **Pen button 1**, **Pen button 2**, **Eraser** or **Touch hold** like a
key: open its key recorder in Settings and press the pen button (or the eraser end) on the pen, or hold a finger on the
screen.

- **Pen button 1**: the lower (main) side button on the pen.
- **Pen button 2**: the upper side button on the pen.
- **Eraser**: the eraser end of the pen, pressed down on the screen.
- A pen key works with the pen hovering over the screen or touching it. Press it to open the ring; move the pen to a pill and let go of the button to pick it.
- Any pen that uses the standard Windows drivers works. You don't need the pen maker's tablet app.
- While a pen key is a hotkey of Rondell, the click Windows would make from that button is blocked, so it doesn't click
  in the app under the pen. Some apps (browsers and drawing apps) can still see the pen touch itself.
- **Touch hold**: Windows reports a press-and-hold when the finger lifts, so the ring opens then, for tapping; holding
  and then dragging opens it as the drag starts, and lifting over a pill picks it.
- In an open ring a tap with the pen or a finger picks the pill under it.
- Only a finger right-click is taken for Touch hold; without a ring or pill bound to it, it stays a normal
  right-click.
- Windows only shows Rondell a finger where the app under it leaves it to Windows as mouse input. Browsers, Electron
  apps, Settings and many drawing apps read touch themselves, so there Touch hold doesn't fire.

---

## Start from other tools

Stream Deck, mouse or pen-tablet software, a desktop shortcut or a script can open a ring or run a pill by starting
`rondell.exe` with its name:

```
rondell.exe --ring "Writing"
rondell.exe --pill "Translate"
```

`--ring` opens that ring at the mouse pointer, with the selection copied as a press would, for clicking; its tap pill never runs. `--pill` runs that pill (by its name in Settings) as its own hotkey would. Names are compared without
case. A name two rings (or two pills) share, an off ring or an unknown name does nothing. If Rondell isn't running, the
launch starts it and then does the same (not on its first start, which shows the welcome).

A link `rondell://ring/<name>` (the name URL-encoded, `rondell://ring/Writing%20help`) opens a ring the same way, from a
web page, a note or any app that opens links. A link only ever opens a ring, never runs a pill: what runs stays your
pick. Like a hotkey, a link does nothing while an app Rondell stays out of or a full-screen app is in front, and a
malformed link does nothing at all. The installed Rondell registers the link for your Windows user.

Right-click a ring in Settings' list (**Copy command**, **Copy link**), or open a pill's menu (**Copy command**), to
copy the line for it.

---

## Configuration & Requirements

### What you need

- Windows 10 or 11.
- The WebView2 Runtime. Settings and the chat panel are web pages in it. The installer gets it from Microsoft when it is
  missing. Without it, Settings shows a status pill and opens the download page.
- For AI pills, a model: your own key for a provider, or a model on your PC (see [Settings](#settings)). The stock
  settings read the Claude key from the `ANTHROPIC_API_KEY` environment variable (create one under **API keys** in the
  Claude Console) and the TypeSafe key for [Jev](#jev) from `TYPESAFE_API_KEY`. Gemini, OpenAI and the other keys are
  set per provider under **Models**. Pills without AI need no key.

### Install and update

- `RondellApp-win-Setup.exe` from the [Releases page](https://github.com/toobi-jpg/rondell/releases/latest) installs
  Rondell for your Windows user, without admin rights. It isn't signed, so Windows warns you: click **More info**, then
  **Run anyway**. Smart App Control in Windows 11 can block Rondell where it is on, and Windows has no way to allow a
  single app there.
- The installer also takes the place of an older Rondell, even while that one runs: click **Update** when it asks. Your
  settings, pills, notes and answers stay.
- The installed Rondell looks on GitHub once a day for a newer version, and also when it starts after a crash. It downloads
  the new version and starts with it the next time. A copy that you built yourself never does.

### Where Rondell keeps its files

| Folder | What is in it |
| :--- | :--- |
| `%APPDATA%\Rondell` | Your settings (Rondell.settings.json), your own pill icons (`Icons\`), past answers (`Answers\`, with `answers.db` and `worker.log`) and the clipboard history's pinned copies (`Rondell.clipboard.dat`, encrypted for your Windows user) |
| `%LOCALAPPDATA%\Rondell` | `rondell.log`, the built-in models (`models\`, unless you pick another folder) and their runtime (`runtime\`), file search's index (`index\`), notes and caches |
| `%LOCALAPPDATA%\RondellApp` | The program, when you installed it with the installer |

`rondell.log` holds errors and startup problems, never keys or prompts. Past 1 MB it moves to `rondell.log.old`. A copy
that runs from the `target` folder of the repository keeps its settings, icons and answers in the repository instead: see
[`build-and-test.md`](build-and-test.md).

Uninstalling (Windows' **Installed apps**) asks whether to delete the downloaded models and file search's index too. The
answer is No unless you choose Yes within 30 seconds. Your settings, notes and answers stay.

### Start, pause and stop

- A tray icon shows while Rondell runs. Double-click it for Settings. Starting `rondell.exe` again opens Settings in the
  running one.
- The tray menu (right-click) has **Settings…**, **History**, **Last answer**, **Start with Windows**, **Pause hotkeys**,
  **Restart** and **Exit**. While file search is on it also shows its progress and **Pause file search**. While a System
  action keeps the PC awake, it shows until when, and **Stop keeping awake**.
- **Start with Windows** (tray menu or Settings → System): Rondell keeps `Rondell.lnk` in your Startup folder while it is
  on. Only the installed copy does this.
- **Pause hotkeys** stops every Rondell hotkey until you uncheck it; the tray icon fades while paused.
- **Exit**, **Restart** and shutting Windows down stop running pills and save unfinished answers. Use the tray to close
  Rondell: it has no window for `taskkill` to close without `/F`.
