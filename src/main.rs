#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod linux_frontend;
#[cfg(not(target_os = "linux"))]
mod non_linux_frontend;

#[cfg(target_os = "linux")]
use crate::linux_frontend::linux_main::mmain;
#[cfg(not(target_os = "linux"))]
use crate::non_linux_frontend::non_linux_main::mmain;

mod frontend;

//TODO:
// - handle eq stuff
// - README
// - decide what should be pub and what pub(crate)
// - persist setting to file probably the application argument struct
// - logging use standard crate
//
// Windows
// - one todo in code
// - let main app take the same args as cli to allow chaining of initial state
// - test

#[tokio::main]
async fn main() {
    mmain().await;
}
