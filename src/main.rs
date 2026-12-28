#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod status_tray;
#[cfg(target_os = "linux")]
mod system_mute;

#[cfg(not(target_os = "linux"))]
mod status_tray_not_linux;

#[cfg(not(target_os = "macos"))]
mod tray_battery_icon_state;

#[cfg(target_os = "linux")]
mod linux_main;
#[cfg(target_os = "windows")]
mod windows_main;

#[cfg(target_os = "linux")]
use crate::linux_main::mmain;
#[cfg(target_os = "windows")]
use crate::windows_main::mmain;

//TODO:
// - handle eq stuff
// - README
// - decide what should be pub and what pub(crate)
// - move more stuff into modules
// - persist setting to file probably the application argument struct
//
// Windows
// - one todo in code
// - let main app take the same args as cli to allow chaining of initial state
// - test

#[tokio::main]
async fn main() {
    mmain().await;
}
