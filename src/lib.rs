// #![warn(missing_docs)]

use std::{fmt::Debug, time::Duration};

#[cfg(target_os = "linux")]
use std::{io, process::Command};

#[cfg(all(target_os = "linux", feature = "eq-editor"))]
use dialog::Choice;
use dialog::DialogBox;

use crate::{arguments::ApplicationEvent, devices::DeviceEvent};

pub mod devices;
#[cfg(feature = "eq-support")]
pub mod eq;

#[cfg(target_os = "linux")]
pub mod audio_switcher;

#[cfg(target_os = "linux")]
pub mod bluetooth;

#[cfg(target_os = "linux")]
pub mod udev_rule;

#[cfg(target_os = "linux")]
mod airoha_race;

#[cfg(target_os = "linux")]
pub mod socket_server;

#[cfg(target_os = "linux")]
pub mod socket_client;

pub mod arguments;

pub mod async_device;

pub const CHANNEL_BUFFER_SIZE: usize = 128;
pub const DELAY_BETWEEN_RECONNECT_ATTEMPS: Duration = Duration::from_millis(500);

/// only prints in debug mode or when verbose
#[macro_export]
macro_rules! debug_println {
    ($($args:tt)*) => {
        #[cfg(debug_assertions)]
        println!($($args)*);

        #[cfg(not(debug_assertions))]
        if *$crate::arguments::VERBOSE.get().unwrap_or(&false) {
            println!($($args)*);
        }
    };
}

/// prints the error in debug or verbose mode
#[macro_export]
macro_rules! debug_log_error_ret {
    ($err:expr) => {{
        let err = $err;
        #[cfg(debug_assertions)]
        if let Err(err) = &err {
            eprintln!("{}:{} Error: {err}", file!(), line!());
        }
        #[cfg(not(debug_assertions))]
        if *$crate::arguments::VERBOSE.get().unwrap_or(&false) {
            if let Err(err) = &err {
                eprintln!("{}:{} Error: {err}", file!(), line!());
            }
        }
        err
    }};
}

/// prints the error in debug or verbose mode and consumes the result
#[macro_export]
macro_rules! debug_log_error {
    ($err:expr) => {{
        let _ = $crate::debug_log_error_ret!($err);
    }};
}

/// show a message to the user this can happen via the terminal or GUI depending on how the
/// application was launched
fn show_message(message: &str) {
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        println!("{message}");
    } else {
        let _ = dialog::Message::new(message.to_string())
            .title("HyperHeadset")
            .show();
    }
}

/// Returns whether the default microphone is muted, or `None` if `pactl` is unavailable or
/// fails.
#[cfg(target_os = "linux")]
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
#[cfg(feature = "eq-editor")]
pub fn launch_eq_editor() {
    let mut exe_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(_) => return,
    };
    #[cfg(target_os = "windows")]
    exe_path.set_file_name("hyper_headset_cli.exe");
    #[cfg(not(target_os = "windows"))]
    exe_path.set_file_name("hyper_headset_cli");
    let cli_path = if exe_path.exists() {
        exe_path
    } else {
        std::path::PathBuf::from("hyper_headset_cli")
    };

    let cli_str = cli_path.to_string_lossy();

    #[cfg(target_os = "linux")]
    {
        let shell_cmd = format!(
            "\"{}\" --eq; echo; echo 'Press Enter to close...'; read _",
            cli_str.replace('"', "\\\"")
        );
        let command_args = ["/bin/sh", "-c", &shell_cmd];

        let terminals = [
            ("xdg-terminal-exec", vec![]),
            ("x-terminal-emulator", vec!["-e"]),
            ("gnome-terminal", vec!["--"]),
            ("konsole", vec!["-e"]),
            ("xfce4-terminal", vec!["-x"]),
            ("mate-terminal", vec!["-e"]),
            ("lxterminal", vec!["-e"]),
            ("alacritty", vec!["-e"]),
            ("kitty", vec![]),
            ("xterm", vec!["-e"]),
        ];

        for (term, term_args) in terminals {
            let mut cmd = std::process::Command::new(term);
            cmd.args(&term_args);
            cmd.args(&command_args);
            if cmd.spawn().is_ok() {
                return;
            }
        }

        let error_msg = "Could not open the terminal emulator.\n\n\
                         Would you like to copy the command to your clipboard?\n\n\
                         hyper_headset_cli --eq";
        let choice = dialog::Question::new(error_msg)
            .title("HyperX Equalizer Editor")
            .show();

        if let Ok(Choice::Yes) = choice {
            if !copy_to_clipboard("hyper_headset_cli --eq") {
                let _ = dialog::Message::new(
                    "Failed to copy to clipboard. Please run manually:\n\nhyper_headset_cli --eq",
                )
                .title("HyperX Equalizer Editor")
                .show();
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        // `start` treats the first quoted argument as the window title, so an explicit empty
        // title must precede the command. The CLI binary is resolved next to the tray binary;
        // if that fails the bare name is used, which requires hyper_headset_cli to be on PATH.
        // TODO(LennardKittner): improve PATH handling / installer guidance for Windows.
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(&["/c", "start", "", "cmd", "/k", &format!("{} --eq", cli_str)]);
        let _ = cmd.spawn();
    }
}

/// open a web URL
pub fn open_url(url: &str) {
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/c", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
}

/// put text in the clipboard
pub fn copy_to_clipboard(text: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        // Try wl-copy first (Wayland)
        if let Ok(mut child) = std::process::Command::new("wl-copy")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok() {
                return true;
            }
        }

        // Try xclip (X11)
        if let Ok(mut child) = std::process::Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok() {
                return true;
            }
        }

        // Try xsel (X11 alternative)
        if let Ok(mut child) = std::process::Command::new("xsel")
            .args(["--clipboard", "--input"])
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok() {
                return true;
            }
        }

        false
    }

    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        if let Ok(mut child) = std::process::Command::new("clip")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok() {
                return true;
            }
        }
        false
    }

    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        if let Ok(mut child) = std::process::Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok() {
                return true;
            }
        }
        false
    }
}

/// warns the user in case their headset supports equalizers but the feature is disabled.
/// This warning is only issued once per program launch
#[cfg(not(feature = "eq-support"))]
pub fn warn_eq_unavailable_once(can_set_equalizer: bool) {
    if can_set_equalizer {
        static EQ_WARNING: std::sync::Once = std::sync::Once::new();
        EQ_WARNING.call_once(|| {
            eprintln!(
                "This headset supports EQ presets. Rebuild with --features eq-support to enable."
            )
        });
    }
}

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
pub enum PropertyType {
    ReadOnly,
    AlwaysReadOnly,
    ReadWrite,
}

#[derive(Debug)]
pub enum PropertyDescriptorWrapper {
    Int(PropertyDescriptor<u8>, &'static [u8]),
    Bool(PropertyDescriptor<bool>),
    String(PropertyDescriptor<String>),
    #[cfg(feature = "eq-support")]
    SelectEQ {
        descriptor: PropertyDescriptor<String>,
        options: Vec<String>,
        active_preset: Option<String>,
        synced: bool,
    },
}

#[derive(Debug)]
pub enum GenericEvent {
    DeviceEvent(DeviceEvent),
    ApplicationEvent(ApplicationEvent),
    None,
}

impl GenericEvent {
    pub fn is_none(&self) -> bool {
        matches!(self, GenericEvent::None)
    }
}

pub struct PropertyDescriptor<T: 'static> {
    pub name: &'static str,
    pub pretty_name: &'static str,
    pub data: Option<T>,
    pub suffix: &'static str,
    pub property_type: PropertyType,
    pub create_event: &'static (dyn Fn(T) -> GenericEvent + Send + Sync),
}

impl<T: Debug> Debug for PropertyDescriptor<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PropertyDescriptor")
            .field("pretty_name", &self.pretty_name)
            .field("data", &self.data)
            .field("suffix", &self.suffix)
            .field("property_type", &self.property_type)
            .finish()
    }
}
