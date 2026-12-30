// The System step's Wi-Fi or Bluetooth action: Wi-Fi or Bluetooth turned on, off or switched through Windows.Devices.Radios (Windows'
// own quick settings switches). Its async calls are waited for with a deadline (media::wait) on the pill's worker, never
// the UI thread. A radio's name isn't logged.
use std::time::{Duration, Instant};

use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

use super::media::{wait, with_com};

// How long Windows gets for the access check, the radio list and the change together
const WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    WiFi,
    Bluetooth,
}

impl Kind {
    // The step's `radio`: wifi (missing) or bluetooth; None: unknown
    pub fn read(v: Option<&str>) -> Option<Kind> {
        match v {
            None | Some("wifi") => Some(Kind::WiFi),
            Some("bluetooth") => Some(Kind::Bluetooth),
            Some(_) => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::WiFi => "Wi-Fi",
            Kind::Bluetooth => "Bluetooth",
        }
    }

    fn radio_kind(self) -> RadioKind {
        match self {
            Kind::WiFi => RadioKind::WiFi,
            Kind::Bluetooth => RadioKind::Bluetooth,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Toggle,
    On,
    Off,
}

impl Act {
    // The step's `turn`: toggle (missing), on or off; None: unknown
    pub fn read(v: Option<&str>) -> Option<Act> {
        match v {
            None | Some("toggle") => Some(Act::Toggle),
            Some("on") => Some(Act::On),
            Some("off") => Some(Act::Off),
            Some(_) => None,
        }
    }
}

// Try it's line (N31: it never changes a radio)
pub fn dry_line(kind: Kind, act: Act) -> String {
    let what = match act {
        Act::Toggle => "on or off",
        Act::On => "on",
        Act::Off => "off",
    };
    format!("Would turn {} {what}", kind.name())
}

// Turns the PC's first radio of `kind` on, off or the other way. Ok: on now; Err: the status pill's words (Windows
// blocked it, no such radio, no answer in time).
pub fn set(kind: Kind, act: Act) -> Result<bool, String> {
    let by = Instant::now() + WAIT;
    let blocked = || "Windows blocked it (Settings > Privacy & security > Radios)".to_string();
    let failed = || format!("Couldn't change {}", kind.name());
    let r = with_com(|| {
        let access = wait(Radio::RequestAccessAsync().map_err(|_| failed())?, by).ok_or_else(failed)?;
        if access != RadioAccessStatus::Allowed {
            return Err(blocked());
        }
        let radios = wait(Radio::GetRadiosAsync().map_err(|_| failed())?, by).ok_or_else(failed)?;
        let radio = (0..radios.Size().unwrap_or(0))
            .filter_map(|i| radios.GetAt(i).ok())
            .find(|r| r.Kind().is_ok_and(|k| k == kind.radio_kind()))
            .ok_or_else(|| format!("No {} on this PC", kind.name()))?;
        // (an adapter turned off in Windows or by a hardware switch: setting it is allowed but changes nothing)
        if radio.State().is_ok_and(|s| s == RadioState::Disabled) {
            return Err(format!("{} is disabled on this PC", kind.name()));
        }
        let on = match act {
            Act::On => true,
            Act::Off => false,
            Act::Toggle => !radio.State().is_ok_and(|s| s == RadioState::On),
        };
        let done = wait(radio.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).map_err(|_| failed())?, by).ok_or_else(failed)?;
        if done != RadioAccessStatus::Allowed {
            return Err(blocked());
        }
        Ok(on)
    });
    let said = match &r {
        Ok(on) => (if *on { "on" } else { "off" }).to_string(),
        Err(e) => e.clone(),
    };
    crate::log(&format!("wireless {}: {said}", kind.name()));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_radio_and_its_action_are_read() {
        assert_eq!((Kind::read(None), Kind::read(Some("wifi")), Kind::read(Some("bluetooth"))), (Some(Kind::WiFi), Some(Kind::WiFi), Some(Kind::Bluetooth)));
        assert_eq!((Kind::read(Some("")), Kind::read(Some("WiFi")), Kind::read(Some("nfc"))), (None, None, None));
        assert_eq!(
            (Act::read(None), Act::read(Some("toggle")), Act::read(Some("on")), Act::read(Some("off"))),
            (Some(Act::Toggle), Some(Act::Toggle), Some(Act::On), Some(Act::Off))
        );
        assert_eq!((Act::read(Some("switch")), Act::read(Some(""))), (None, None));
    }

    #[test]
    fn try_it_only_says_what_it_would_turn() {
        assert_eq!(dry_line(Kind::WiFi, Act::Off), "Would turn Wi-Fi off");
        assert_eq!(dry_line(Kind::WiFi, Act::On), "Would turn Wi-Fi on");
        assert_eq!(dry_line(Kind::Bluetooth, Act::Toggle), "Would turn Bluetooth on or off");
    }
}
