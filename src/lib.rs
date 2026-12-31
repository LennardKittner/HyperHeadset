// #![warn(missing_docs)]

use std::{sync::OnceLock, time::Duration};

pub mod headset;
pub mod properties;

#[cfg(feature = "app")]
pub mod arguments;

#[cfg(feature = "eq-support")]
pub mod eq;

#[cfg(all(feature = "app", target_os = "linux"))]
pub mod socket_server;

#[cfg(all(feature = "app", target_os = "linux"))]
pub mod udev_rule;

pub use properties::{
    PropertyDescriptor, PropertyDescriptorWrapper, PropertyType, format_int_value,
};

pub const CHANNEL_BUFFER_SIZE: usize = 128;
pub const DELAY_BETWEEN_RECONNECT_ATTEMPS: Duration = Duration::from_millis(500);

/// Whether the app should use verbose logging
pub static VERBOSE: OnceLock<bool> = OnceLock::new();

/// only prints in debug mode or when verbose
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
        if *$crate::VERBOSE.get().unwrap_or(&false) {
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
