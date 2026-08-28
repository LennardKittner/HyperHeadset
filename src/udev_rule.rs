use std::{io, process::Command, time::Duration};

use dialog::{Choice, DialogBox};

use crate::debug_println;

pub const UDEV_RULE_PATH_SYSTEM: &str = "/etc/udev/rules.d/99-HyperHeadset.rules";
pub const UDEV_RULE_PATH_USER: &str = "/usr/lib/udev/rules.d/99-HyperHeadset.rules";
pub const UDEV_RULES: &str = include_str!("./../99-HyperHeadset.rules");
pub const NO_AUTO_UDEV_ENV: &str = "HYPERHEADSET_NO_AUTO_UDEV";
pub const RULE_CREATION_DELY: Duration = Duration::from_millis(500);

/// describes the state of a udev rule
#[derive(Debug)]
enum RuleState {
    RuleExists(bool),
    RuleMatch(bool),
}

/// Check whether a rule exists and matches
fn check_rule(path: &str, rules: &str) -> RuleState {
    use std::fs;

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

/// make this application act as an askpass
pub fn act_as_askpass_handler() -> ! {
    let a = dialog::Password::new("Created rule at /usr/lib/udev/rules.d/99-HyperHeadset.rules")
        .title("HyperHeadset")
        .show()
        .expect("Failed to open dialog");
    println!("{}", a.unwrap_or("".to_string()));
    std::process::exit(0)
}

/// update the given udev rule
fn update_rule(path: &str, fall_back_path: &str, rules: &str) {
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
    std::thread::sleep(RULE_CREATION_DELY);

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

/// print the difference between the present and expected udev rules
/// TODO: maybe this should not print directly but return a String and also not take a path but a
/// String with the current rules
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

/// helper for creating a specific udev rule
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

/// handles the udev rule user interaction by prompting the user and creating the rules if necessary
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
