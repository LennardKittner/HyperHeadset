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
    CHANNEL_BUFFER_SIZE,
    arguments::VERBOSE,
    debug_log_error,
    udev_rule::{act_as_askpass_handler, prompt_user_for_udev_rule},
};
use tokio::{select, time};

#[cfg(not(target_os = "linux"))]
fn main() {
    use clap::ArgAction;
    use std::sync::mpsc;

    use hyper_headset::VERBOSE;
    use hyper_headset::devices::{DeviceEvent, DeviceProperties};
    use hyper_headset::warn_eq_unavailable_once;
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
// - test on windows / linux
// - README
// - decide what should be pub and what pub(crate)
// - update subscriber in cli
// - let main app take the same args as cli to allow chaining of initial state

/// How long to wait for the system mute to follow the first MicMute press before deciding that
/// nothing handles the key.
#[cfg(target_os = "linux")]
const MIC_MUTE_KEY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Makes the system mute follow the headset's by pressing MicMute, for `--press-mute-key`.
#[cfg(target_os = "linux")]
struct SystemMute {
    enigo: enigo::Enigo,
    /// Whether pressing MicMute changes the system mute, found out on the first press. It
    /// doesn't where nothing handles the key (e.g. Hyprland without a bind for it).
    key_sets_mute: Option<bool>,
}

#[cfg(target_os = "linux")]
impl SystemMute {
    fn new(enigo: enigo::Enigo) -> Self {
        Self {
            enigo,
            key_sets_mute: None,
        }
    }

    /// Makes the system mute follow the headset's after it changed from `was_muted` to `muted`.
    fn sync(&mut self, was_muted: Option<bool>, muted: Option<bool>) {
        use hyper_headset::{debug_println, is_default_microphone_muted};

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
    use hyper_headset::is_default_microphone_muted;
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
    if let Err(e) = hyper_headset::set_default_microphone_mute(muted) {
        eprintln!("Failed to set the system mute: {e}");
    }
}

/// Applies a device state update to the system mute, audio switcher, tray and socket subscribers.
#[cfg(target_os = "linux")]
async fn sync_device_state(
    props: Option<&hyper_headset::devices::DeviceProperties>,
    muted: &mut Option<bool>,
    system_mute: &mut Option<SystemMute>,
    audio_switcher: &mut hyper_headset::audio_switcher::AudioSwitcher,
    tray_handler: &status_tray::TrayHandler,
    socket_handler: Option<&hyper_headset::socket_server::SocketHandler>,
) {
    let status = if let Some(props) = props {
        if let Some(system_mute) = system_mute.as_mut() {
            system_mute.sync(*muted, props.muted);
        }
        *muted = props.muted;
        audio_switcher.sync(props);
        tray_handler.update(props).await;
        Ok(props.clone())
    } else {
        *muted = None;
        tray_handler.clear_state().await;
        Err(hyper_headset::devices::DeviceError::NoDeviceFound())
    };
    if let Some(socket_handler) = socket_handler {
        socket_handler.update_subscribers(&status).await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() {
    use clap::ArgAction;
    use clap::{Arg, Command};
    use enigo::{Enigo, Settings};
    use hyper_headset::async_device::AsyncHeadset;
    use hyper_headset::audio_switcher::AudioSwitcher;
    use hyper_headset::devices::DeviceError;
    use hyper_headset::socket_server::SocketHandler;
    use status_tray::{StatusTray, TrayHandler};
    use std::sync::{Arc, atomic::AtomicBool};
    use std::time::Duration;
    use tokio::sync::mpsc;

    if let Ok(name) = std::env::current_exe()
        && let Some(name) = name.to_str()
        && let Ok(askpass) = std::env::var("SUDO_ASKPASS")
        && name == askpass
    {
        act_as_askpass_handler();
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
        .arg(
            Arg::new("auto-switch-audio")
                .long("auto-switch-audio")
                .alias("auto_switch_audio")
                .required(false)
                .help("Automatically switch the default audio output when the headset connects or disconnects")
                .default_value("false")
                .default_missing_value("true")
                .num_args(0..=1)
                .value_parser(clap::value_parser!(bool)),
        )
        .arg(
            Arg::new("fallback-sink")
                .long("fallback-sink")
                .alias("fallback_sink")
                .required(false)
                .help("Audio output sink name to switch to when the headset disconnects (defaults to the previously active sink)")
                .value_name("SINK"),
        )
        .get_matches();

    let press_mute_key = *matches.get_one::<bool>("press-mute-key").unwrap_or(&true);
    let mut system_mute = if press_mute_key {
        match Enigo::new(&Settings::default()) {
            Ok(enigo) => Some(SystemMute::new(enigo)),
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
    let auto_switch_enabled = Arc::new(AtomicBool::new(
        *matches
            .get_one::<bool>("auto-switch-audio")
            .unwrap_or(&false),
    ));
    let fallback_sink = matches.get_one::<String>("fallback-sink").cloned();
    let mut audio_switcher = AudioSwitcher::new(Arc::clone(&auto_switch_enabled), fallback_sink);

    let refresh_interval = *matches.get_one::<u64>("refresh-interval").unwrap_or(&3);
    let refresh_interval = Duration::from_secs(refresh_interval);

    let (tray_sender, mut tray_receiver) = mpsc::channel(CHANNEL_BUFFER_SIZE);
    let tray_handler = match TrayHandler::new(StatusTray::new(
        tray_sender,
        monochrome_icons,
        Arc::clone(&auto_switch_enabled),
    ))
    .await
    {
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

    let mut device = AsyncHeadset::new(socket_handler.is_some() || !allow_socket);
    let mut muted: Option<bool> = None;
    // Poll for tray-toggled audio switch changes without starving the other branches.
    let mut state_interval = time::interval_at(
        time::Instant::now() + Duration::from_millis(100),
        Duration::from_millis(100),
    );

    // Run tick loop while connected
    loop {
        // Process tray device commands
        // with the default refresh_interval the state is only actively queried every 3min
        // querying the device too frequently can lead to instability
        let mut buffer = Vec::new();
        if let Some(socket_handler) = &mut socket_handler {
            select! {
                _ = tray_receiver.recv_many(&mut buffer, CHANNEL_BUFFER_SIZE) => {
                    let _ = device.try_apply(buffer).await;
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        Some(socket_handler),
                    ).await;
                }
                _ = socket_handler.recv_client_commands() => {
                    socket_handler.handle_client_requests(&mut device).await;
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        Some(socket_handler),
                    ).await;
                }
                _ = device.wait_for_update() => {
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        Some(socket_handler),
                    ).await;
                }
                //TODO: difference between state_interval and timeout
                _ = state_interval.tick() => {
                    if audio_switcher.enabled_changed() {
                        sync_device_state(
                            device.device_properties().as_ref(),
                            &mut muted,
                            &mut system_mute,
                            &mut audio_switcher,
                            &tray_handler,
                            Some(socket_handler),
                        ).await;
                    }
                }
                _ = time::sleep(refresh_interval) => {
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        Some(socket_handler),
                    ).await;
                }
            }
        } else {
            select! {
                _ = tray_receiver.recv_many(&mut buffer, CHANNEL_BUFFER_SIZE) => {
                    let _ = device.try_apply(buffer).await;
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        None,
                    ).await;
                }
                _ = device.wait_for_update() => {
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        None,
                    ).await;
                }
                _ = state_interval.tick() => {
                    if audio_switcher.enabled_changed() {
                        sync_device_state(
                            device.device_properties().as_ref(),
                            &mut muted,
                            &mut system_mute,
                            &mut audio_switcher,
                            &tray_handler,
                            None,
                        ).await;
                    }
                }
                _ = time::sleep(refresh_interval) => {
                    sync_device_state(
                        device.device_properties().as_ref(),
                        &mut muted,
                        &mut system_mute,
                        &mut audio_switcher,
                        &tray_handler,
                        None,
                    ).await;
                }
            }
        }

        let mut major_error_encountered = false;
        while let Ok(err) = device.drain_error() {
            if !err.is_minor_error() {
                major_error_encountered = true;
            }
            debug_log_error!(Err::<(), DeviceError>(err));
        }

        if major_error_encountered {
            tray_handler.clear_state().await;
            continue;
        }
    }
}
