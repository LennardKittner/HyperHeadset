use std::sync::OnceLock;
#[cfg(target_os = "linux")]
use std::{fs, io, process::Command, time::Duration};

#[cfg(target_os = "linux")]
use dialog::{Choice, DialogBox};

// #![warn(missing_docs)]
pub mod devices;
#[cfg(feature = "eq-support")]
pub mod eq;

#[cfg(target_os = "linux")]
pub mod audio_switcher;

#[cfg(target_os = "linux")]
pub mod bluetooth;

#[cfg(target_os = "linux")]
mod airoha_race;

#[cfg(target_os = "linux")]
pub mod usb_quirk;

pub static VERBOSE: OnceLock<bool> = OnceLock::new();

#[macro_export]
macro_rules! debug_println {
    ($($args:tt)*) => {
        #[cfg(debug_assertions)]
        println!($($args)*);

        #[cfg(not(debug_assertions))]
        if *$crate::VERBOSE.get().unwrap_or(&false) {
            println!($($args)*);
        }
    };
}

pub const UDEV_RULE_PATH_SYSTEM: &str = "/etc/udev/rules.d/99-HyperHeadset.rules";
pub const UDEV_RULE_PATH_USER: &str = "/usr/lib/udev/rules.d/99-HyperHeadset.rules";
pub const UDEV_RULES: &str = include_str!("./../99-HyperHeadset.rules");
pub const NO_AUTO_UDEV_ENV: &str = "HYPERHEADSET_NO_AUTO_UDEV";

#[derive(Debug)]
pub enum RuleState {
    RuleExists(bool),
    RuleMatch(bool),
}

#[cfg(target_os = "linux")]
pub fn check_rule(path: &str, rules: &str) -> RuleState {
    let mut rule_state;

    if !fs::exists(path).unwrap_or(false) {
        rule_state = RuleState::RuleExists(false);
    } else {
        rule_state = RuleState::RuleExists(true);
        if let Ok(content) = fs::read_to_string(path) {
            if content.trim() != rules.trim() {
                rule_state = RuleState::RuleMatch(false);
            } else {
                rule_state = RuleState::RuleMatch(true);
            }
        }
    }
    rule_state
}

#[cfg(target_os = "linux")]
pub fn act_as_askpass_handler() -> ! {
    let a = dialog::Password::new("Created rule at /usr/lib/udev/rules.d/99-HyperHeadset.rules")
        .title("HyperHeadset")
        .show()
        .expect("Failed to open dialog");
    println!("{}", a.unwrap_or("".to_string()));
    std::process::exit(0)
}

#[cfg(target_os = "linux")]
pub fn update_rule(path: &str, fall_back_path: &str, rules: &str) {
    let status = if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        Command::new("sudo")
            .arg("sh")
            .arg("-c")
            .arg(format!(
                "(printf '%s\\n' {} > {} || printf '%s\\n' {} > {}) && \
                    udevadm control --reload-rules && \
                    udevadm trigger",
                shell_escape::escape(rules.into()),
                shell_escape::escape(path.into()),
                shell_escape::escape(rules.into()),
                shell_escape::escape(fall_back_path.into()),
            ))
            .status()
    } else {
        Command::new("sudo")
            .env("SUDO_ASKPASS", std::env::current_exe().unwrap())
            .arg("--askpass")
            .arg("sh")
            .arg("-c")
            .arg(format!(
                "(printf '%s\\n' {} > {} || printf '%s\\n' {} > {}) && \
                    udevadm control --reload-rules && \
                    udevadm trigger",
                shell_escape::escape(rules.into()),
                shell_escape::escape(path.into()),
                shell_escape::escape(rules.into()),
                shell_escape::escape(fall_back_path.into()),
            ))
            .status()
    };
    // a little delay so the rules are active before trying to connect
    std::thread::sleep(Duration::from_millis(500));

    match status {
        Ok(exit_status) if exit_status.success() => {
            show_message(&format!("created rule at {path}.\nYou may need to replug your headset for the udev rules to take effect."));
        }
        Ok(e) => {
            show_message(&format!("Failed to create rule at {path}: {}.\nYour headset may not be recognized without the correct udev rules.", e));
        }
        Err(e) => {
            show_message(&format!("Failed to create rule at {path}: {}\nYour headset may not be recognized without the correct udev rules.", e));
        }
    }
}

#[cfg(target_os = "linux")]
fn show_message(message: &str) {
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        println!("{message}");
    } else {
        let _ = dialog::Message::new(message.to_string())
            .title("HyperHeadset")
            .show();
    }
}

#[cfg(target_os = "linux")]
fn print_udev_rules_diff(path: &str, expected_rules: &str) {
    use std::io::Write;
    if std::fs::metadata(path).is_err() {
        return;
    }

    let mut child = match Command::new("diff")
        .arg("-u")
        .arg(path)
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return,
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(expected_rules.as_bytes());
    }

    let output = match child.wait_with_output() {
        Ok(o) => o,
        Err(_) => return,
    };

    let diff_text = String::from_utf8_lossy(&output.stdout);
    println!("\n--- Diff for {} ---", path);
    for line in diff_text.lines() {
        if line.starts_with("---") {
            println!("\x1b[31m{}\x1b[0m", line); // Red
        } else if line.starts_with("+++") {
            println!("\x1b[32m{}\x1b[0m", line); // Green
        } else if line.starts_with('-') {
            println!("\x1b[31m{}\x1b[0m", line); // Red
        } else if line.starts_with('+') {
            println!("\x1b[32m{}\x1b[0m", line); // Green
        } else if line.starts_with("@@") {
            println!("\x1b[36m{}\x1b[0m", line); // Cyan
        } else {
            println!("{}", line);
        }
    }
    println!("-------------------\n");
}

#[cfg(target_os = "linux")]
fn handle_udev_rule_user_interaction(
    path: &str,
    fall_back_path: &str,
    ask_message: &str,
    decline_message: &str,
) {
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        print_udev_rules_diff(path, UDEV_RULES);
        print!("{ask_message} (y/N): ");
        io::Write::flush(&mut io::stdout()).unwrap();
        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();
        if matches!(input.trim(), "y" | "Y") {
            update_rule(path, fall_back_path, UDEV_RULES);
        } else {
            println!("{decline_message}");
        }
    } else if dialog::Question::new(ask_message.to_string())
        .title("HyperHeadset")
        .show()
        .unwrap_or(Choice::No)
        == Choice::Yes
    {
        update_rule(path, fall_back_path, UDEV_RULES);
    } else {
        let _ = dialog::Message::new(decline_message.to_string())
            .title("HyperHeadset")
            .show();
    }
}

#[cfg(target_os = "linux")]
pub fn prompt_user_for_udev_rule() {
    if matches!(std::env::var(NO_AUTO_UDEV_ENV).as_deref(), Ok("1" | "true")) {
        println!(
            "Automatic udev rules check disabled by the {NO_AUTO_UDEV_ENV} environment variable."
        );
        return;
    }
    let user_rule_state = check_rule(UDEV_RULE_PATH_USER, UDEV_RULES);
    let system_rule_state = check_rule(UDEV_RULE_PATH_SYSTEM, UDEV_RULES);

    debug_println!("user rule: {user_rule_state:?}, system rule: {system_rule_state:?}");
    match (user_rule_state, system_rule_state) {
        (RuleState::RuleMatch(true), _) => (),
        (_, RuleState::RuleMatch(true)) => (),
        (RuleState::RuleMatch(false), _) | (RuleState::RuleExists(true), _) => {
            handle_udev_rule_user_interaction(UDEV_RULE_PATH_USER, UDEV_RULE_PATH_SYSTEM,
                &format!("Udev rules at {UDEV_RULE_PATH_USER} do not have the expected value. Do you want to recreate them?"), 
                "Your headset may not be recognized without the correct udev rules.");
        }
        (RuleState::RuleExists(false), RuleState::RuleMatch(false))
        | (RuleState::RuleExists(false), RuleState::RuleExists(true)) => {
            handle_udev_rule_user_interaction(UDEV_RULE_PATH_SYSTEM, UDEV_RULE_PATH_USER,
                &format!("Udev rules at {UDEV_RULE_PATH_SYSTEM} do not have the expected value. Do you want to recreate them?"), 
                "Your headset may not be recognized without the correct udev rules.");
        }
        (RuleState::RuleExists(false), RuleState::RuleExists(false)) => {
            handle_udev_rule_user_interaction(
                UDEV_RULE_PATH_USER,
                UDEV_RULE_PATH_SYSTEM,
                &format!("No udev rules found. Do you want to create {UDEV_RULE_PATH_USER}?"),
                "Without udev rules your headset can only be accessed when running as root.",
            );
        }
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

/// Path of the CLI next to the running binary, or its bare name to be found on `PATH`.
#[cfg(any(target_os = "linux", feature = "eq-editor"))]
fn cli_path() -> Option<std::path::PathBuf> {
    let mut exe_path = std::env::current_exe().ok()?;
    #[cfg(target_os = "windows")]
    exe_path.set_file_name("hyper_headset_cli.exe");
    #[cfg(not(target_os = "windows"))]
    exe_path.set_file_name("hyper_headset_cli");
    Some(if exe_path.exists() {
        exe_path
    } else {
        std::path::PathBuf::from("hyper_headset_cli")
    })
}

/// Runs `hyper_headset_cli <flag>` in a terminal emulator that stays open until Enter is
/// pressed. If none can be started, offers to copy the command instead.
#[cfg(target_os = "linux")]
fn run_cli_in_terminal(flag: &str, title: &str) {
    let Some(cli_path) = cli_path() else {
        return;
    };
    let shell_cmd = format!(
        "\"{}\" {flag}; echo; echo 'Press Enter to close...'; read _",
        cli_path.to_string_lossy().replace('"', "\\\"")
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
        cmd.args(command_args);
        if cmd.spawn().is_ok() {
            return;
        }
    }

    let command = format!("hyper_headset_cli {flag}");
    let error_msg = format!(
        "Could not open the terminal emulator.\n\n\
         Would you like to copy the command to your clipboard?\n\n\
         {command}"
    );
    let choice = dialog::Question::new(error_msg).title(title).show();

    if let Ok(Choice::Yes) = choice {
        if !copy_to_clipboard(&command) {
            let _ = dialog::Message::new(format!(
                "Failed to copy to clipboard. Please run manually:\n\n{command}"
            ))
            .title(title)
            .show();
        }
    }
}

/// Opens a terminal that explains the Cloud III S USB quirk and offers to apply it.
#[cfg(target_os = "linux")]
pub fn launch_usb_quirk_fix() {
    run_cli_in_terminal(usb_quirk::FIX_FLAG, "HyperHeadset USB fix");
}

#[cfg(feature = "eq-editor")]
pub fn launch_eq_editor() {
    #[cfg(target_os = "linux")]
    run_cli_in_terminal("--eq", "HyperX Equalizer Editor");

    #[cfg(target_os = "windows")]
    {
        let Some(cli_path) = cli_path() else {
            return;
        };
        // `start` treats the first quoted argument as the window title, so an explicit empty
        // title must precede the command. The CLI binary is resolved next to the tray binary;
        // if that fails the bare name is used, which requires hyper_headset_cli to be on PATH.
        // TODO(LennardKittner): improve PATH handling / installer guidance for Windows.
        let cli_str = cli_path.to_string_lossy();
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(&["/c", "start", "", "cmd", "/k", &format!("{} --eq", cli_str)]);
        let _ = cmd.spawn();
    }
}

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
