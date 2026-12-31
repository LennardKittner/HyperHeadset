#[cfg(feature = "eq-editor")]
mod eq_editor;

use clap::Parser;
use hyper_headset::VERBOSE;
use hyper_headset::arguments::{ArgumentSet, MetaInfo, handle_arguments_async, prep_for_parsing};
use hyper_headset::headset::async_device::AsyncHeadset;
#[cfg(target_os = "linux")]
use hyper_headset::headset::socket_client::get_socket_path;
use hyper_headset::headset::{ConnectOptions, DeviceError, Headset};
#[cfg(target_os = "linux")]
use hyper_headset::udev_rule::run_udev_startup_checks;
use hyper_headset::{
    arguments::{ApplicationArguments, create_command_for_headset, handle_arguments},
    headset::connect_compatible_device,
};
use std::io::{self, Write};
#[cfg(feature = "eq-support")]
use std::ptr::eq;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::select;
use tokio::time;

/// handle commands received via std in and print the answer
async fn handle_std_in(input: &str, device: &mut AsyncHeadset, cli_subscriber: &mut bool) {
    if input.trim().is_empty() {
        print!("> ");
        let _ = std::io::stdout().flush();
        return;
    }
    let arguments = match ApplicationArguments::try_parse_from_with(
        ArgumentSet::Server,
        &device.device_properties(),
        prep_for_parsing(input),
    ) {
        Ok(args) => args,
        Err(err) => {
            print!("{}\n> ", err.to_string().trim());
            let _ = std::io::stdout().flush();
            return;
        }
    };
    let result = match handle_arguments_async(ArgumentSet::Server, &arguments, device).await {
        Ok((info, result)) => {
            if info == MetaInfo::NewSubscriber {
                *cli_subscriber = !*cli_subscriber;
            }
            result
        }
        Err(err) => err.to_string(),
    };
    print!("{}\n> ", result.trim());
    let _ = std::io::stdout().flush();
}

/// print updated state
fn update_cli_subscriber(device: &mut AsyncHeadset) {
    let properties = device
        .device_properties()
        .ok_or(DeviceError::NoDeviceFound(String::new()));
    match properties {
        Ok(properties) => println!("{}", properties.to_json()),
        Err(e) => {
            let response =
                serde_json::to_string_pretty(&e).unwrap_or("Serialization failed".to_string());
            eprintln!("{}", response);
        }
    }
}

async fn run_server_loop(
    previous_device: Option<Headset>,
    refresh_interval: Duration,
) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    use hyper_headset::socket_server::SocketHandler;

    #[cfg(target_os = "linux")]
    let mut socket_handler = if !SocketHandler::socket_present() {
        println!("Starting socket at {}", get_socket_path());
        Some(SocketHandler::new().await?)
    } else {
        None
    };
    let mut std_in_reader = BufReader::new(tokio::io::stdin());

    let connect_options = ConnectOptions {
        #[cfg(target_os = "linux")]
        use_socket: socket_handler.is_none(),
    };

    let mut device = if let Some(previous_device) = previous_device {
        AsyncHeadset::from_sync_device(connect_options, previous_device)
    } else {
        AsyncHeadset::new(connect_options)
    };
    let mut cli_subscriber = false;

    print!("> ");
    let _ = std::io::stdout().flush();
    // Run tick loop while connected
    loop {
        let mut std_in_buffer = String::new();
        #[cfg(target_os = "linux")]
        if let Some(socket_handler) = &mut socket_handler {
            select! {
            _ = socket_handler.recv_client_commands() => {
                socket_handler.handle_client_requests(&mut device).await;
            },
            _ = std_in_reader.read_line(&mut std_in_buffer) => {
                handle_std_in(&std_in_buffer, &mut device, &mut cli_subscriber).await;
            },
            _ = device.wait_for_update() => {
                socket_handler
                    .update_subscribers(
                        &device
                            .device_properties()
                            .ok_or(DeviceError::NoDeviceFound(String::new())),
                    )
                    .await;
                if cli_subscriber {
                    update_cli_subscriber(&mut device);
                }
            }
            _ = time::sleep(refresh_interval) => {},
            }
        } else {
            select! {
            _ = std_in_reader.read_line(&mut std_in_buffer) => {
                handle_std_in(&std_in_buffer, &mut device, &mut cli_subscriber).await;
            },
            _ = device.wait_for_update() => {
                if cli_subscriber {
                    update_cli_subscriber(&mut device);
                }
            }
            _ = time::sleep(refresh_interval) => {},
            }
        }

        #[cfg(not(target_os = "linux"))]
        {
            select! {
            _ = std_in_reader.read_line(&mut std_in_buffer) => {
                handle_std_in(&std_in_buffer, &mut device, &mut cli_subscriber).await;
            },
            _ = device.wait_for_update() => {
                if cli_subscriber {
                    update_cli_subscriber(&mut device);
                }
            }
            _ = time::sleep(refresh_interval) => {},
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
    }
}

// Frequency-to-index mapping for CLI band references.
// Must stay in sync with hyper_headset::eq::EQ_FREQUENCIES.
#[cfg(feature = "eq-support")]
const EQ_FREQUENCIES: [(u32, u8); 10] = [
    (32, 0),
    (64, 1),
    (125, 2),
    (250, 3),
    (500, 4),
    (1000, 5),
    (2000, 6),
    (4000, 7),
    (8000, 8),
    (16000, 9),
];

/// Parse a band reference string into a band index (0-9).
///
/// Accepts either:
/// - A bare integer 0-9 (interpreted as band INDEX, not frequency)
/// - A frequency with suffix: e.g. "1khz", "64hz", "250Hz", "16KHZ"
///   Suffixes are case-insensitive. The trailing 'z' is optional (e.g. "1kh" works).
#[cfg(feature = "eq-support")]
fn parse_band_ref(s: &str) -> Result<u8, String> {
    let s = s.trim();

    // Try bare integer first
    if let Ok(index) = s.parse::<u8>() {
        if index > 9 {
            return Err(format!("Band index '{}' out of range. Must be 0-9.", index));
        }
        return Ok(index);
    }

    // Try frequency with suffix
    let lower = s.to_ascii_lowercase();

    // Match patterns: <number>khz, <number>kh, <number>hz, <number>h
    // We find where the numeric part ends and the suffix begins
    let num_end = lower
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .ok_or_else(|| {
            format!(
                "Invalid band reference '{}'. Use a band index (0-9) or frequency like '1khz', '250hz'.",
                s
            )
        })?;

    let (num_str, suffix) = lower.split_at(num_end);
    let base_freq: f64 = num_str
        .parse()
        .map_err(|_| format!("Invalid number '{}' in band reference '{}'.", num_str, s))?;

    // Parse suffix to determine multiplier
    let freq_hz: u32 = match suffix {
        "khz" | "kh" | "k" => (base_freq * 1000.0) as u32,
        "hz" | "h" => base_freq as u32,
        _ => {
            return Err(format!(
                "Unknown frequency suffix '{}' in '{}'. Use 'hz' or 'khz'.",
                suffix, s
            ));
        }
    };

    // Look up frequency in the mapping
    for &(freq, index) in &EQ_FREQUENCIES {
        if freq == freq_hz {
            return Ok(index);
        }
    }

    let valid_freqs: Vec<String> = EQ_FREQUENCIES
        .iter()
        .map(|&(f, i)| {
            if f >= 1000 {
                format!("{}khz({})", f / 1000, i)
            } else {
                format!("{}hz({})", f, i)
            }
        })
        .collect();
    Err(format!(
        "Frequency {}Hz does not match any EQ band. Valid frequencies: {}",
        freq_hz,
        valid_freqs.join(", ")
    ))
}

/// Parse a "BAND=DB" pair into (band_index, db_value).
#[cfg(feature = "eq-support")]
fn parse_eq_pair(s: &str) -> Result<(u8, f32), String> {
    let (band_str, db_str) = s.split_once('=').ok_or_else(|| {
        format!(
            "Invalid EQ pair '{}'. Expected format: BAND=DB (e.g. '5=-12.0' or '1khz=3.0').",
            s
        )
    })?;

    let band_index = parse_band_ref(band_str)?;

    let db_value: f32 = db_str.parse().map_err(|_| {
        format!(
            "Invalid dB value '{}' in '{}'. Expected a number like '3.0' or '-12'.",
            db_str, s
        )
    })?;

    if !(-12.0..=12.0).contains(&db_value) {
        return Err(format!(
            "dB value {} is out of range. Must be between -12.0 and 12.0.",
            db_value
        ));
    }

    Ok((band_index, db_value))
}

fn handle_cli_interaction(device: &mut Headset) {
    let _can_set_eq = device.device_properties().can_set_equalizer;

    #[cfg(not(feature = "eq-support"))]
    if _can_set_eq {
        eprintln!(
            "Tip: This headset supports EQ. Rebuild with --features eq-support for EQ presets, or --features eq-editor for the TUI equalizer."
        );
    }
    #[cfg(all(feature = "eq-support", not(feature = "eq-editor")))]
    if _can_set_eq {
        eprintln!(
            "Tip: This headset supports EQ. Rebuild with --features eq-editor for the TUI equalizer."
        );
    }

    // EQ TUI editor (--eq) - returns early
    #[cfg(feature = "eq-editor")]
    {
        if matches.get_flag("eq") {
            use crate::eq_editor::{EditorResult, EqEditor};
            use hyper_headset::eq::presets;

            if let Some(dev) = device.hid_mut() {
                // Capture current profile state before TUI starts (for restore on cancel)
                let previous_profile = presets::load_selected_profile();

                let editor = EqEditor::new();
                match editor.run(Some(&mut **dev)) {
                    Ok(EditorResult::Saved { name, bands }) => {
                        // Save preset file
                        let preset = presets::EqPreset {
                            name: name.clone(),
                            bands,
                        };
                        if let Err(err) = presets::save_preset(&preset) {
                            eprintln!("Failed to save preset: {:?}", err);
                        }
                        // Always keep TUI.json in sync with last TUI session state
                        if name != "TUI" {
                            let tui_preset = presets::EqPreset {
                                name: "TUI".to_string(),
                                bands,
                            };
                            if let Err(err) = presets::save_preset(&tui_preset) {
                                eprintln!("Failed to update TUI preset: {:?}", err);
                            }
                        }
                        // TUI sends bands live — headset already has them, so synced=true
                        let profile = presets::SelectedProfile {
                            active_preset: Some(name.clone()),
                            synced: true,
                        };
                        if let Err(err) = presets::save_selected_profile(&profile) {
                            eprintln!("Failed to save selected profile: {:?}", err);
                        }
                        println!("EQ preset '{}' saved.", name);
                        std::process::exit(0);
                    }
                    Ok(EditorResult::Cancelled { name }) => {
                        // Restore previous profile with its original synced state
                        let profile = presets::SelectedProfile {
                            active_preset: Some(name),
                            synced: previous_profile.synced,
                        };
                        if let Err(err) = presets::save_selected_profile(&profile) {
                            eprintln!("Failed to restore selected profile: {:?}", err);
                        }
                        println!("EQ editing cancelled.");
                        std::process::exit(0);
                    }
                    Err(e) => {
                        eprintln!("EQ editor error: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                eprintln!("ERROR: EQ editor is not supported over Bluetooth");
                std::process::exit(1);
            }
        }
    }

    if let Err(err) = device.active_refresh_state() {
        eprintln!("Error during initial state query: {err}");
        return;
    }

    // json, raw, and help are handled separately because the state should be printed after all the
    // commands have been executed and a refresh has been performed but handle_arguments does not
    // refresh the state
    let args =
        ApplicationArguments::parse_with_set(ArgumentSet::Cli, &Some(device.device_properties()));
    if let Err(err) = handle_arguments(ArgumentSet::Cli, &args, device) {
        eprintln!("{err}");
        return;
    }

    // // --eq-profile: full profile (unspecified bands reset to 0 dB)
    // // --eq-band: adjust specific bands only
    // // If both are given, --eq-profile sets the base profile, --eq-band overrides on top.
    // let mut eq_pairs: Option<Vec<(u8, f32)>> = None;
    //
    // if let Some(val) = matches.get_one::<String>("eq-profile") {
    //     // Start with all bands at 0 dB
    //     let mut eq_map: std::collections::BTreeMap<u8, f32> =
    //         (0u8..10).map(|i| (i, 0.0f32)).collect();
    //     for part in val.split(',') {
    //         let part = part.trim();
    //         if part.is_empty() {
    //             continue;
    //         }
    //         match parse_eq_pair(part) {
    //             Ok((band, db)) => {
    //                 eq_map.insert(band, db);
    //             }
    //             Err(err) => {
    //                 eprintln!("ERROR: --eq-profile: {}", err);
    //                 std::process::exit(1);
    //             }
    //         }
    //     }
    //     eq_pairs = Some(eq_map.into_iter().collect());
    // }
    //
    // if let Some(values) = matches.get_many::<String>("eq-band") {
    //     let pairs = eq_pairs.get_or_insert_with(Vec::new);
    //     for val in values {
    //         for part in val.split(',') {
    //             let part = part.trim();
    //             if part.is_empty() {
    //                 continue;
    //             }
    //             match parse_eq_pair(part) {
    //                 Ok((band, db)) => {
    //                     // Override if band already exists, otherwise append
    //                     if let Some(existing) = pairs.iter_mut().find(|(b, _)| *b == band) {
    //                         existing.1 = db;
    //                     } else {
    //                         pairs.push((band, db));
    //                     }
    //                 }
    //                 Err(err) => {
    //                     eprintln!("ERROR: --eq-band: {}", err);
    //                     std::process::exit(1);
    //                 }
    //             }
    //         }
    //     }
    // }
    //
    // if let Some(ref pairs) = eq_pairs {
    //     if let Some(dev) = device.hid_mut() {
    //         if let Some(packets) = dev.set_equalizer_bands_packets(pairs) {
    //             for packet in packets {
    //                 dev.prepare_write();
    //                 if let Err(err) = dev.write_hid_report(&packet) {
    //                     eprintln!("Failed to set equalizer with error: {:?}", err);
    //                     std::process::exit(1);
    //                 }
    //                 std::thread::sleep(Duration::from_millis(3));
    //             }
    //         } else {
    //             eprintln!("ERROR: Equalizer control is not supported on this device");
    //             std::process::exit(1);
    //         }
    //     } else {
    //         eprintln!("ERROR: Equalizer control is not supported over Bluetooth");
    //         std::process::exit(1);
    //     }
    // }

    let props = device.device_properties();

    // Populate EQ state from disk so it appears in the output.
    // Note: the firmware does not respond to EQ-query reads, so disk is the only
    // source of truth. This may be stale if EQ was changed by another tool
    // (e.g. NGenuity on Windows) — re-applying via the tray or `--eq-profile`
    // re-syncs it.
    #[cfg(feature = "eq-support")]
    let props = {
        let mut props = props;
        if props.can_set_equalizer {
            use hyper_headset::eq::presets;
            let profile = presets::load_selected_profile();
            props.active_eq_preset = profile.active_preset;
            props.eq_synced = Some(profile.synced);
        }
        props
    };

    if args.json {
        println!("{}", props.to_json());
    }
    if !args.json {
        println!("{}", props);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    run_udev_startup_checks();

    // prep help without any headset specific options
    let args = ApplicationArguments::parse();

    let _ = VERBOSE.set(args.verbose);
    let connect_options = ConnectOptions {
        #[cfg(target_os = "linux")]
        use_socket: true,
    };

    let mut device = connect_compatible_device(&connect_options);

    // print help with headset specific options
    if args.help {
        let mut command = create_command_for_headset(
            ArgumentSet::Cli,
            &device.ok().map(|d| d.device_properties()),
        );
        let _ = command.print_long_help();
        return;
    }

    match &mut device {
        Ok(device) => handle_cli_interaction(device),
        Err(e) => eprintln!("{e}"),
    }

    if args.server {
        let runtime = match tokio::runtime::Runtime::new() {
            Ok(runtime) => runtime,
            Err(err) => {
                eprintln!("Error while setting up server: {err}");
                return;
            }
        };
        if let Err(e) = runtime.block_on(run_server_loop(
            device.ok(),
            Duration::from_secs(args.refresh_interval),
        )) {
            eprintln!("Error while setting up server: {e}");
        }
    }
}
