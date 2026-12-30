// Media keys and volume for a media step's own player (step.player) or the default player Settings picks, `media.player` (the wheel always uses
// that one), both read by pure::media_player: "now-playing" (the app Windows shows as playing),
// "system" (the default output's own volume) or an exe file name. Only Windows, never a player's own API: the volume
// through Core Audio's sessions on every active output, play / pause and tracks through Windows' media sessions
// (GSMTC), else the player's window, else the media keys. Everything is looked up on each call (nothing kept from
// an earlier one; each COM object is released as it goes out of scope). A volume change goes back as CoreMsg::Volume,
// a player without sound as CoreMsg::Hud: never another target in its place. Also the media step's mic (the default
// microphone's mute) and output (the default output) and Settings' list of outputs.

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use windows::{
    core::{w, Interface, BOOL, GUID, HSTRING, PCWSTR, PWSTR},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as MediaSession, GlobalSystemMediaTransportControlsSessionManager as MediaSessions,
        GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProperties, GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME, HANDLE, HWND, LPARAM, PROPERTYKEY, S_OK, WPARAM},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPRGBA, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone,
            WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
        },
        Media::Audio::{
            eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive, AudioSessionStateExpired, EDataFlow,
            Endpoints::{IAudioEndpointVolume, IAudioMeterInformation},
            IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        Storage::{
            FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
            Packaging::Appx::GetApplicationUserModelId,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                StructuredStorage::{PropVariantClear, PropVariantToBSTR},
                CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ,
            },
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
            Threading::{GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Input::KeyboardAndMouse::{
                SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
                VK_MEDIA_PREV_TRACK,
            },
            Shell::SHDefExtractIconW,
            WindowsAndMessaging::{
                DestroyIcon, EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, GWL_STYLE, HICON,
                WM_APPCOMMAND, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
            },
        },
    },
};

use super::{hook, send, spawn_job, CoreMsg};
use crate::pure;

// WM_APPCOMMAND's command, in lParam's high word
const APPCOMMAND_NEXT: isize = 11 << 16;
const APPCOMMAND_PREVIOUS: isize = 12 << 16;
const APPCOMMAND_PLAY_PAUSE: isize = 14 << 16;

// media.player as read
#[derive(Clone)]
enum Player {
    NowPlaying,
    System,
    Exe(String), // lowercase file name
}

// `own`: a media step's own player (step.player); none or "" is the default player, media.player
fn player(settings: &Value, own: &Value) -> Player {
    let own = own.as_str().filter(|p| !p.trim().is_empty());
    let p = pure::media_player(own.unwrap_or_else(|| settings["media"]["player"].as_str().unwrap_or("")));
    match p.as_str() {
        "now-playing" => Player::NowPlaying,
        "system" => Player::System,
        _ => Player::Exe(p),
    }
}

impl Player {
    fn label(&self) -> &str {
        match self {
            Player::NowPlaying => "now playing",
            Player::System => "system",
            Player::Exe(exe) => exe,
        }
    }
}

// A volume change as done, for the volume overlay (App::volume): the level (0–100), muted, and whose: the matched
// process's image path, None for the Windows volume; that exe's icon at the size the overlay draws it; the song its
// media session has (media.showSong). `session`: the target is the player's media session's app (an exe's own; now
// playing: Windows' current session matched it, not the loudest-sound fallback), so its song is the one changed.
// `track`: play / pause or a track change, so the song shows alone (no volume look). `played`: play / pause took effect,
// the card's glyph: playing now (play) or paused (pause).
#[derive(Clone, Debug)]
pub struct Volume {
    pub level: i32,
    pub muted: bool,
    pub target: Option<String>,
    pub icon: Option<SharedPixelBuffer<Rgba8Pixel>>,
    pub song: Option<Song>,
    session: bool,
    pub track: bool,
    pub played: Option<bool>,
}

impl Volume {
    // A level alone: the brightness wheel's, which the volume overlay draws
    pub fn bare(level: i32) -> Self {
        Volume { level, muted: false, target: None, icon: None, song: None, session: false, track: false, played: None }
    }
}

// The song with the volume overlay: its title and artist, the played share of its timeline (None: no length), its art
// as the look draws it (premultiplied, its corners cut round) and whether it plays (else paused). Never logged: its
// Debug leaves the text out.
#[derive(Clone)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub progress: Option<f32>,
    pub art: Option<SharedPixelBuffer<Rgba8Pixel>>,
    pub playing: bool,
}

impl Song {
    // A track change's card before the player has the new track's title: no text, no art
    fn blank() -> Song {
        Song { title: String::new(), artist: String::new(), progress: None, art: None, playing: false }
    }
}

impl std::fmt::Debug for Song {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Song").field("progress", &self.progress).field("art", &self.art.is_some()).finish_non_exhaustive()
    }
}

// What the volume overlay draws: media.volumeLook "bar" (else round) and, with media.showSong, media.songLook
#[derive(Clone, Copy)]
struct Look {
    bar: bool,
    song: Option<pure::SongLook>,
}

fn look(settings: &Value) -> Look {
    let m = &settings["media"];
    let (bar, song) = pure::media_look(m["volumeLook"].as_str(), m["showSong"].as_bool(), m["songLook"].as_str());
    Look { bar, song }
}

impl Look {
    // The player's icon, logical px: the bar draws it at 20, the round (and a pill without art) at 22, a song card's
    // tile without art at 32
    fn icon(self, song: bool) -> f32 {
        match self.song {
            Some(pure::SongLook::Card) if song => 32.0,
            _ if self.bar => 20.0,
            _ => 22.0,
        }
    }
}

enum Change {
    By(i32), // percent
    Mute,    // toggled
}

// Why a volume change had no target
enum Miss {
    Silent,
    NoDevice,
}

// The wheel while a ring trigger is held: +1 / -1 notch (more: that many), the default player's. From any thread; the
// tick plays at once, the change itself runs on the media worker, the notches that came in meanwhile as one change.
pub fn volume(notches: i32, settings: &Value) {
    tick(settings);
    let mut change = (notches * volume_step(settings), player(settings, &Value::Null), look(settings));
    static WORKER: Mutex<Option<mpsc::Sender<(i32, Player, Look)>>> = Mutex::new(None);
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(w) = worker.as_ref() {
        match w.send(change) {
            Ok(()) => return,
            Err(e) => change = e.0,
        }
    }
    // None yet, or it ended (a panic): a new one
    let (tx, rx) = mpsc::channel::<(i32, Player, Look)>();
    let started = spawn_job("media", move || {
        with_com(|| {
            while let Ok((mut delta, mut player, mut look)) = rx.recv() {
                for (d, p, l) in rx.try_iter() {
                    delta += d;
                    (player, look) = (p, l);
                }
                report(change_volume(&player, Change::By(delta)), look, &player);
            }
        })
    });
    if started && tx.send(change).is_ok() {
        *worker = Some(tx);
    }
}

// The media step's action, on the run's worker: "playpause", "next", "previous", "volup", "voldown", "mute", "volume"
// (by `by` percent; 0 only reads it); any other does nothing. `own`: the step's player. A volume action
// gives its new level and whether it's muted; Err: the miss (no player, no sound, no audio device), which the status
// pill says. `quiet` (a dial's run: its pill shows the level): no overlay and no status pill (engine miss_hud says a
// turn's miss)
pub fn action(action: &str, own: &Value, settings: &Value, by: i32, quiet: bool) -> Result<Option<(i32, bool)>, String> {
    let player = player(settings, own);
    let pressed = |t: Track| {
        let r = track(t, &player, look(settings), quiet);
        if let (Err(text), false) = (&r, quiet) {
            send(CoreMsg::Hud { text: text.clone(), ms: 1500 });
        }
        r.map(|()| None)
    };
    let change = match action {
        // A tap that ends a scroll must not toggle playback
        "playpause" if hook::take_scrolled() => return Ok(None),
        "playpause" => return pressed(Track::PlayPause),
        "next" => return pressed(Track::Next),
        "previous" => return pressed(Track::Previous),
        "volup" => Change::By(volume_step(settings)),
        "voldown" => Change::By(-volume_step(settings)),
        "volume" => Change::By(by),
        "mute" => Change::Mute,
        _ => return Ok(None),
    };
    if !matches!(change, Change::By(0)) {
        tick(settings);
    }
    let r = with_com(|| change_volume(&player, change));
    let level = r.as_ref().map(|v| Some((v.level, v.muted))).map_err(String::clone);
    if !quiet {
        report(r, look(settings), &player);
    }
    level
}

// What Try it says the step acts on
pub fn dry_target(settings: &Value, own: &Value, volume: bool) -> String {
    match player(settings, own) {
        Player::Exe(exe) => pure::player_name(&exe),
        Player::System if volume => "the Windows volume".into(),
        _ => "the playing app".into(),
    }
}

// media.volumeStep: percent per notch (default 3)
fn volume_step(settings: &Value) -> i32 {
    let v = &settings["media"]["volumeStep"];
    let n = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(3.0);
    n.round().clamp(0.0, 100.0) as i32
}

// media.volumeSound, one per volume change asked for: sound.rs plays only the latest and cuts off the one playing, so a
// fast scroll restarts it instead of stacking up
fn tick(settings: &Value) {
    if let Some(s) = crate::sound::of(&settings["media"]["volumeSound"]) {
        crate::sound::play(s);
    }
}

pub(super) fn with_com<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        // A thread that's already in another apartment keeps it (and COM works there)
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let r = f();
        if com {
            CoUninitialize();
        }
        r
    }
}

// The player's icon and the song's art are made at the scale of the monitor under the cursor (where the overlay shows).
// The Windows volume, or a now-playing target that isn't Windows' current session's app, has no song: only its level.
fn report(r: Result<Volume, String>, look: Look, player: &Player) {
    match r {
        Ok(v) => {
            CHANGES.fetch_add(1, Ordering::Relaxed);
            send(CoreMsg::Volume(dress(v, look, player)))
        }
        Err(text) => send(CoreMsg::Hud { text, ms: 1500 }),
    }
}

// The overlay's song and player icon
fn dress(mut v: Volume, look: Look, player: &Player) -> Volume {
    let scale = crate::win::cursor_monitor().1;
    v.song = look.song.filter(|_| v.session).and_then(|l| song(player, l, scale));
    let px = (look.icon(v.song.is_some()) * scale).round() as u32;
    v.icon = v.target.as_deref().and_then(|t| player_icon(t, px));
    v
}

// Volume changes shown (report): a track's card stops following its song once one comes, so the level stays in view
static CHANGES: AtomicU64 = AtomicU64::new(0);
// Track cards begun (track_card): a later press's card takes over from one still following
static TRACKS: AtomicU64 = AtomicU64::new(0);

// After play / pause, next or previous: the song alone, at once with what the player's media session has, then in place
// as the player sets the new track's title and art (read every SONG_POLL for SONG_FOLLOW). The press went to the media
// session, so its song shows whichever the player (the Windows volume too). `before`: next / previous, the title before
// the press; while the session still has it (until SONG_SAME: the same track again) the card shows no text, never the
// old song; a tray waits SONG_ART for the art instead (its size changes with it). A card's line is the played share
// (Volume.track), not the level. The level and the player's icon (no art) are read once, after the first card. A volume
// change or a later press meanwhile ends it. `toggled`: play / pause, whether it played before (None: not known): the
// card follows until it knows what the press did (Volume.played, pure::played_glyph, timed from `pressed`). false: no
// song to show (Show song off, nothing playing within SONG_NONE).
fn track_card(look: Look, player: &Player, before: Option<String>, toggled: Option<Option<bool>>, pressed: Instant) -> bool {
    let Some(song_look) = look.song else { return false };
    let tray = song_look == pure::SongLook::Tray;
    let scale = crate::win::cursor_monitor().1;
    let start = Instant::now();
    let changes = CHANGES.load(Ordering::Relaxed);
    let me = TRACKS.fetch_add(1, Ordering::Relaxed) + 1;
    let mut first = None;
    let mut v = Volume::bare(0);
    v.track = true;
    let read = |v: &mut Volume| {
        if let Ok(r) = change_volume(player, Change::By(0)) {
            (v.level, v.muted) = (r.level, r.muted);
            v.icon = r.target.as_deref().and_then(|t| player_icon(t, (look.icon(true) * scale).round() as u32));
        }
    };
    let mut level = false;
    let mut sent: Option<(String, String, bool, Option<bool>)> = None;
    loop {
        let since = start.elapsed();
        let now = song(player, song_look, scale);
        let has = now.is_some();
        let (played, known) = match (toggled, now.as_ref()) {
            (Some(was), Some(s)) => {
                let first = *first.get_or_insert(s.playing);
                pure::played_glyph(was, first, s.playing, pressed.elapsed().as_millis() as u64, SONG_SETTLED.as_millis() as u64)
            }
            _ => (None, toggled.is_none()),
        };
        let fresh = now.filter(|s| pure::track_title_is_new(before.as_deref(), &s.title, since.as_millis() as u64, SONG_SAME.as_millis() as u64));
        let done = (fresh.as_ref().is_some_and(|s| s.art.is_some()) && known) || since >= SONG_FOLLOW;
        let show = match fresh {
            Some(s) if tray && s.art.is_none() && sent.is_none() && since < SONG_ART => None,
            Some(s) => Some(s),
            None => (has && !tray && sent.is_none()).then(Song::blank),
        };
        if CHANGES.load(Ordering::Relaxed) != changes || TRACKS.load(Ordering::Relaxed) != me {
            return true;
        }
        match show {
            Some(s) if sent.as_ref().is_none_or(|(t, a, art, p)| (t, a, *art, *p) != (&s.title, &s.artist, s.art.is_some(), played)) => {
                sent = Some((s.title.clone(), s.artist.clone(), s.art.is_some(), played));
                v.song = Some(s);
                v.played = played;
                send(CoreMsg::Volume(v.clone()));
            }
            None if sent.is_none() && !has && since >= SONG_NONE => return false,
            _ => {}
        }
        if sent.is_none() {
            if done {
                return false;
            }
            std::thread::sleep(SONG_POLL);
            continue;
        }
        if !level {
            level = true;
            read(&mut v);
            if v.icon.is_some() {
                send(CoreMsg::Volume(v.clone()));
            }
        }
        if done {
            return true;
        }
        std::thread::sleep(SONG_POLL);
    }
}

// An exe's own icon, px square, as RGBA; cached by path and size, a miss too. None: only the exe's name is known (its
// process couldn't be opened) or the file has no icon.
fn player_icon(path: &str, px: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    type Cached = (String, u32, Option<SharedPixelBuffer<Rgba8Pixel>>);
    static ICONS: Mutex<Vec<Cached>> = Mutex::new(Vec::new());
    if !Path::new(path).is_absolute() || px == 0 {
        return None;
    }
    if let Some((_, _, icon)) = ICONS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(p, s, _)| p == path && *s == px) {
        return icon.clone();
    }
    let icon = unsafe { exe_icon(path, px) };
    let mut cache = ICONS.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= 32 {
        cache.clear(); // players that come and go: the next changes make what they use
    }
    cache.push((path.to_string(), px, icon.clone()));
    icon
}

// SHDefExtractIconW scales the exe's nearest icon to px (Store apps' exes under WindowsApps too); WIC turns it into RGBA
unsafe fn exe_icon(path: &str, px: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let mut icon = HICON::default();
    SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut icon), None, px).ok().ok()?;
    if icon.is_invalid() {
        return None;
    }
    let pixels = with_com(|| {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let bitmap = f.CreateBitmapFromHICON(icon).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        bitmap.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let rgba = f.CreateFormatConverter().ok()?;
        rgba.Initialize(&bitmap, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
        rgba.CopyPixels(std::ptr::null(), w * 4, buf.make_mut_bytes()).ok()?;
        Some(buf)
    });
    let _ = DestroyIcon(icon);
    pixels
}

// One volume change for the player, logged; Err: the HUD's text
fn change_volume(player: &Player, change: Change) -> Result<Volume, String> {
    let what = match change {
        Change::By(d) => format!("{d:+}%"),
        Change::Mute => "mute".into(),
    };
    let r = unsafe {
        match player {
            Player::System => system_volume(&change),
            _ => app_volume(player, &change),
        }
    };
    match r {
        Ok(v) => {
            let muted = if v.muted { ", muted" } else { "" };
            let target = v.target.as_deref().and_then(pure::exe_name).unwrap_or_else(|| "system".into());
            crate::log(&format!("volume {what}: {} → {target}: {}%{muted}", player.label(), v.level));
            Ok(v)
        }
        Err(Miss::Silent) => {
            crate::log(&format!("volume {what}: {}: no audio session", player.label()));
            Err(not_playing(player))
        }
        Err(Miss::NoDevice) => {
            crate::log(&format!("volume {what}: {}: no audio device", player.label()));
            Err("Volume · no audio device".into())
        }
    }
}

// The status pill's words for a player with no sound
fn not_playing(player: &Player) -> String {
    match player {
        Player::Exe(exe) => format!("{} isn't playing", pure::player_name(exe)),
        _ => "Nothing is playing".into(),
    }
}

// The default output's own volume (the system volume)
unsafe fn system_volume(change: &Change) -> Result<Volume, Miss> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| Miss::NoDevice)?;
    let ep: IAudioEndpointVolume = en.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| d.Activate(CLSCTX_ALL, None)).map_err(|_| Miss::NoDevice)?;
    let cur = ep.GetMasterVolumeLevelScalar().map_err(|_| Miss::NoDevice)?;
    let muted = ep.GetMute().map_err(|_| Miss::NoDevice)?.as_bool();
    let _ = match change {
        Change::By(0) => Ok(()), // a dial's read
        Change::By(d) => ep.SetMasterVolumeLevelScalar(level(cur, *d), std::ptr::null()),
        Change::Mute => ep.SetMute(!muted, std::ptr::null()),
    };
    let now = ep.GetMasterVolumeLevelScalar().unwrap_or(cur);
    Ok(Volume {
        level: percent(now),
        muted: ep.GetMute().map_or(muted, |m| m.as_bool()),
        target: None,
        icon: None,
        song: None,
        session: false,
        track: false,
        played: None,
    })
}

// Every session of the player: all set to the same level, the loudest one's level read
unsafe fn app_volume(player: &Player, change: &Change) -> Result<Volume, Miss> {
    let all = sessions()?;
    let procs = Procs::take();
    let (mine, session): (Vec<&Session>, bool) = match player {
        Player::Exe(exe) => (all.iter().filter(|s| procs.chain(s.pid).into_iter().any(|p| procs.exe(p) == exe)).collect(), true),
        _ => now_playing(&all, &procs),
    };
    let peaks: Vec<(f32, bool)> = mine.iter().map(|s| (s.peak(), s.active)).collect();
    let first = mine.get(pure::loudest(&peaks).ok_or(Miss::Silent)?).ok_or(Miss::Silent)?;
    let main: ISimpleAudioVolume = first.control.cast().map_err(|_| Miss::Silent)?;
    let cur = main.GetMasterVolume().map_err(|_| Miss::Silent)?;
    let muted = main.GetMute().map_err(|_| Miss::Silent)?.as_bool();
    for v in mine.iter().filter(|_| !matches!(change, Change::By(0))).filter_map(|s| s.control.cast::<ISimpleAudioVolume>().ok()) {
        let _ = match change {
            Change::By(d) => v.SetMasterVolume(level(cur, *d), std::ptr::null()),
            Change::Mute => v.SetMute(!muted, std::ptr::null()),
        };
    }
    let now = main.GetMasterVolume().unwrap_or(cur);
    let muted = main.GetMute().map_or(muted, |m| m.as_bool());
    let target = image_of(first.pid).unwrap_or_else(|| procs.exe(first.pid).to_string());
    Ok(Volume { level: percent(now), muted, target: Some(target), icon: None, song: None, session, track: false, played: None })
}

// Now playing: the sessions of the app Windows shows as playing (its media session's app id), else (an id that names
// no process, as Firefox's hash) the loudest sound playing. An app that is found but has no sound (Spotify playing on
// a phone) is a miss, never another app's volume. true: they are the media session's app's.
fn now_playing<'a>(all: &'a [Session], procs: &Procs) -> (Vec<&'a Session>, bool) {
    if let Some(aumid) = current_aumid() {
        let is_it = |pid: u32| {
            let (image, package) = identity(pid);
            pure::aumid_is(&aumid, image.as_deref().unwrap_or(procs.exe(pid)), package.as_deref())
        };
        let mine: Vec<&Session> = all.iter().filter(|s| procs.chain(s.pid).into_iter().any(is_it)).collect();
        if !mine.is_empty() || procs.0.keys().any(|pid| is_it(*pid)) {
            return (mine, true);
        }
    }
    let playing: Vec<(&Session, f32)> = all.iter().filter(|s| s.active).map(|s| (s, s.peak())).filter(|(_, p)| *p > 0.0).collect();
    let peaks: Vec<(f32, bool)> = playing.iter().map(|(_, p)| (*p, true)).collect();
    (pure::loudest(&peaks).map(|i| vec![playing[i].0]).unwrap_or_default(), false)
}

fn level(cur: f32, delta_pct: i32) -> f32 {
    (cur + delta_pct as f32 / 100.0).clamp(0.0, 1.0)
}

fn percent(level: f32) -> i32 {
    (level * 100.0).round() as i32
}

// An app's audio session
struct Session {
    control: IAudioSessionControl2,
    pid: u32,
    active: bool, // playing (a stream open), not just there
}

impl Session {
    fn peak(&self) -> f32 {
        unsafe { self.control.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0) }
    }
}

// Every app's audio session on every active output (a player can play on another than the default); no system
// sounds, none that has expired. Err: no active output at all, so a player's miss isn't taken for silence
unsafe fn sessions() -> Result<Vec<Session>, Miss> {
    let mut out = Vec::new();
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| Miss::NoDevice)?;
    let devices = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(|_| Miss::NoDevice)?;
    let count = devices.GetCount().unwrap_or(0);
    if count == 0 {
        return Err(Miss::NoDevice);
    }
    for d in 0..count {
        let Ok(manager) = devices.Item(d).and_then(|dev| dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
        let Ok(list) = manager.GetSessionEnumerator() else { continue };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(control) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if control.IsSystemSoundsSession() == S_OK {
                continue;
            }
            let (Ok(pid), Ok(state)) = (control.GetProcessId(), control.GetState()) else { continue };
            if pid != 0 && state != AudioSessionStateExpired {
                out.push(Session { control, pid, active: state == AudioSessionStateActive });
            }
        }
    }
    Ok(out)
}

// Every process's parent and exe file name (lowercase), from one Toolhelp snapshot
struct Procs(HashMap<u32, (u32, String)>);

impl Procs {
    fn take() -> Procs {
        let mut all = HashMap::new();
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                let mut more = Process32FirstW(snap, &mut e).is_ok();
                while more {
                    let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    all.insert(e.th32ProcessID, (e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
                    more = Process32NextW(snap, &mut e).is_ok();
                }
                let _ = CloseHandle(snap);
            }
        }
        Procs(all)
    }

    fn exe(&self, pid: u32) -> &str {
        self.0.get(&pid).map_or("", |(_, exe)| exe)
    }

    // The process and, when it is only a host playing for another app (WebView2), the app above it. Not any ancestor:
    // an app started from Explorer or Chrome is their child but not theirs. A parent created after the child is an
    // ended parent's reused id, so the walk stops there.
    fn chain(&self, pid: u32) -> Vec<u32> {
        let mut out = vec![pid];
        let (mut child, mut born) = (pid, created(pid));
        while HOSTS.contains(&self.exe(child)) && out.len() < 8 {
            let Some(&(parent, _)) = self.0.get(&child) else { break };
            let parent_born = created(parent);
            if parent == 0 || parent == child || matches!((parent_born, born), (Some(p), Some(c)) if p > c) {
                break;
            }
            out.push(parent);
            (child, born) = (parent, parent_born);
        }
        out
    }
}

// Processes that play for the app that started them
const HOSTS: &[&str] = &["msedgewebview2.exe"];

// A process's start time (FILETIME ticks)
fn created(pid: u32) -> Option<u64> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let [mut c, mut e, mut k, mut u] = [FILETIME::default(); 4];
        let ok = GetProcessTimes(process, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(process);
        ok.then_some((c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
    }
}

fn image_of(pid: u32) -> Option<String> {
    identity(pid).0
}

// A process's image path and, for a packaged app, its app id
fn identity(pid: u32) -> (Option<String>, Option<String>) {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (None, None) };
        let r = (image(process), package_id(process));
        let _ = CloseHandle(process);
        r
    }
}

unsafe fn image(process: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

pub(crate) unsafe fn package_id(process: HANDLE) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    if GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr()))) != ERROR_SUCCESS {
        return None;
    }
    let id = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
    let id = id.trim_end_matches('\0');
    (!id.is_empty()).then(|| id.to_string())
}

// Windows' media sessions (GSMTC); its async call is waited for here, on a worker
fn media_sessions() -> Option<MediaSessions> {
    MediaSessions::RequestAsync().ok()?.join().ok()
}

fn current_aumid() -> Option<String> {
    let id = media_sessions()?.GetCurrentSession().ok()?.SourceAppUserModelId().ok()?.to_string();
    (!id.is_empty()).then_some(id)
}

// An exe player's media session: its app id names the exe (an unpackaged app) or is a running copy's package id (a
// Store app)
fn session_of(m: &MediaSessions, exe: &str) -> Option<MediaSession> {
    let sessions = m.GetSessions().ok()?;
    let mut packages: Option<Vec<String>> = None;
    for i in 0..sessions.Size().ok()? {
        let Ok(s) = sessions.GetAt(i) else { continue };
        let Ok(aumid) = s.SourceAppUserModelId().map(|a| a.to_string()) else { continue };
        if pure::aumid_is(&aumid, exe, None) {
            return Some(s);
        }
        let packages = packages.get_or_insert_with(|| {
            let procs = Procs::take();
            procs.0.iter().filter(|(_, (_, e))| e == exe).filter_map(|(pid, _)| identity(*pid).1).collect()
        });
        if packages.iter().any(|p| p.eq_ignore_ascii_case(&aumid)) {
            return Some(s);
        }
    }
    None
}

// The song the player's media session has, playing or paused (now playing: Windows' current session; an exe: the one
// that names it), with its art at the look's size × `scale`. Nothing else, or no answer within SONG_WAIT: no song, the
// volume overlay alone.
fn song(player: &Player, look: pure::SongLook, scale: f32) -> Option<Song> {
    let by = Instant::now() + SONG_WAIT;
    with_com(|| {
        let m = media_sessions()?;
        let s = match player {
            Player::Exe(exe) => session_of(&m, exe),
            _ => m.GetCurrentSession().ok(),
        }?;
        let status = s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()?;
        if status != PlaybackStatus::Playing && status != PlaybackStatus::Paused {
            return None;
        }
        let props = wait(s.TryGetMediaPropertiesAsync().ok()?, by)?;
        let title = props.Title().ok()?.to_string();
        if title.trim().is_empty() {
            return None;
        }
        let artist = props.Artist().map(|a| a.to_string()).unwrap_or_default();
        let progress = s.GetTimelineProperties().ok().and_then(|t| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_nanos() / 100 + 116_444_736_000_000_000; // since 1601
            let (start, end, at) = (t.StartTime().ok()?.Duration, t.EndTime().ok()?.Duration, t.Position().ok()?.Duration);
            pure::song_progress(start, end, at, t.LastUpdatedTime().ok()?.UniversalTime, now as i64, status == PlaybackStatus::Playing)
        });
        let (side, radius) = look.art();
        let px = (side * scale).round() as u32;
        let id = s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
        let art = song_art(&props, (id, title.clone(), artist.clone(), px, (radius * scale).round() as u32), by);
        Some(Song { title, artist, progress, art, playing: status == PlaybackStatus::Playing })
    })
}

// How long a volume change waits for its song: a hung player's stream must not hold the media worker (and every notch
// after it)
const SONG_WAIT: Duration = Duration::from_millis(300);
// After play / pause or a track change, the song is read again every SONG_POLL for SONG_FOLLOW (a player sets the new
// track's title and art a moment after the press); a title still the old one after SONG_SAME is the track's own (before
// the card's 900 ms hold ends). No song by SONG_NONE: the status pill says what was done. A tray's first wait for art.
const SONG_POLL: Duration = Duration::from_millis(40);
const SONG_FOLLOW: Duration = Duration::from_millis(2000);
const SONG_SAME: Duration = Duration::from_millis(600);
const SONG_NONE: Duration = Duration::from_millis(300);
const SONG_ART: Duration = Duration::from_millis(300);
// A media key Rondell only saw: a state still the first one read this long after the press shows as it is (a change
// later corrects it)
const SONG_SETTLED: Duration = Duration::from_millis(250);

// A WinRT async call's result, waited for until `by` (polled on this worker), else cancelled
pub(super) fn wait<T: windows_core::RuntimeType + 'static>(op: windows_future::IAsyncOperation<T>, by: Instant) -> Option<T> {
    loop {
        match op.Status().ok()? {
            windows_future::AsyncStatus::Started if Instant::now() < by => std::thread::sleep(Duration::from_millis(2)),
            windows_future::AsyncStatus::Completed => return op.GetResults().ok(),
            _ => {
                let _ = op.Cancel();
                return None;
            }
        }
    }
}

// A track's art; cached by (app id, title, artist, px, radius px). A miss isn't kept: players often set the art a
// moment after the track. A station that changes art under one title keeps the first until 4 others push it out.
type ArtKey = (String, String, String, u32, u32);

fn song_art(props: &MediaProperties, key: ArtKey, by: Instant) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    type Cached = (ArtKey, SharedPixelBuffer<Rgba8Pixel>);
    static ART: Mutex<Vec<Cached>> = Mutex::new(Vec::new());
    if let Some((_, art)) = ART.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key) {
        return Some(art.clone());
    }
    let art = unsafe { art_pixels(props, key.3, key.4 as f32, by) }?;
    let mut cache = ART.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= 4 {
        cache.remove(0);
    }
    cache.push((key, art.clone()));
    Some(art)
}

// The session's thumbnail (a JPEG or PNG in a stream) decoded by WIC, premultiplied, through pure::song_art
unsafe fn art_pixels(props: &MediaProperties, px: u32, radius: f32, by: Instant) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let stream = wait(props.Thumbnail().ok()?.OpenReadAsync().ok()?, by)?;
    let size = u32::try_from(stream.Size().ok()?).ok().filter(|n| (1..=16 << 20).contains(n))?;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let n = wait(reader.LoadAsync(size).ok()?, by)?;
    let mut bytes = vec![0u8; n as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let ws = f.CreateStream().ok()?;
    ws.InitializeFromMemory(&bytes).ok()?;
    let frame = f.CreateDecoderFromStream(&ws, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    let (mut w, mut h) = (0u32, 0u32);
    frame.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let rgba = f.CreateFormatConverter().ok()?;
    rgba.Initialize(&frame, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    rgba.CopyPixels(std::ptr::null(), w * 4, &mut buf).ok()?;
    let (art, w, h) = pure::song_art(&buf, w, h, px, radius);
    Some(SharedPixelBuffer::clone_from_slice(&art, w, h))
}

#[derive(Clone, Copy)]
enum Track {
    PlayPause,
    Next,
    Previous,
}

// To the player's media session (now playing and the Windows volume: Windows' current one), else to an exe player's
// window, else as a media key. The song card shows alone (track_card); the status pill says what only with no song
// (track_said). Now playing and the Windows volume always send the key: a paused player with no media session (VLC 3,
// foobar2000) resumes on it. Err: an exe player with nothing to press it to (N21): no media session, no window and no
// sound from it; the key would go to whatever player Windows picks.
fn track(t: Track, player: &Player, look: Look, quiet: bool) -> Result<(), String> {
    let (command, key, text) = match t {
        Track::PlayPause => (APPCOMMAND_PLAY_PAUSE, VK_MEDIA_PLAY_PAUSE, "Play / Pause"),
        Track::Next => (APPCOMMAND_NEXT, VK_MEDIA_NEXT_TRACK, "Next track"),
        Track::Previous => (APPCOMMAND_PREVIOUS, VK_MEDIA_PREV_TRACK, "Previous track"),
    };
    let done = with_com(|| {
        let session = media_sessions().and_then(|m| match player {
            Player::Exe(exe) => session_of(&m, exe),
            _ => m.GetCurrentSession().ok(),
        });
        if let (None, Player::Exe(exe)) = (&session, player) {
            if main_window(exe).is_none() && unsafe { app_volume(player, &Change::By(0)) }.is_err() {
                return None;
            }
        }
        // Next / previous: the title before, so the card never shows it as the new track's
        let before = session.as_ref().filter(|_| !quiet && look.song.is_some() && !matches!(t, Track::PlayPause)).map(|s| {
            let props = s.TryGetMediaPropertiesAsync().ok().and_then(|op| wait(op, Instant::now() + SONG_WAIT));
            props.and_then(|p| p.Title().ok()).map(|t| t.to_string()).unwrap_or_default()
        });
        // Play / pause: whether it played, so the card shows what the press did once it took
        let was = session
            .as_ref()
            .filter(|_| !quiet && look.song.is_some() && matches!(t, Track::PlayPause))
            .and_then(|s| s.GetPlaybackInfo().ok()?.PlaybackStatus().ok())
            .map(|st| st == PlaybackStatus::Playing);
        // Previous twice: the first press only goes back to the start of the track
        let pressed = Instant::now();
        let presses = if matches!(t, Track::Previous) { 2 } else { 1 };
        for i in 0..presses {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(80));
            }
            if session.as_ref().is_some_and(|s| press(s, t)) {
                continue;
            }
            match player {
                Player::Exe(exe) => window_command(exe, command, key),
                _ => media_key(key),
            }
        }
        Some((before, was, pressed, session.is_some()))
    });
    let Some((before, was, pressed, session)) = done else {
        crate::log(&format!("media {text}: {}: nothing playing", player.label()));
        return Err(not_playing(player));
    };
    if !session {
        crate::log(&format!("media {text}: {}: no media session, media key", player.label()));
    }
    // a dial's run shows only its pill's level
    if quiet {
        return Ok(());
    }
    let hud = track_said(player, text, session);
    let toggled = matches!(t, Track::PlayPause).then_some(was);
    // Off the pill's worker (the next step needn't wait for the song)
    let player = player.clone();
    crate::core::spawn_job("song", move || {
        if !with_com(|| track_card(look, &player, before, toggled, pressed)) {
            send(CoreMsg::Hud { text: hud, ms: 1100 });
        }
    });
    Ok(())
}

// The status pill's words for a track press without a song card: the action, but with no media session at all (now
// playing, the Windows volume) the key went to nobody Windows knows of
fn track_said(player: &Player, text: &str, session: bool) -> String {
    match player {
        Player::Exe(exe) => format!("{} · {text}", pure::player_name(exe)),
        _ if !session => not_playing(player),
        _ => text.into(),
    }
}

// The keyboard's Play / Pause key (core/hook.rs passes it on; Windows gives it to its current media session): the card
// shows that session's song and what the key did, as after the media step's; nothing without a song (no status pill:
// Rondell didn't press it). `pressed`: when the hook saw it
pub fn key_played(settings: &Value, pressed: Instant) {
    let look = look(settings);
    crate::core::spawn_job("song", move || {
        with_com(|| track_card(look, &Player::NowPlaying, None, Some(None), pressed));
    });
}

// true: the player took it
fn press(s: &MediaSession, t: Track) -> bool {
    let op = match t {
        Track::PlayPause => s.TryTogglePlayPauseAsync(),
        Track::Next => s.TrySkipNextAsync(),
        Track::Previous => s.TrySkipPreviousAsync(),
    };
    op.and_then(|o| o.join()).unwrap_or(false)
}

// Settings' player picker: the apps with an audio session now, [{exe, name, icon}] by name (the program's own
// description, else its exe's stem; its icon a PNG data URL, null when it has none), and `icons` {exe: icon} for each
// exe in `want` (the picked players) that has no session now: a quiet player is still the trigger's and its row's
// icon, found from a running copy of it, else its App Paths entry
pub fn apps(want: &[String]) -> Value {
    let mut apps: Vec<(String, String, Option<String>)> = Vec::new();
    let mut icons = serde_json::Map::new();
    with_com(|| unsafe {
        for s in sessions().unwrap_or_default() {
            let Some(path) = image_of(s.pid) else { continue };
            let Some(exe) = pure::exe_name(&path) else { continue };
            if !apps.iter().any(|(e, _, _)| *e == exe) {
                let name = description(&path).unwrap_or_else(|| pure::player_name(&exe));
                apps.push((exe, name, icon_url(&path)));
            }
        }
        let quiet: Vec<&String> = want.iter().filter(|w| !apps.iter().any(|(e, _, _)| e == *w)).collect();
        let procs = (!quiet.is_empty()).then(Procs::take);
        for exe in quiet {
            let running = procs.as_ref().and_then(|p| p.0.iter().filter(|(_, (_, e))| e == exe).find_map(|(pid, _)| image_of(*pid)));
            if let Some(icon) = running.or_else(|| app_path(exe)).and_then(|path| icon_url(&path)) {
                icons.insert(exe.clone(), icon.into());
            }
        }
    });
    apps.sort_by_cached_key(|(e, n, _)| (n.to_lowercase(), e.clone()));
    let apps: Vec<Value> = apps.into_iter().map(|(exe, name, icon)| json!({"exe": exe, "name": name, "icon": icon})).collect();
    json!({"op": "mediaApps", "apps": apps, "icons": icons})
}

// The status pill's words for a mic or output that can't be had or changed
const NO_MIC: &str = "No microphone";
const NO_OUTPUT: &str = "No sound output";
const ONE_OUTPUT: &str = "Only one sound output";
const GONE_OUTPUT: &str = "That sound output isn't connected";
const NOT_SWITCHED: &str = "Couldn't switch the sound output";

// The media step's mic, on the run's worker: mutes or unmutes the default microphone (eCapture, eConsole). Ok: muted
// now. The status pill says "Mic off" / "Mic on" or the miss; `quiet` (a dial's run) shows nothing (engine miss_hud).
pub fn mic(quiet: bool) -> Result<bool, String> {
    let r = with_com(|| unsafe { toggle_mic() }).map_err(String::from);
    crate::log(&match &r {
        Ok(muted) => format!("mic: {}", if *muted { "muted" } else { "on" }),
        Err(miss) => format!("mic: {miss}"),
    });
    if !quiet {
        let text = r.as_ref().map_or_else(Clone::clone, |muted| (if *muted { "Mic off" } else { "Mic on" }).to_string());
        send(CoreMsg::Hud { text, ms: 1500 });
    }
    r
}

unsafe fn toggle_mic() -> Result<bool, &'static str> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| NO_MIC)?;
    let ep: IAudioEndpointVolume = en.GetDefaultAudioEndpoint(eCapture, eConsole).and_then(|d| d.Activate(CLSCTX_ALL, None)).map_err(|_| NO_MIC)?;
    let muted = ep.GetMute().map_err(|_| NO_MIC)?.as_bool();
    ep.SetMute(!muted, std::ptr::null()).map_err(|_| "Couldn't change the mic")?;
    Ok(ep.GetMute().map_or(!muted, |m| m.as_bool()))
}

// The media step's output, on the run's worker: makes `device` (an output's id; "" or "next": the active output after
// the default) Windows' default output for every role. A missing or inactive id changes nothing, never another output in
// its place (as N21). Ok: its name; the status pill says it or the miss, `quiet` as mic's. Names and ids aren't logged.
pub fn output(device: &str, quiet: bool) -> Result<String, String> {
    let r = with_com(|| unsafe { switch_output(device) }).map_err(String::from);
    let how = if is_next(device) { "next" } else { "by id" };
    crate::log(&format!("sound output {how}: {}", r.as_ref().map_or_else(String::as_str, |_| "switched")));
    if !quiet {
        send(CoreMsg::Hud { text: r.clone().unwrap_or_else(|miss| miss), ms: 1500 });
    }
    r
}

// What Try it names for an output step: None for the next one; an id's output by name (read only), else the miss
pub fn output_name(device: &str) -> Result<Option<String>, String> {
    if is_next(device) {
        return Ok(None);
    }
    let all = with_com(|| unsafe { endpoints(eRender) });
    let ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    let i = pick_output(&ids, None, device)?;
    Ok(Some(all[i].1.clone()))
}

fn is_next(device: &str) -> bool {
    device.is_empty() || device == "next"
}

// The output `want` names among `ids` (the active outputs, in Windows' order): an id as is; "" or "next" the one after
// `current` (the default), wrapping; with no default listed, the first. Err: the miss.
fn pick_output(ids: &[&str], current: Option<&str>, want: &str) -> Result<usize, &'static str> {
    if ids.is_empty() {
        return Err(NO_OUTPUT);
    }
    if !is_next(want) {
        return ids.iter().position(|id| *id == want).ok_or(GONE_OUTPUT);
    }
    match current.and_then(|c| ids.iter().position(|id| *id == c)) {
        Some(_) if ids.len() == 1 => Err(ONE_OUTPUT),
        Some(i) => Ok((i + 1) % ids.len()),
        None => Ok(0),
    }
}

unsafe fn switch_output(device: &str) -> Result<String, &'static str> {
    let all = endpoints(eRender);
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| NO_OUTPUT)?;
    let current = en.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().and_then(|d| device_id(&d));
    let ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    let (id, name) = &all[pick_output(&ids, current.as_deref(), device)?];
    let config: policy::IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL).map_err(|_| NOT_SWITCHED)?;
    let id = HSTRING::from(id.as_str());
    for role in [eConsole, eMultimedia, eCommunications] {
        config.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok().map_err(|_| NOT_SWITCHED)?;
    }
    Ok(name.clone())
}

// Settings' audioOutputs {id}: the active outputs, {op, id, devices: [{id, name}]}, in Windows' order. On a worker.
pub fn outputs(id: Value) -> Value {
    let devices: Vec<Value> = with_com(|| unsafe { endpoints(eRender) }).into_iter().map(|(id, name)| json!({"id": id, "name": name})).collect();
    json!({"op": "audioOutputs", "id": id, "devices": devices})
}

// PKEY_Device_FriendlyName ("Speakers (Realtek(R) Audio)"): one key, not the FunctionDiscovery feature
const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

// The active endpoints of `flow` (eRender: outputs; eCapture: microphones, Settings' voiceDevices) as (id, friendly
// name), in Windows' order; one with no id or name is left out. In COM (with_com).
pub(super) unsafe fn endpoints(flow: EDataFlow) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return out };
    let Ok(list) = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return out };
    for i in 0..list.GetCount().unwrap_or(0) {
        let Some(dev) = list.Item(i).ok() else { continue };
        let Some(id) = device_id(&dev) else { continue };
        let name = dev.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&FRIENDLY_NAME)).map(|mut v| {
            let name = PropVariantToBSTR(&v).map(|b| b.to_string()).unwrap_or_default();
            let _ = PropVariantClear(&mut v);
            name
        });
        if let Some(name) = name.ok().filter(|n| !n.is_empty()) {
            out.push((id, name));
        }
    }
    out
}

unsafe fn device_id(dev: &IMMDevice) -> Option<String> {
    let p = dev.GetId().ok()?;
    let id = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    (!id.is_empty()).then_some(id)
}

// Windows' own "Set as default" for an output (Sound settings use it). Undocumented (B13): IPolicyConfig as Windows 7
// to 11 have it, its methods in vtable order; only SetDefaultEndpoint is called, the rest hold their slots.
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9); // CLSID_PolicyConfigClient

#[allow(dead_code, non_snake_case)]
mod policy {
    use std::ffi::c_void;

    use windows::{
        core::{IUnknown, IUnknown_Vtbl, BOOL, HRESULT, PCWSTR},
        Win32::Media::Audio::ERole,
    };

    #[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, device: PCWSTR, default: BOOL, format: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, device: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, device: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(&self, device: PCWSTR, default: BOOL, period: *mut i64, min: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, device: PCWSTR, period: *mut i64) -> HRESULT;
        fn GetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn GetPropertyValue(&self, device: PCWSTR, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn SetPropertyValue(&self, device: PCWSTR, key: *const c_void, value: *mut c_void) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, device: PCWSTR, visible: BOOL) -> HRESULT;
    }
}

// The program an exe name stands for in App Paths (HKCU, then HKLM), as the Run box finds it
fn app_path(exe: &str) -> Option<String> {
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|root| super::launcher::apps::reg_string(root, &key, None))
        .map(|p| p.trim().trim_matches('"').to_string())
}

// An exe's icon for the picker's 16 px rows, drawn at 32 for high-DPI screens (player_icon caches it)
fn icon_url(path: &str) -> Option<String> {
    png_url(&player_icon(path, 32)?)
}

// The same for launcher::programs' rows, made each time: up to 60 open apps would push the players' icons out of
// player_icon's cache
pub(super) fn exe_icon_url(path: &str) -> Option<String> {
    if !Path::new(path).is_absolute() {
        return None;
    }
    png_url(&unsafe { exe_icon(path, 32) }?)
}

fn png_url(icon: &SharedPixelBuffer<Rgba8Pixel>) -> Option<String> {
    let png = png(icon.as_bytes(), icon.width(), icon.height());
    crate::settings::b64_encode(&png).map(|b| format!("data:image/png;base64,{b}"))
}

// RGBA8 as a PNG (zlib from miniz_oxide, the CRC by hand)
fn png(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let crc = |bytes: &[u8]| {
        let mut c = 0xFFFF_FFFFu32;
        for &b in bytes {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    };
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(0); // no filter
        raw.extend_from_slice(row);
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8], data: &[u8]| {
        let body: Vec<u8> = kind.iter().chain(data).copied().collect();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 8));
    chunk(b"IEND", &[]);
    out
}

// A program's FileDescription ("Google Chrome"), if its version resource has one
pub(super) fn description(path: &str) -> Option<String> {
    version_value(path, "FileDescription")
}

// One value of a program's version resource, in its first language (update.rs reads ProductVersion)
pub(crate) fn version_value(path: &str, name: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u16; size as usize / 2 + 1];
        GetFileVersionInfoW(PCWSTR(file.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(data.as_ptr().cast(), w!(r"\VarFileInfo\Translation"), &mut ptr, &mut len).as_bool() || len < 4 {
            return None;
        }
        let lang = std::ptr::read_unaligned(ptr as *const u16);
        let page = std::ptr::read_unaligned((ptr as *const u16).add(1));
        let key = HSTRING::from(format!(r"\StringFileInfo\{lang:04x}{page:04x}\{name}"));
        if !VerQueryValueW(data.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len as usize));
        // the length can run past the string's NUL
        let text = text.split('\0').next().unwrap_or("").trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

// An exe player's main window: its process runs that exe and it has minimize and maximize boxes. A visible one first;
// else a hidden one with a title (a player minimised to the tray).
fn main_window(exe: &str) -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let all = &mut *(lp.0 as *mut Vec<HWND>);
        all.push(h);
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut Vec<HWND> as isize));
    }
    let boxes = (WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
    let candidates: Vec<(HWND, bool)> = all
        .into_iter()
        .filter(|&h| unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & boxes == boxes)
        .filter(|&h| {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            pid != 0 && image_of(pid).and_then(|p| pure::exe_name(&p)).is_some_and(|e| e == exe)
        })
        .map(|h| (h, unsafe { IsWindowVisible(h) }.as_bool()))
        .collect();
    candidates.iter().find(|(_, visible)| *visible).or_else(|| candidates.iter().find(|(h, _)| unsafe { GetWindowTextLengthW(*h) } > 0)).map(|(h, _)| *h)
}

// To the player's window, else as a media key to whatever takes them
fn window_command(exe: &str, command: isize, key: VIRTUAL_KEY) {
    match main_window(exe) {
        Some(h) => unsafe {
            let _ = PostMessageW(Some(h), WM_APPCOMMAND, WPARAM(0), LPARAM(command));
        },
        None => media_key(key),
    }
}

fn media_key(vk: VIRTUAL_KEY) {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        // Tagged like all our input: the hook keeps it out of the user's key state
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, dwExtraInfo: hook::TAG, ..Default::default() } },
    };
    let inputs = [key(Default::default()), key(KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_step_comes_from_the_settings() {
        assert_eq!(volume_step(&json!({"media": {"volumeStep": 5}})), 5);
        assert_eq!(volume_step(&json!({"media": {"volumeStep": "4"}})), 4);
        assert_eq!(volume_step(&json!({"media": {}})), 3);
        assert_eq!(volume_step(&json!({})), 3);
        assert_eq!(volume_step(&json!({"media": {"volumeStep": 250}})), 100);
    }

    #[test]
    fn levels_stay_between_0_and_100() {
        assert_eq!(percent(level(0.5, 3)), 53);
        assert_eq!(percent(level(0.99, 3)), 100);
        assert_eq!(percent(level(0.01, -3)), 0);
        assert_eq!(percent(level(0.42, 0)), 42);
    }

    #[test]
    fn the_player_comes_from_the_settings() {
        let none = &Value::Null;
        assert!(matches!(player(&json!({"media": {"player": "spotify"}}), none), Player::Exe(e) if e == "spotify.exe"));
        assert!(matches!(player(&json!({"media": {"player": "Musicbee.exe"}}), none), Player::Exe(e) if e == "musicbee.exe"));
        assert!(matches!(player(&json!({"media": {"player": "system"}}), none), Player::System));
        assert!(matches!(player(&json!({"media": {}}), none), Player::NowPlaying));
        assert_eq!(dry_target(&json!({"media": {"player": "spotify"}}), none, false), "Spotify");
        assert_eq!(dry_target(&json!({"media": {"player": "system"}}), none, true), "the Windows volume");
        assert_eq!(dry_target(&json!({"media": {"player": "system"}}), none, false), "the playing app");
    }

    // A media step's own player wins; none, "" or not a string is the default player
    #[test]
    fn a_step_can_pick_its_own_player() {
        let s = json!({"media": {"player": "spotify.exe"}});
        assert!(matches!(player(&s, &json!("vlc.exe")), Player::Exe(e) if e == "vlc.exe"));
        assert!(matches!(player(&s, &json!("system")), Player::System));
        assert!(matches!(player(&s, &json!("now-playing")), Player::NowPlaying));
        for own in [json!(""), json!("  "), json!(3), Value::Null] {
            assert!(matches!(player(&s, &own), Player::Exe(e) if e == "spotify.exe"), "{own}");
        }
        assert_eq!(dry_target(&s, &json!("chrome.exe"), true), "Chrome");
    }

    // A player that isn't running gets no key (N21): play / pause, next and previous say it isn't playing, as its volume
    // does (quiet: a dial's run, so no status pill from the test)
    #[test]
    fn a_player_not_running_is_a_miss() {
        let settings = json!({"media": {"volumeSound": {"sound": "off"}}});
        let none = json!("rondell-test-none.exe");
        let said = format!("{} isn't playing", pure::player_name("rondell-test-none.exe"));
        for action in ["playpause", "next", "previous"] {
            assert_eq!(super::action(action, &none, &settings, 0, true), Err(said.clone()), "{action}");
        }
        let volume = super::action("volume", &none, &settings, 0, true);
        assert!(volume == Err(said) || volume == Err("Volume · no audio device".into()), "{volume:?}");
        assert_eq!(super::action("rondell-test-none", &none, &settings, 0, true), Ok(None), "an unknown action does nothing");
    }

    // Now playing and the Windows volume send the key with no media session, and the status pill says nothing plays;
    // with one it names the action, as an exe player's always does
    #[test]
    fn a_track_press_with_no_session_says_nothing_plays() {
        assert_eq!(track_said(&Player::NowPlaying, "Play / Pause", false), "Nothing is playing");
        assert_eq!(track_said(&Player::System, "Next track", false), "Nothing is playing");
        assert_eq!(track_said(&Player::NowPlaying, "Previous track", true), "Previous track");
        let exe = Player::Exe("rondell-test-none.exe".into());
        let named = format!("{} · Play / Pause", pure::player_name("rondell-test-none.exe"));
        assert_eq!(track_said(&exe, "Play / Pause", false), named, "its window or sound took it");
    }

    // The output step's pick: next after the default, wrapping; an id only itself, never another output in its place
    #[test]
    fn an_output_is_picked_from_the_active_ones() {
        let ids = ["{a}", "{b}", "{c}"];
        assert_eq!(pick_output(&ids, Some("{b}"), ""), Ok(2));
        assert_eq!(pick_output(&ids, Some("{c}"), "next"), Ok(0), "wraps");
        assert_eq!(pick_output(&ids, None, "next"), Ok(0), "no default: the first");
        assert_eq!(pick_output(&ids, Some("{gone}"), ""), Ok(0), "a default that isn't listed: the first");
        assert_eq!(pick_output(&["{a}"], Some("{a}"), "next"), Err(ONE_OUTPUT));
        assert_eq!(pick_output(&["{a}"], None, "next"), Ok(0));
        assert_eq!(pick_output(&[], Some("{a}"), ""), Err(NO_OUTPUT));
        assert_eq!(pick_output(&ids, Some("{a}"), "{c}"), Ok(2));
        assert_eq!(pick_output(&ids, Some("{a}"), "{a}"), Ok(0), "the default already");
        assert_eq!(pick_output(&ids, Some("{a}"), "{d}"), Err(GONE_OUTPUT), "missing or inactive");
        assert_eq!(pick_output(&ids, Some("{a}"), "{C}"), Err(GONE_OUTPUT), "an id as Windows wrote it");
        assert_eq!(pick_output(&[], None, "{a}"), Err(NO_OUTPUT));
    }

    // Settings' audioOutputs on this PC (reads only; switches nothing): `cargo test outputs_probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn outputs_probe() {
        let reply = outputs(json!("o1"));
        assert_eq!((&reply["op"], &reply["id"]), (&json!("audioOutputs"), &json!("o1")));
        let devices = reply["devices"].as_array().unwrap();
        assert!(devices.iter().all(|d| d["id"].as_str().is_some_and(|s| !s.is_empty()) && d["name"].as_str().is_some_and(|s| !s.is_empty())));
        println!("{} active outputs", devices.len());
        if let Some(d) = devices.first() {
            assert_eq!(output_name(d["id"].as_str().unwrap()), Ok(d["name"].as_str().map(String::from)));
        }
        assert_eq!(output_name("{rondell-no-such-output}"), Err(if devices.is_empty() { NO_OUTPUT } else { GONE_OUTPUT }.to_string()));
    }

    // The picker's icons: a PNG that keeps the size and every pixel (zlib, no filter)
    #[test]
    fn an_icon_becomes_a_png() {
        let rgba: Vec<u8> = (0..3 * 2 * 4).map(|i| (i * 11) as u8).collect();
        let png = png(&rgba, 3, 2);
        assert!(pure::is_png(&png));
        assert_eq!((u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap())), (3, 2));
        let idat = png.windows(4).position(|w| w == b"IDAT").unwrap();
        let len = u32::from_be_bytes(png[idat - 4..idat].try_into().unwrap()) as usize;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&png[idat + 4..idat + 4 + len]).unwrap();
        let mut rows = vec![0u8];
        rows.extend(&rgba[..12]);
        rows.push(0);
        rows.extend(&rgba[12..]);
        assert_eq!(raw, rows, "each row: no filter, then its pixels");
        assert!(png.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]), "IEND with its CRC");
        let explorer = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()) + r"\explorer.exe";
        assert!(icon_url(&explorer).is_some_and(|u| u.starts_with("data:image/png;base64,iVBORw0KGgo")));
        assert!(icon_url("spotify.exe").is_none());
    }

    // The overlay's player icon: an exe's own, at the size asked for, with alpha; none from a bare exe name
    #[test]
    fn a_player_icon_comes_from_its_exe() {
        let explorer = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()) + r"\explorer.exe";
        let icon = player_icon(&explorer, 33).expect("explorer.exe has an icon");
        assert_eq!((icon.width(), icon.height()), (33, 33));
        let alpha: Vec<u8> = icon.as_slice().iter().map(|p| p.a).collect();
        assert!(alpha.contains(&0) && alpha.contains(&255), "clear around the icon, solid inside it");
        assert!(player_icon(&explorer, 33).is_some_and(|again| again.as_bytes() == icon.as_bytes()), "cached");
        assert!(player_icon("spotify.exe", 33).is_none(), "only a name: no file to read");
        let icon = |settings: Value, song| look(&settings).icon(song);
        assert_eq!((icon(json!({"media": {"volumeLook": "bar"}}), false), icon(json!({}), false)), (20.0, 22.0));
        assert_eq!(icon(json!({"media": {"volumeLook": "bar", "songLook": "card"}}), true), 32.0, "a song card's tile");
        assert_eq!(icon(json!({"media": {"volumeLook": "bar", "songLook": "card"}}), false), 20.0, "no song: the bar's");
        assert!(look(&json!({"media": {"showSong": false}})).song.is_none());
    }
}
