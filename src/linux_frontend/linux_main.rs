use clap::Parser;
use hyper_headset::{
    CHANNEL_BUFFER_SIZE, VERBOSE,
    arguments::{ApplicationArguments, ArgumentSet, create_command_for_headset},
    debug_log_error, debug_log_error_ret,
    headset::{ConnectOptions, connect_compatible_device, socket_client::get_socket_path},
    udev_rule::run_udev_startup_checks,
};
use tokio::{select, time};

use enigo::{Enigo, Settings};
use hyper_headset::headset::DeviceError;
use hyper_headset::headset::async_device::AsyncHeadset;
use hyper_headset::socket_server::SocketHandler;
use std::time::Duration;
use tokio::sync::mpsc;

use crate::{
    frontend::utils::warn_eq_unavailable_once,
    linux_frontend::{
        audio_switcher::AudioSwitcher,
        settings::{ApplicationEvent, GenericEvent},
    },
};

use super::{
    settings::ApplicationSettings,
    status_tray::{StatusTray, TrayHandler},
    system_mute::SystemMute,
};

struct ApplicationState {
    was_muted: Option<bool>,
    system_mute: Option<SystemMute>,
    audio_switcher: Option<AudioSwitcher>,
    socket_handler: Option<SocketHandler>,
    monochrome_icons: bool,
    fallback_sink: Option<String>,
    tray_handler: TrayHandler,
    device: AsyncHeadset,
}

impl ApplicationState {
    fn get_settings(&self) -> ApplicationSettings {
        ApplicationSettings {
            system_mute: self.system_mute.is_some(),
            audio_switcher: self.audio_switcher.is_some(),
            monochrome_icons: self.monochrome_icons,
        }
    }
}

/// Applies a state update to the system mute, audio switcher, tray and socket subscribers.
async fn sync_application_state(application_state: &mut ApplicationState) {
    warn_eq_unavailable_once(
        application_state
            .device
            .device_properties()
            .map(|p| p.can_set_equalizer)
            .unwrap_or(false),
    );
    let status = if let Some(props) = application_state.device.device_properties() {
        if let Some(system_mute) = application_state.system_mute.as_mut() {
            system_mute.sync(application_state.was_muted, props.muted);
        }
        application_state.was_muted = props.muted;
        if let Some(ref mut audio_switcher) = application_state.audio_switcher {
            audio_switcher.sync(&props, false);
        }
        application_state
            .tray_handler
            .update(&props, &application_state.get_settings())
            .await;
        Ok(props.clone())
    } else {
        application_state.was_muted = None;
        application_state.tray_handler.clear_state().await;
        Err(DeviceError::NoDeviceFound(String::new()))
    };
    if let Some(ref mut socket_handler) = application_state.socket_handler {
        socket_handler.update_subscribers(&status).await;
    }
}

async fn handle_tray_events(events: Vec<GenericEvent>, application_state: &mut ApplicationState) {
    let properties = application_state.device.device_properties();
    for event in events {
        match event {
            GenericEvent::DeviceEvent(device_event) => {
                let _ = application_state.device.try_apply(vec![device_event]).await;
            }
            GenericEvent::ApplicationEvent(ApplicationEvent::SyncSystemMute(true)) => {
                if application_state.system_mute.is_none()
                    && let Ok(enigo) = debug_log_error_ret!(Enigo::new(&Settings::default()))
                {
                    application_state.system_mute = Some(SystemMute::new(enigo));
                }
            }
            GenericEvent::ApplicationEvent(ApplicationEvent::SyncSystemMute(false)) => {
                application_state.system_mute = None;
            }
            GenericEvent::ApplicationEvent(ApplicationEvent::MonochromeIcons(enable)) => {
                application_state.monochrome_icons = enable;
            }
            GenericEvent::ApplicationEvent(ApplicationEvent::AutoSwitchAudio(true)) => {
                if application_state.audio_switcher.is_none() {
                    let mut new_audio_switcher =
                        AudioSwitcher::new(application_state.fallback_sink.clone());
                    if let Some(ref properties) = properties {
                        new_audio_switcher.sync(properties, true);
                    }
                    application_state.audio_switcher = Some(new_audio_switcher);
                }
            }
            GenericEvent::ApplicationEvent(ApplicationEvent::AutoSwitchAudio(false)) => {
                application_state.audio_switcher = None;
            }
        }
    }
    sync_application_state(application_state).await;
}

pub(crate) async fn mmain() {
    // This is blocking, which is not good inside a tokio async function. However, it only happens
    // once on startup and only if the rules do not exist.
    // So making this async is not worth the effort.
    run_udev_startup_checks();

    let mut connect_options = ConnectOptions {
        use_socket: std::env::var("NO_SOCKET").is_err(),
    };

    // prep help without any headset specific options
    let args = ApplicationArguments::parse();

    let _ = VERBOSE.set(args.verbose);

    let device = match connect_compatible_device(&connect_options) {
        Ok(device) => Some(device),
        Err(DeviceError::NoDeviceFound(m)) => {
            eprintln!("{m}");
            None
        }
        Err(e) => {
            eprintln!("{e:?}");
            None
        }
    };

    // print help with headset specific options
    if args.help {
        let properties = device.map(|d| d.device_properties());
        let mut command = create_command_for_headset(ArgumentSet::Tray, &properties);
        let _ = command.print_long_help();
        return;
    }

    let system_mute = if args.press_mute_key {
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

    let audio_switcher = if args.auto_switch_audio {
        Some(AudioSwitcher::new(args.fallback_sink.clone()))
    } else {
        None
    };

    let refresh_interval = Duration::from_secs(args.refresh_interval);

    let socket_handler = if connect_options.use_socket && !SocketHandler::socket_present() {
        println!("Starting socket at {}", get_socket_path());
        match SocketHandler::new().await {
            Ok(handler) => Some(handler),
            Err(err) => {
                eprintln!("Failed to open socket with error: {err}");
                return;
            }
        }
    } else {
        None
    };

    connect_options.use_socket &= socket_handler.is_none();
    let device = if let Some(device) = device {
        AsyncHeadset::from_sync_device(connect_options, device)
    } else {
        AsyncHeadset::new(connect_options)
    };

    let (tray_sender, mut tray_receiver) = mpsc::channel(CHANNEL_BUFFER_SIZE);
    let tray_handler = match TrayHandler::new(StatusTray::new(
        tray_sender,
        ApplicationSettings {
            system_mute: args.press_mute_key,
            audio_switcher: args.auto_switch_audio,
            monochrome_icons: args.monochrome_icons,
        },
    ))
    .await
    {
        Ok(tray) => tray,
        Err(e) => {
            eprintln!("Failed to create the tray with error: {e:?}");
            return;
        }
    };

    let mut application_state = ApplicationState {
        was_muted: None,
        system_mute,
        audio_switcher,
        socket_handler,
        monochrome_icons: args.monochrome_icons,
        fallback_sink: args.fallback_sink,
        tray_handler,
        device,
    };

    #[cfg(feature = "eq-support")]
    let mut eq = EqSession::new();

    // Run tick loop while connected
    loop {
        // Process tray device commands
        // with the default refresh_interval the state is only actively queried every 3min
        // querying the device too frequently can lead to instability
        let mut buffer = Vec::new();
        if let Some(socket_handler) = &mut application_state.socket_handler {
            select! {
                _ = tray_receiver.recv_many(&mut buffer, CHANNEL_BUFFER_SIZE) => {
                    handle_tray_events(
                        buffer,
                        &mut application_state
                    ).await;
                }
                _ = socket_handler.recv_client_commands() => {
                    socket_handler.handle_client_requests(&mut application_state.device).await;
                    sync_application_state(
                        &mut application_state
                    ).await;
                }
                _ = application_state.device.wait_for_update() => {
                    sync_application_state(
                        &mut application_state
                    ).await;
                }
                _ = time::sleep(refresh_interval) => {}
            }
        } else {
            select! {
                _ = tray_receiver.recv_many(&mut buffer, CHANNEL_BUFFER_SIZE) => {
                    handle_tray_events(
                        buffer,
                        &mut application_state,
                    ).await;
                }
                _ = application_state.device.wait_for_update() => {
                    sync_application_state(
                        &mut application_state,
                    ).await;
                }
                _ = time::sleep(refresh_interval) => {}
            }
        }

        let mut major_error_encountered = false;
        while let Ok(err) = application_state.device.drain_error() {
            if !err.is_minor_error() {
                major_error_encountered = true;
            }
            debug_log_error!(Err::<(), DeviceError>(err));
        }

        if major_error_encountered {
            application_state.tray_handler.clear_state().await;
            continue;
        }
    }
}
