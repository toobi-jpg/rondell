# Media

Rondell steers the music player through Windows only, never through a player's own API. This covers the volume wheel (hold a ring hotkey and scroll), the `media` step (play / pause, next, previous, volume up / down, mute, the mic's mute, the default output), the volume overlay and the song shown with it. It also covers the brightness wheel, which shares the wheel and the overlay.

## Key files
- `core/media.rs` — `volume` (the wheel), `action` (the media step), `dry_target` (Try it), `apps` (the picker's list), `Volume`, `Song`, `Look`, `Player`, `change_volume`, `system_volume`, `app_volume`, `now_playing`, `Procs`, `track`, `song`, `song_art`, `track_card`, `player_icon`, `description`; `mic`, `output`, `output_name`, `pick_output`, `outputs`, `endpoints`, `policy::IPolicyConfig`
- `pure.rs` — `media_player` (normalises a player value), `player_name`, `aumid_is`, `loudest`, `exe_name`; `SongLook`, `volume_parts`, `song_parts`, `track_title_is_new`, `song_progress`, `song_art`
- `app.rs` — `App::volume`, `level_overlay`, `song_in`, `volume_place`, `VolumeView`, the `VOL_*` and `SONG_*` constants; `core/mod.rs` `CoreMsg::Volume` → `app.volume(&v, bar, song look)` from `pure::media_look`
- `ui/overlay.slint` — `VolumeLook` (round and bar), `SongView` (`SongArt`, `SongText`, `SongProgress`); `sound.rs` — the tick (`sound::of`, `play`)
- `core/hook.rs` — `HookEvent::Wheel` (volume or brightness), `take_scrolled`; `store.rs` — `media` normalisation; `Rondell.defaults.json` — `media`
- `core/brightness.rs` — `wheel` (the brightness worker), DDC/CI and WMI; `app.rs` `App::brightness` (`Volume::bare`: a level, never a song)
- `settings/shortcuts.js` — `mediaPage`, `playerButton`, `soundPicker`; `state.js` — `normPlayer`; `settings.rs` — ops `mediaApps`, `mediaBrowse`, `soundPlay`, `audioOutputs`
- Rendered overlays: `RONDELL_SHOTS=<dir> cargo test volume_shots -- --ignored`, `… cargo test song_shots -- --ignored` (run it on its own: one Slint platform per process)

## How it works

`core/media.rs` works on workers. `App::volume`, `VolumeLook` and `SongView` (`ui/overlay.slint`) draw the overlay on the UI thread. Settings → Media sets it.

### Settings (`media`, defaults in `Rondell.defaults.json`)
- `player`: `"now-playing"` (default), `"system"`, or an exe file name (`"spotify.exe"`). `pure::media_player` lowercases, keeps a bare name as `<name>.exe`, reads `"spotify"` as `"spotify.exe"`.
- `volumeStep`: percent per notch, default 3; Rust clamps 0–100 (`volume_step`, also reads a numeric string), the Settings slider offers 1–10 (a hand-edited larger value works).
- `brightnessWheel`: the key held with the ring trigger that makes the wheel the brightness, `"off"` (default), `"shift"`, `"ctrl"`, `"alt"` (`store.rs` `one_of`, `state.js` `normalize`); `brightnessStep`: points per notch, default 5, Rust clamps 0-100 (`brightness::step`), the slider offers 1-10.
- `volumeLook`: `"card"` (default: the song card with its level line, `SongLook::Card` whatever `songLook`; no song: the round), `"round"` or `"bar"` (`pure::media_look`). A settings file still on the round look without `levelLine` takes the card once (`store.rs` `prepare`; `levelLine: true` marks it done). `volumeSound`: `{sound, volume}`, `off` or one of `pure::RING_SOUNDS`, default `tick` at 50.
- `showSong`: on unless `false` (default true); `songLook`: `"pill"` (default), `"card"` or `"tray"` (`pure::SongLook::read`; `store.rs` and `state.js` normalize alike).
- `overlayMs`: how long the volume overlay (the song with it, the brightness wheel's too) stays after the last change, 500–5000 ms in steps of 100, default 900 (`store::overlay_ms`, read at each change by `App::level_overlay`; `state.js` `OVERLAY_MS`).
- A media step's own `player` takes the same values; none, `""` or a non-string is the default. The wheel always uses the default.

### Targets (`core/media.rs`)
- Everything is looked up per call (only icons are cached); COM is entered per worker (`with_com`).
- `now-playing`: the app Windows shows as playing (GSMTC current session's `SourceAppUserModelId`), matched to audio sessions by `pure::aumid_is` on the process (or a host's parent: `HOSTS`, WebView2) by app id, exe path, name or stem. An id that names no process (Firefox's hash) falls back to the loudest sound playing. An app found with no sound is a miss, never another app's volume.
- `system`: the default output's own volume (`IAudioEndpointVolume`).
- Exe: every audio session of that exe or of a child of it (browsers play from a child process; `Procs::chain`) on every active output, all set to the same level, the loudest session's level read.
- A miss changes nothing and never falls back to another target: the status pill says "<App> isn't playing" for an exe, "Nothing is playing" for now playing, "Volume · no audio device" (the Windows volume, or no active output at all: `sessions` Err). Each change is logged (`volume +3%: …`).
- Play / pause, next, previous (`track`): the player's media session (now playing and `system`: Windows' current one; an exe: the session whose id names it, or a running copy's package id), else an exe's main window (`WM_APPCOMMAND`, a window with minimise and maximise boxes, hidden ones with a title too), else the media key.
  - Now playing and `system` always send it (a paused VLC 3 or foobar2000 has no session and resumes on it); with no media session the status pill says "Nothing is playing" (`track_said`), logged `media <action>: <player>: no media session, media key`.
  - An exe gets the key only while it has sound (`app_volume` by 0): else no key (N21), "<App> isn't playing", logged `media <action>: <player>: nothing playing`. Previous presses twice 80 ms apart (the first only goes to the track's start).
- Then, on a `song` job (the pill's next step doesn't wait), `track_card`: with Show song on, the song alone (`Volume.track`: no round or bar, `pure::song_parts`) at once with what the media session has, then updated in place: re-read every `SONG_POLL` (40 ms) for `SONG_FOLLOW` (2 s) or until the new title has art.
  - Next / previous read the title before the press; while the session still has it (`pure::track_title_is_new`; the same one after `SONG_SAME` 600 ms is the track's own) the card shows no text, never the old song; a tray waits up to `SONG_ART` 300 ms for the art (its size). Play / pause reads the session's state before the press.
    - The card follows until it shows what the press did: `Volume.played` (`Song.playing` once it isn't the state before, `pure::played_glyph`; unknown before: known once it moves from the first read; still the first read `SONG_SETTLED` 250 ms after the press, it shows as it is and the card keeps following to `SONG_FOLLOW`, so a late change corrects it), part of the resend check.
    - The keyboard's Play / Pause key (passed on; not in an excluded app, not when it is a hotkey) is `HookEvent::PlayPauseKey {at}` (the hook's time) → `media::key_played`: the same card for Windows' current session, with no status pill when there is no song. A player's own buttons show nothing. A later press's card ends one still following (`TRACKS`). The song comes from the session pressed, so the Windows volume shows one too.
    - The level and the player's icon (`Change::By(0)`) are read once after the first card (a card look first: it shows the level). A volume change meanwhile (`CHANGES`, counted in `report`) ends the follow, so the level stays in view. A dial's run (`quiet`) shows nothing but a turn's miss.
    - No song within `SONG_NONE` 300 ms: the status pill says "Play / Pause", "Next track", "Previous track" (prefixed with an exe's player name).
- A ring pill of media steps only (`engine::pill_only_media`, the ring item's `media`) never becomes the busy status pill: `App::choose` fades it out, and its card, overlay or message is all that shows.
- `playpause` does nothing when `hook::take_scrolled()`: a tap that ends a scroll must not toggle playback.

### Mic and output (the media step's `mic`, `output`)
- `mic` (`engine` `sound_device_step` → `media::mic`): toggles the default microphone's mute (`eCapture`, `eConsole`, `IAudioEndpointVolume`); the status pill says "Mic off" / "Mic on", none "No microphone". Gives `muted` (Yes / No). Try it: "Would mute or unmute the mic".
- `output` (`media::output`): `device` an output's id (from `audioOutputs`) or `""` / `next`: the active output after the default (`eMultimedia`) in `EnumAudioEndpoints` order, wrapping (`pick_output`).
  - Set for `eConsole`, `eMultimedia`, `eCommunications` by `IPolicyConfig::SetDefaultEndpoint` (B13). The status pill says its name. A miss changes nothing, never another output: "No sound output", "Only one sound output", "That sound output isn't connected" (an id missing or inactive), "Couldn't switch the sound output".
  - Try it reads only: "Would switch the sound to <name>" (an unknown id: a failed line) or "… to the next output".
- Both on the run's worker as `CoreMsg::Hud` (a dial's run: `miss_hud` only); a miss doesn't end the pill. Logged without device names or ids.
- `audioOutputs` (Settings, a worker): `{devices: [{id, name}]}`, the active outputs' friendly names (`endpoints`, which `voiceDevices` shares for microphones).

### The wheel
- Hold a ring hotkey and scroll: the hook swallows `WM_MOUSEWHEEL` and sends `HookEvent::Wheel {up}`; `Core::on_hook` calls `media::volume(±1, settings)` and dismisses the ring at the first notch (over a dial it turns the dial instead and the ring stays: [rings-and-pills](rings-and-pills.md)). See [hotkeys-and-gestures](hotkeys-and-gestures.md).
- `volume()` plays the tick at once (`sound::play`, non-blocking) and sends the change to one `media` worker; notches that came in while it worked are summed into one change (and the latest player, icon size).
- **Brightness**: with `brightnessWheel`'s key down too a notch goes to `brightness::wheel` instead (`HookEvent::Wheel{bright}`).
  - While a trigger is held the hook swallows that key's down and its up (`pure::bright_swallows`, `Table.bright`, `State.bright_down`), so Windows never sees Alt + Shift (its language switch); a key the trigger has itself is never it.
  - The notch then goes to one `brightness` worker (`Job::Wheel`; a System step's change is `Job::Change` on it too, `brightness::change`, answered back) sums queued notches (`summed`, as T13), changes the screen under the mouse at the notch (`MonitorFromPoint`), keeps each screen's control while the screen is there (`Kept` by `Screen::key`: monitor, device, rect, so a display change looks up anew; a failed set drops it; none: tried again after 3 s, `STALE`).
  - After 3 s idle it is re-reading only its level (`Panel::read`), and sends `CoreMsg::Brightness(level)` → `App::brightness` (the volume overlay, glyph `sun-light`, no player, no tick) or a `Hud` miss.
- A volume media step also ticks (`volumeSound`) on the pill's worker; mute does not. `volume` changes by its `amount` (−100-100, data too; 0 only reads: no tick, nothing set).
  - Volup / voldown / mute / volume give `level`, mute also `muted` (Yes / No). In a dial's run (`quiet`) no overlay or status pill: its pill shows the level; `media::action`'s `Err` (the miss) shows only in a turn (`engine::miss_hud`, not the read as its ring opens; a System brightness miss too).
  - Each result goes back as `CoreMsg::Volume(Volume)` (level 0–100, muted, target exe path or `None` for the Windows volume, the player's icon as RGBA) or `CoreMsg::Hud` for a miss.
- The icon is made on the media worker (`SHDefExtractIconW` + WIC) at the overlay's icon size × the cursor monitor's scale (round 22 px, bar 20 px, a song card's tile 32 px: `Look::icon`), cached per path and size (32 entries, then cleared).

### The song (`song`, on the worker that made the change)
- With `showSong` and a target that is the media session's app (`Volume.session`: an exe player, or now playing when `now_playing` matched Windows' current session, not the loudest-sound fallback; never the Windows volume), `report` reads the player's media session (now playing: Windows' current session; an exe: `session_of`). Only a Playing or Paused session with a title is a song; else `Volume.song` is None and the overlay shows alone.
- Its async calls are waited for at most `SONG_WAIT` (300 ms) in all (`wait`, polled, then cancelled): a hung player's stream must not hold the one `media` worker and every notch after it.
- Title, artist, the played share (`pure::song_progress`: timeline position as last reported, plus the time since while playing; no length → no line) and the art: the session's thumbnail stream read through `DataReader`, decoded by WIC (premultiplied), cut to its middle square at the look's art size × the monitor's scale with its corners round (`pure::song_art`: the software renderer can't clip images).
  - Cached per (app id, title, artist, px, radius px), 4 entries; a missing art isn't cached (players set it a moment after the track); a station that changes art under one title keeps the first.
- `Song`'s `Debug` prints neither text nor art (N70).

### Settings → Media
- `mediaApps` (a worker answers): apps with an audio session now, `[{exe, name, icon}]` by name (`description` = FileDescription, else the exe's stem capitalised), plus `icons` for the exes in `want` (the picked ones) with no session now: from a running copy, else the App Paths registry entry. Icons are 32 px PNG data URLs. **Browse…** (`mediaBrowse`) picks an `.exe`; a Store app can't be browsed, pick it while it plays. The page asks for `want` on build if it has no icon.

### Look
- Page: one list group (`.md-card`, 44 px `.lrow`s): *Default player* (the Player chip), *Volume* ("Hold", the first global hotkey as a `.keychip.shared` whose tooltip lists all and whose click goes to Shortcuts, "+ scroll"; no hotkey: a ghost small *+ Hotkey*), *Volume step* (a 240 px slider and its value).
  - Then *Volume look* (Card / Round / Bar `.seg`), *Overlay time* (`overlayMs` on the shared `rangeSlider`, in seconds; the label's ? says what it is), *Show song* (switch), *Song look* (Pill / Card / Tray `.seg`, in the list only while Show song is on and the look isn't Card, added with `.fade-in`).
  - Inspector: the group **Volume sound**, `soundPicker` (Off and the six sounds as `.chip` radios; *Volume*, its slider and a bare ▶ in an inspector group, `.grp-rows`). The `#page=media` deep link opens it.
- Player chip (`playerButton`, a dropdown `.dd.player-b`; also a media step's *Player*): the player's glyph (the exe's icon once sent, else the app glyph; play for now playing, speaker for Windows volume) and name ("Now playing", "Windows volume", the app's description or its exe's stem). A step's chip says "Default player" until it picks its own.
  - The list: (a step's: *Default player* first) *Now playing*, *Windows volume*, then, after a hairline (no heading), the apps with an audio session (exe in the tooltip; "Looking for apps with sound…" / "No app is playing sound."; a step's list runs them on with no hairline), footer *Browse…*. Icon column 20 px.
- Volume overlay (`VolumeLook` on `Surface::Pill` glass; replaces the status pill for volume changes): 24 px right of the cursor and centred on it (left of it when the right edge would be cut off), inside the work area, where it first showed while it stays.
  - click-through, never focused, topmost. In 140 ms (opacity and scale .96 → 1; text only fades), the level moves in 120 ms ease-out, fades out in 200 ms `overlayMs` (900 ms) after the last change; a change while fading brings it back without the scale. A different look or player icon makes the glass anew.
  - *Round*: an 88 px circle; with a player icon, a 40 px circle 10 px to its left holding the icon at 22 px. Level = 9 px ring radius 37, the accent `#eeeae3`, round caps, from 12 o'clock clockwise, no track. Inside: Iconoir speaker 24 px stroke 1.5 t1 (sound-off muted or 0, sound-low under 50, sound-high from 50), the level 3 px under it, 12 / 600. Muted: ring white 28 %, speaker and number t3.
  - The level number is in Geist's proportional figures (Slint can't turn on `tnum`), so its width moves a little as it changes.
  - *Bar*: a 40 × 248 capsule; fill the accent from the bottom, level % tall, clipped by the capsule, its top row lightened by white 30 %; level 12 / 600 16 px from the top; player icon 20 px 12 px from the bottom (the Windows volume: sound-high at 16 px). Text and glyph t1 on glass, on-accent `#141311` over the fill (drawn twice, the dark copy clipped to the fill). Muted: no fill, sound-off 16 px t3 for the number.
- Song (`SongView` on its own `Surface::Pill` glass; `pure::volume_parts` places it): beside the volume look, 8 px from it, on its left when the overlay is on the cursor's left (after play / pause or a track change alone, where the volume would be).
  - Placement keeps volume + song inside the work area. Title 13 / 600 t1, artist 12 / 500 t2, one line each, elided; progress 2 px, track white 14 %, played in the accent (muted white 28 %). No art: the player's icon on a white 9 % tile. A new look, player icon or song shape (its look; a tray's art or not) makes the glass anew. Its text comes out the tick after its glass (`VolumeView.opened`).
  - *Pill*: 268 × 56, radius 28, centred on the round or the bar; art a 40 px circle 8 px in (no art: icon 22 px, 20 beside the bar); the round's player circle goes (the pill names the player). Glass: from a 56 px circle at the volume's side to its width in 220 ms after 60 ms (`Comp::frames` on `pure::EASE`); text unclips with it and fades in over the last 120 ms.
  - *Card*: 304 × 88, radius 28, in the volume look's place (round or bar); art 64 px radius 16, 12 px in (no art: icon 32 px); text from x 88, its top and the level row's foot lined up with the art's.
    - Title 14 / 600; the level row: speaker 16 px, a 3 px line (level in the accent, muted white 28 %), the number 24 px right-aligned (t3 muted); after play / pause or a track change (`track`) the row is the played share instead, a 2 px line across the text column (no length: none). No divider.
    - Play / pause took effect (`song-glyph*`): Iconoir `play` or `pause` 16 px t1, filled, on a 32 px `over-thumb` round in the art's middle, in over 140 ms (none with reduce-motion), out with the card; only the card has it. In and out as the volume. It is also the Card volume look.
  - *Tray*: 184 × 248, radius 20, art 160 px radius 8, text 12 px under it, progress on the bottom padding line; no art: 184 × 64, text and line only. Bottom-aligned with the bar, centred on the round (the round keeps its player circle). Slides 24 px out from behind the volume, clear → in place, 240 ms after 80 ms, its text cut at its own edge. The card has no cross-fade on a new song: the text changes at once.

## Rules
- **N21** A player with no sound changes nothing (now playing's and `system`'s track keys aside) and never falls back to another target; `change_volume` reports the miss.
- Never call Core Audio or GSMTC on the UI thread. They run on the `media` worker or the pill's worker, icons too (`SHDefExtractIconW`).
- **N22** Read `media.player` only through `pure::media_player`. `store.rs`, `media.rs` and `normPlayer` in `state.js` must agree.
- **N70** Never log a song's title, artist or art: the volume log line names only the player and target, and `Song`'s `Debug` leaves them out. Read the media session and decode art on the worker, never the UI thread.
- **T13** The `media` worker sums queued notches into one change; keep that when touching `media::volume`.
- DDC/CI: `GetMonitorBrightness`, else VCP 0x10 (`ddc_read`, `pure::ddc_level`), never `GetMonitorCapabilities` first: a monitor whose capabilities string Windows can't parse fails it yet answers both, and that string takes up to a second. `cargo test brightness_probe -- --ignored --nocapture` prints each screen's way and timings.
- Never call DDC/CI or WMI on the UI or hook thread (50 ms to 1 s a monitor): the `brightness` worker or the pill's.
- **P1** Volume lookups snapshot every process (`Procs::take`) and every active output; keep them off the hook thread and cache only icons.
- **B13** The output switch calls undocumented `IPolicyConfig` (`media.rs` `policy`, `SetDefaultEndpoint`), declared by hand in its Windows 7-11 vtable order: a slot added or moved breaks it.

## Related
- [hotkeys-and-gestures](hotkeys-and-gestures.md) — the held trigger, `Wheel`, `take_scrolled`
- [native-ui](native-ui.md) — `App`, `Surface::Pill` glass, the sound worker
- [steps](steps.md) — the `media` step's fields; [design-core](design-core.md) — dropdown, segmented, slider, key chips
