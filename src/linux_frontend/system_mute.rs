#[cfg(target_os = "linux")]
use std::io;
use std::process::Command;
/// How long to wait for the system mute to follow the first MicMute press before deciding that
/// nothing handles the key.
const MIC_MUTE_KEY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Returns whether the default microphone is muted, or `None` if `pactl` is unavailable or
/// fails.
pub fn is_default_microphone_muted() -> Option<bool> {
    let output = Command::new("pactl")
        .args(["get-source-mute", "@DEFAULT_SOURCE@"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    // Output looks like "Mute: yes"; the value isn't translated.
    match String::from_utf8_lossy(&output.stdout)
        .split(':')
        .nth(1)?
        .trim()
    {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// Mutes or unmutes the default microphone with `pactl`.
#[cfg(target_os = "linux")]
pub fn set_default_microphone_mute(muted: bool) -> io::Result<()> {
    let status = Command::new("pactl")
        .args([
            "set-source-mute",
            "@DEFAULT_SOURCE@",
            if muted { "1" } else { "0" },
        ])
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "pactl set-source-mute exited with {status}"
        )));
    }
    Ok(())
}

/// Makes the system mute follow the headset's by pressing MicMute, for `--press-mute-key`.
pub struct SystemMute {
    enigo: enigo::Enigo,
    /// Whether pressing MicMute changes the system mute, found out on the first press. It
    /// doesn't where nothing handles the key (e.g. Hyprland without a bind for it).
    key_sets_mute: Option<bool>,
}

impl SystemMute {
    pub fn new(enigo: enigo::Enigo) -> Self {
        Self {
            enigo,
            key_sets_mute: None,
        }
    }

    /// Makes the system mute follow the headset's after it changed from `was_muted` to `muted`.
    pub fn sync(&mut self, was_muted: Option<bool>, muted: Option<bool>) {
        use hyper_headset::debug_println;

        let (Some(was_muted), Some(muted)) = (was_muted, muted) else {
            return;
        };
        if was_muted == muted {
            return;
        }
        if self.key_sets_mute == Some(false) {
            // The key can't flip the system mute here, so pressing it is always safe, and apps
            // bound to it (e.g. Discord) still see every change. Set the system mute directly.
            debug_println!(
                "Headset mute changed to {muted}, pressing MicMute and setting the system mute"
            );
            self.press_key();
            set_system_mute(muted);
            return;
        }
        // MicMute toggles the system mute, and some headsets (e.g. Cloud Alpha Wireless) follow
        // the system mute. Pressing it when the system already matches would flip the headset and
        // they'd keep toggling each other, so only press it to fix a mismatch. The key is still
        // used (rather than muting directly) so desktops like KDE update their own mute state,
        // tray icon and OSD.
        if is_default_microphone_muted() == Some(muted) {
            return;
        }
        debug_println!("Headset mute changed to {muted}, pressing MicMute");
        self.press_key();
        if self.key_sets_mute.is_none() {
            self.key_sets_mute = system_mute_follows(muted);
            if self.key_sets_mute == Some(false) {
                debug_println!(
                    "MicMute didn't change the system mute, setting it directly from now on"
                );
                set_system_mute(muted);
            }
        }
    }

    fn press_key(&mut self) {
        use enigo::{Direction, Key, Keyboard};

        if let Err(e) = self.enigo.key(Key::MicMute, Direction::Click) {
            eprintln!("Failed to press key on mute: {e}");
        }
    }
}

/// Waits up to [`MIC_MUTE_KEY_TIMEOUT`] for the system mute to become `muted`. Returns `None` if
/// `pactl` couldn't tell.
#[cfg(target_os = "linux")]
fn system_mute_follows(muted: bool) -> Option<bool> {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + MIC_MUTE_KEY_TIMEOUT;
    let mut answered = false;
    loop {
        match is_default_microphone_muted() {
            Some(system_muted) if system_muted == muted => return Some(true),
            Some(_) => answered = true,
            None => (),
        }
        if Instant::now() >= deadline {
            return answered.then_some(false);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(target_os = "linux")]
fn set_system_mute(muted: bool) {
    if let Err(e) = set_default_microphone_mute(muted) {
        eprintln!("Failed to set the system mute: {e}");
    }
}
