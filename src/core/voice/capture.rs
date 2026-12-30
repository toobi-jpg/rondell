// Voice input's microphone: WASAPI shared-mode capture on a thread of its own (its own COM apartment), each packet
// handed over as mono f32 at the device's rate. `default` and `communications` follow Windows' roles; a device id that's
// gone falls back to the default.
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::JoinHandle,
};

use windows::{
    core::{Error, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE},
        Media::Audio::{
            eCapture, eCommunications, eConsole, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, DEVICE_STATE_ACTIVE,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
            Threading::{CreateEventW, WaitForSingleObject},
        },
    },
};

use super::pure::{format_of, Format, MIC_BLOCKED, NO_MIC};

// The shared-mode buffer, in 100 ns units: 200 ms
const BUFFER: i64 = 2_000_000;

pub enum Heard {
    Audio(Vec<f32>),
    // The device went away (or stopped working) mid-capture: the thread has ended
    Lost(&'static str),
}

// An open mic; dropping it stops the capture and waits for its thread
pub struct Mic {
    pub rate: u32,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[cfg(test)]
impl Mic {
    // A mic with no device or thread, for the helper's tests
    pub fn idle() -> Mic {
        Mic { rate: 16000, stop: Arc::new(AtomicBool::new(false)), thread: None }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// Opens the mic and starts capturing into `sink` (false back: stop). Err: no-mic or mic-blocked (Windows' microphone
// privacy switch is off for desktop apps)
pub fn open(device: &str, mut sink: impl FnMut(Heard) -> bool + Send + 'static) -> Result<Mic, &'static str> {
    let (said, opened) = mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let (device, stopped) = (device.to_string(), stop.clone());
    // A plain thread: the helper process has no core to report to
    let thread = std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        match start(&device) {
            Ok(s) => {
                let _ = said.send(Ok(s.format.rate));
                s.run(&stopped, &mut sink);
            }
            Err(code) => {
                let _ = said.send(Err(code));
            }
        }
        if com {
            CoUninitialize();
        }
    });
    match opened.recv() {
        Ok(Ok(rate)) => Ok(Mic { rate, stop, thread: Some(thread) }),
        Ok(Err(code)) => {
            let _ = thread.join();
            Err(code)
        }
        Err(_) => Err(NO_MIC),
    }
}

fn code(e: Error) -> &'static str {
    if e.code() == E_ACCESSDENIED {
        MIC_BLOCKED
    } else {
        NO_MIC
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Handle,
    format: Format,
}

unsafe fn start(device: &str) -> Result<Capture, &'static str> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(code)?;
    let client: IAudioClient = endpoint(&en, device)?.Activate(CLSCTX_ALL, None).map_err(code)?;
    let mix = client.GetMixFormat().map_err(code)?;
    // WAVEFORMATEX is 18 bytes, its extension cbSize more
    let size = 18 + u16::from_le_bytes(std::slice::from_raw_parts(mix.cast::<u8>(), 18)[16..18].try_into().unwrap()) as usize;
    let format = format_of(std::slice::from_raw_parts(mix.cast::<u8>(), size));
    let init = match format {
        Some(_) => client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, BUFFER, 0, mix, None).map_err(code),
        None => Err(NO_MIC),
    };
    CoTaskMemFree(Some(mix as _));
    init?;
    let format = format.ok_or(NO_MIC)?;
    let event = Handle(CreateEventW(None, false, false, PCWSTR::null()).map_err(code)?);
    client.SetEventHandle(event.0).map_err(code)?;
    let capture: IAudioCaptureClient = client.GetService().map_err(code)?;
    client.Start().map_err(code)?;
    Ok(Capture { client, capture, event, format })
}

unsafe fn endpoint(en: &IMMDeviceEnumerator, device: &str) -> Result<IMMDevice, &'static str> {
    let role = match device {
        "default" => eConsole,
        "communications" => eCommunications,
        id => {
            let id: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
            if let Ok(d) = en.GetDevice(PCWSTR(id.as_ptr())) {
                if d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE) {
                    return Ok(d);
                }
            }
            eConsole
        }
    };
    en.GetDefaultAudioEndpoint(eCapture, role).map_err(code)
}

impl Capture {
    unsafe fn run(&self, stop: &AtomicBool, sink: &mut impl FnMut(Heard) -> bool) {
        if let Err(code) = self.pump(stop, sink) {
            sink(Heard::Lost(code));
        }
        let _ = self.client.Stop();
    }

    // Until stopped or the sink is gone; Err: the device failed
    unsafe fn pump(&self, stop: &AtomicBool, sink: &mut impl FnMut(Heard) -> bool) -> Result<(), &'static str> {
        while !stop.load(Ordering::Relaxed) {
            // A packet every ~10 ms; the timeout only bounds how long a stop waits
            WaitForSingleObject(self.event.0, 100);
            while self.capture.GetNextPacketSize().map_err(code)? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).map_err(code)?;
                let mono = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    vec![0.0; frames as usize]
                } else {
                    self.format.mono(std::slice::from_raw_parts(data, frames as usize * self.format.frame_bytes()))
                };
                let _ = self.capture.ReleaseBuffer(frames);
                if !sink(Heard::Audio(mono)) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}
