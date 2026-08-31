#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod status_tray;

#[cfg(not(target_os = "linux"))]
mod status_tray_not_linux;

#[cfg(not(target_os = "macos"))]
mod tray_battery_icon_state;

#[cfg(feature = "eq-support")]
use hyper_headset::eq::session::EqSession;
use hyper_headset::{
    arguments::VERBOSE,
    udev_rule::{act_as_askpass_handler, prompt_user_for_udev_rule},
    CHANNEL_BUFFER_SIZE,
};
use tokio::{select, time};

#[cfg(not(target_os = "linux"))]
fn main() {
    use clap::ArgAction;
    use std::sync::mpsc;

    use hyper_headset::devices::{DeviceEvent, DeviceProperties};
    use hyper_headset::warn_eq_unavailable_once;
    use hyper_headset::VERBOSE;
    use winit::event_loop::{ControlFlow, EventLoop, EventLoopProxy};

    use crate::status_tray_not_linux::TrayApp;

    // The user event is the device state; `None` means no compatible device.
    let event_loop: EventLoop<Option<DeviceProperties>> =
        EventLoop::with_user_event().build().unwrap();
    let proxy: EventLoopProxy<Option<DeviceProperties>> = event_loop.create_proxy();
    event_loop.set_control_flow(ControlFlow::Wait);

    let (tx, rx) = mpsc::channel::<DeviceEvent>();

    std::thread::spawn(move || {
        use std::time::Duration;

        use clap::{Arg, Command};
        use enigo::{Direction, Enigo, Key, Keyboard, Settings};

        use hyper_headset::devices::connect_compatible_device;

        let matches = Command::new(env!("CARGO_PKG_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .disable_version_flag(false)
        .author(env!("CARGO_PKG_AUTHORS"))
        .about("A tray application for monitoring HyperX headsets.")
        .arg(
            Arg::new("refresh-interval")
                .long("refresh-interval")
                .alias("refresh_interval")
                .required(false)
                .help("Set the refresh interval (in seconds)")
                .default_value("3")
                .value_parser(clap::value_parser!(u64)),
        )
        .arg(
            Arg::new("press-mute-key")
                .long("press-mute-key")
                .alias("press_mute_key")
                .required(false)
                .help("The app will simulate pressing the microphone mute key whoever the headsets is muted or unmuted.")
                .default_value("true")
                .value_parser(clap::value_parser!(bool)),
        )
        .arg(Arg::new("verbose")
            .long("verbose")
            .short('v')
            .action(ArgAction::SetTrue)
            .required(false)
            .help("Use verbose output ")
        )
        .get_matches();

        VERBOSE.set(matches.get_flag("verbose")).unwrap();

        let press_mute_key = *matches.get_one::<bool>("press-mute-key").unwrap_or(&true);
        let mut enigo = if press_mute_key {
            match Enigo::new(&Settings::default()) {
                Ok(enigo) => Some(enigo),
                Err(e) => {
                    eprintln!("Virtual mute key failed to initialize: {e}");
                    None
                }
            }
        } else {
            None
        };
        let refresh_interval = *matches.get_one::<u64>("refresh-interval").unwrap_or(&3);
        let refresh_interval = Duration::from_secs(refresh_interval);

        #[cfg(feature = "eq-support")]
        let mut eq = EqSession::new();

        loop {
            // (Re-)connect to device
            let mut device = loop {
                use hyper_headset::DELAY_BETWEEN_RECONNECT_ATTEMPS;

                match connect_compatible_device() {
                    Ok(d) => break d,
                    Err(e) => {
                        let _ = proxy.send_event(None);
                        eprintln!("Connecting failed with error: {e}")
                    }
                }
                std::thread::sleep(Duration::from_secs(DELAY_BETWEEN_RECONNECT_ATTEMPS));
            };

            #[cfg(feature = "eq-support")]
            if let Some(ref mut eq) = eq {
                if let Some(dev) = device.hid_mut() {
                    eq.bind_device(&mut **dev);
                }
            }
            #[cfg(not(feature = "eq-support"))]
            warn_eq_unavailable_once(device.device_properties().can_set_equalizer);

            // Run tick loop while connected
            let mut run_counter = 0;
            loop {
                let mute_state = device.device_properties().muted;
                match if run_counter % 30 == 0 {
                    device.active_refresh_state()
                } else {
                    device.passive_refresh_state()
                } {
                    Ok(()) => (),
                    Err(error) => {
                        eprintln!("{error}");
                        let _ = proxy.send_event(Some(device.device_properties()));
                        break; // exit tick loop to retry connection in the outer loop
                    }
                };
                if mute_state.is_some() && mute_state != device.device_properties().muted {
                    if let Some(enigo) = &mut enigo {
                        if let Err(e) = enigo.key(Key::F20, Direction::Click) {
                            eprintln!("Failed to press key on mute: {e}");
                        }
                    }
                }

                // Process tray device commands
                // with the default refresh_interval the state is only actively queried every 3min
                // querying the device too frequently can lead to instability
                let first = rx.recv_timeout(refresh_interval);
                // Spam-selecting EQ presets queues one event per click, but only the last
                // selection matters, so defer EQ commands and only apply the latest one.
                let mut pending_eq = None;
                for command in first.into_iter().chain(rx.try_iter()) {
                    if matches!(command, DeviceEvent::EqualizerPreset(_)) {
                        pending_eq = Some(command);
                        continue;
                    }
                    let _ = device.try_apply(command);
                    let _ = device.passive_refresh_state();
                    let _ = device.active_refresh_state();
                }
                if let Some(command) = pending_eq {
                    let _ = device.try_apply(command);
                    // EQ state is app-managed and never read back from any device, but the
                    // refresh also polls unrelated properties — only skip it for devices
                    // confirmed to gain nothing from it (see skip_refresh_after_eq_write).
                    if !device.skip_refresh_after_eq_write() {
                        let _ = device.active_refresh_state();
                    }
                }

                // Per-tick EQ session work: pick up watcher changes, sync
                // active preset on reconnect.
                #[cfg(feature = "eq-support")]
                if let Some(ref mut eq) = eq {
                    if let Some(dev) = device.hid_mut() {
                        eq.load_if_config_changed(&mut **dev);
                        eq.sync_if_reconnected(&mut **dev);
                    }
                }

                let _ = proxy.send_event(Some(device.device_properties()));
                run_counter += 1;
            }
        }
    });

    let tray_proxy = event_loop.create_proxy();
    event_loop
        .run_app(&mut TrayApp::new(tx, tray_proxy))
        .unwrap();
}

//TODO:
// - handle eq stuff

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() {
    use clap::ArgAction;
    use clap::{Arg, Command};
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};
    use hyper_headset::socket::SocketHandler;
    use hyper_headset::warn_eq_unavailable_once;
    use std::time::Duration;
    use tokio::sync::mpsc;

    use hyper_headset::devices::{connect_compatible_device, DeviceEvent};
    use status_tray::{StatusTray, TrayHandler};

    if let Ok(name) = std::env::current_exe() {
        if let Some(name) = name.to_str() {
            if let Ok(askpass) = std::env::var("SUDO_ASKPASS") {
                if name == askpass {
                    act_as_askpass_handler();
                }
            }
        }
    }

    let allow_socket = std::env::var("NO_SOCKET").is_err();

    // This is blocking, which is not good inside a tokio async function. However, it only happens
    // once on startup and only if the rules do not exist.
    // So making this async is not worth the effort.
    prompt_user_for_udev_rule();
    let matches = Command::new(env!("CARGO_PKG_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .disable_version_flag(false)
        .author(env!("CARGO_PKG_AUTHORS"))
        .about("A tray application for monitoring HyperX headsets.")
        .arg(
            Arg::new("refresh-interval")
                .long("refresh-interval")
                .alias("refresh_interval")
                .required(false)
                .help("Set the refresh interval (in seconds)")
                .default_value("3")
                .value_parser(clap::value_parser!(u64)),
        )
        .arg(
            Arg::new("press-mute-key")
                .long("press-mute-key")
                .alias("press_mute_key")
                .required(false)
                .help("The app will simulate pressing the microphone mute key whoever the headsets is muted or unmuted.")
                .default_value("true")
                .value_parser(clap::value_parser!(bool)),
        )
        .arg(Arg::new("verbose")
            .long("verbose")
            .short('v')
            .action(ArgAction::SetTrue)
            .required(false)
            .help("Use verbose output ")
        )
        .arg(Arg::new("monochrome_icons")
            .long("monochrome-icons")
            .action(ArgAction::SetTrue)
            .required(false)
            .help("Use the symbolic (monochrome) variants of the system tray icons")
        )
        .get_matches();

    let press_mute_key = *matches.get_one::<bool>("press-mute-key").unwrap_or(&true);
    let mut enigo = if press_mute_key {
        match Enigo::new(&Settings::default()) {
            Ok(enigo) => Some(enigo),
            Err(e) => {
                eprintln!("Virtual mute key failed to initialize: {e}");
                None
            }
        }
    } else {
        None
    };
    VERBOSE.set(matches.get_flag("verbose")).unwrap();
    let monochrome_icons = matches.get_flag("monochrome_icons");

    let refresh_interval = *matches.get_one::<u64>("refresh-interval").unwrap_or(&3);
    let refresh_interval = Duration::from_secs(refresh_interval);

    let (tx, mut rx) = mpsc::channel(CHANNEL_BUFFER_SIZE);
    let tray_handler = match TrayHandler::new(StatusTray::new(tx, monochrome_icons)).await {
        Ok(tray) => tray,
        Err(e) => {
            eprintln!("Failed to create the tray with error: {e:?}");
            return;
        }
    };

    #[cfg(feature = "eq-support")]
    let mut eq = EqSession::new();

    let mut socket_handler = if allow_socket && !SocketHandler::socket_present() {
        Some(match SocketHandler::new().await {
            Ok(handler) => handler,
            Err(err) => {
                eprintln!("Failed to open socket with error: {err}");
                return;
            }
        })
    } else {
        None
    };

    loop {
        // (Re-)connect to device
        let mut device = loop {
            use hyper_headset::DELAY_BETWEEN_RECONNECT_ATTEMPS;

            match connect_compatible_device(socket_handler.is_some()) {
                Ok(d) => break d,
                Err(e) => {
                    tray_handler.clear_state().await;
                    eprintln!("Connecting failed with error: {e}");
                }
            }
            tokio::time::sleep(DELAY_BETWEEN_RECONNECT_ATTEMPS).await;
        };

        #[cfg(feature = "eq-support")]
        if let Some(ref mut eq) = eq {
            if let Some(dev) = device.hid_mut() {
                eq.bind_device(&mut **dev);
            }
        }
        #[cfg(not(feature = "eq-support"))]
        warn_eq_unavailable_once(device.device_properties().can_set_equalizer);

        // Run tick loop while connected
        let mut run_counter = 0;
        loop {
            let mute_state = device.device_properties().muted;
            match if run_counter % 30 == 0 {
                device.active_refresh_state()
            } else {
                device.passive_refresh_state()
            } {
                Ok(()) => (),
                Err(error) => {
                    eprintln!("{error}");
                    tray_handler.update(&device.device_properties()).await;
                    break; // exit tick loop to retry connection in the outer loop
                }
            };
            if mute_state.is_some() && mute_state != device.device_properties().muted {
                if let Some(enigo) = &mut enigo {
                    if let Err(e) = enigo.key(Key::MicMute, Direction::Click) {
                        eprintln!("Failed to press key on mute: {e}");
                    }
                }
            }

            // Process tray device commands
            // with the default refresh_interval the state is only actively queried every 3min
            // querying the device too frequently can lead to instability
            let mut buffer = Vec::new();
            if let Some(socket_handler) = &mut socket_handler {
                select! {
                    _ = rx.recv_many(&mut buffer, CHANNEL_BUFFER_SIZE) => {
                    }
                    _ = socket_handler.recv_client_commands() => {
                    }
                    _ = time::sleep(refresh_interval) => {
                    }
                }
                socket_handler.handle_client_requests(&mut device).await;
            } else {
                let _ = tokio::time::timeout(
                    refresh_interval,
                    rx.recv_many(&mut buffer, CHANNEL_BUFFER_SIZE),
                )
                .await;
            }

            // Spam-selecting EQ presets queues one event per click, but only the last
            // selection matters, so defer EQ commands and only apply the latest one.
            let mut pending_eq = None;
            for command in buffer {
                if matches!(command, DeviceEvent::EqualizerPreset(_)) {
                    pending_eq = Some(command);
                    continue;
                }
                let _ = device.try_apply(command);
                let _ = device.passive_refresh_state();
                let _ = device.active_refresh_state();
            }
            if let Some(command) = pending_eq {
                let _ = device.try_apply(command);
                // EQ state is app-managed and never read back from any device, but the
                // refresh also polls unrelated properties — only skip it for devices
                // confirmed to gain nothing from it (see skip_refresh_after_eq_write).
                if !device.skip_refresh_after_eq_write() {
                    let _ = device.active_refresh_state();
                }
            }

            // Per-tick EQ session work: pick up watcher changes, sync
            // active preset on reconnect.
            #[cfg(feature = "eq-support")]
            if let Some(ref mut eq) = eq {
                if let Some(dev) = device.hid_mut() {
                    eq.load_if_config_changed(&mut **dev);
                    eq.sync_if_reconnected(&mut **dev);
                }
            }

            tray_handler.update(&device.device_properties()).await;

            run_counter += 1;
        }
    }
}
