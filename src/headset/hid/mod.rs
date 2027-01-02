mod cloud_alpha_wireless;
mod cloud_flight_wireless;
mod cloud_ii_core_wireless;
mod cloud_ii_wireless;
mod cloud_ii_wireless_dts;
mod cloud_iii_s_wireless;
mod cloud_iii_wireless;
mod omen_hyperx_wireless;

use self::{
    cloud_alpha_wireless::CloudAlphaWireless, cloud_flight_wireless::CloudFlightWireless,
    cloud_ii_core_wireless::CloudIICoreWireless, cloud_ii_wireless::CloudIIWireless,
    cloud_ii_wireless_dts::CloudIIWirelessDTS, cloud_iii_s_wireless::CloudIIISWireless,
    cloud_iii_wireless::CloudIIIWireless, omen_hyperx_wireless::OmenHyperXWireless,
};
use super::{
    DeviceError,
    device_properties::{DeviceEvent, DeviceProperties},
};
use crate::debug_println;
use hidapi::{HidApi, HidDevice, HidError};
use std::{collections::HashSet, fmt::Debug, time::Duration};

const PASSIVE_REFRESH_TIME_OUT: Duration = Duration::from_millis(100);
#[cfg(target_os = "windows")]
const ACTIVE_REFRESH_TIME_OUT: Duration = Duration::from_millis(200);
const LATE_REPLY_TIME_OUT: Duration = Duration::from_millis(200);
// Upper bound so a device that never stops sending can't stall an active refresh.
const MAX_LATE_READS: usize = 8;

type DeviceFactory = fn(DeviceState) -> Box<dyn Device + Send>;

struct DeviceEntry {
    vendor_ids: &'static [u16],
    product_ids: &'static [u16],
    factory: DeviceFactory,
}

const DEVICE_REGISTER: &[DeviceEntry] = &[
    DeviceEntry {
        vendor_ids: &cloud_ii_wireless::VENDOR_IDS,
        product_ids: &cloud_ii_wireless::PRODUCT_IDS,
        factory: |s| Box::new(CloudIIWireless::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &cloud_ii_wireless_dts::VENDOR_IDS,
        product_ids: &cloud_ii_wireless_dts::PRODUCT_IDS,
        factory: |s| Box::new(CloudIIWirelessDTS::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &cloud_iii_s_wireless::VENDOR_IDS,
        product_ids: &cloud_iii_s_wireless::PRODUCT_IDS,
        factory: |s| Box::new(CloudIIISWireless::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &cloud_iii_wireless::VENDOR_IDS,
        product_ids: &cloud_iii_wireless::PRODUCT_IDS,
        factory: |s| Box::new(CloudIIIWireless::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &cloud_alpha_wireless::VENDOR_IDS,
        product_ids: &cloud_alpha_wireless::PRODUCT_IDS,
        factory: |s| Box::new(CloudAlphaWireless::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &cloud_ii_core_wireless::VENDOR_IDS,
        product_ids: &cloud_ii_core_wireless::PRODUCT_IDS,
        factory: |s| Box::new(CloudIICoreWireless::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &cloud_flight_wireless::VENDOR_IDS,
        product_ids: &cloud_flight_wireless::PRODUCT_IDS,
        factory: |s| Box::new(CloudFlightWireless::new_from_state(s)),
    },
    DeviceEntry {
        vendor_ids: &omen_hyperx_wireless::VENDOR_IDS,
        product_ids: &omen_hyperx_wireless::PRODUCT_IDS,
        factory: |s| Box::new(OmenHyperXWireless::new_from_state(s)),
    },
];

const RESPONSE_BUFFER_SIZE: usize = 256;

pub(super) fn connect_hid_device() -> Result<Box<dyn Device + Send>, DeviceError> {
    let all_product_ids: Vec<u16> = DEVICE_REGISTER
        .iter()
        .flat_map(|e| e.product_ids.iter().copied())
        .collect();
    let all_vendor_ids: Vec<u16> = DEVICE_REGISTER
        .iter()
        .flat_map(|e| e.vendor_ids.iter().copied())
        .collect();
    let states = DeviceState::new(&all_product_ids, &all_vendor_ids)?;
    debug_println!("Found device selecting handler");

    // Linux/macOS: take the first matching interface. hidapi enumerates one
    // entry per HID interface; the first one is the control interface for
    // every supported device. Probing every interface (as Windows does) sends
    // a burst of HID writes per connect attempt, which has been observed to
    // destabilise the Cloud III S wireless dongle.
    #[cfg(not(target_os = "windows"))]
    {
        let state = states
            .into_iter()
            .next()
            .ok_or(DeviceError::NoDeviceFound(String::new()))?;
        eprintln!(
            "Connecting to {}",
            state
                .device_properties
                .device_name
                .clone()
                .unwrap_or("???".to_string())
        );
        let entry = DEVICE_REGISTER
            .iter()
            .find(|e| {
                e.vendor_ids.contains(&state.device_properties.vendor_id)
                    && e.product_ids.contains(&state.device_properties.product_id)
            })
            .ok_or(DeviceError::NoDeviceFound(String::new()))?;

        let mut device = (entry.factory)(state);
        device.init_capabilities();
        Ok(device)
    }
    // On Windows we have to probe each HID interface to find the one that
    // accepts control writes.
    #[cfg(target_os = "windows")]
    {
        let mut device = None;
        let total = states.len();
        for (idx, state) in states.into_iter().enumerate() {
            println!(
                "Try to connecting to {} (interface {}/{})",
                state
                    .device_properties
                    .device_name
                    .clone()
                    .unwrap_or("???".to_string()),
                idx + 1,
                total
            );
            let entry = DEVICE_REGISTER
                .iter()
                .find(|e| {
                    e.vendor_ids.contains(&state.device_properties.vendor_id)
                        && e.product_ids.contains(&state.device_properties.product_id)
                })
                .ok_or(DeviceError::NoDeviceFound())?;

            let mut test_device = (entry.factory)(state);
            test_device.init_capabilities();

            let probe_packet = test_device
                .get_query_packets()
                .into_iter()
                .nth(2)
                .expect("Why is there a device without packets ???");

            test_device.prepare_write();
            if let Err(_e) = test_device.write_hid_report(&probe_packet) {
                debug_println!("Failed to open: {_e:?}");
                continue;
            } else {
                if let Some(events) = test_device.wait_for_updates(ACTIVE_REFRESH_TIME_OUT) {
                    for _event in events {
                        debug_println!("got response {_event:?}");
                    }
                } else {
                    continue;
                }

                device = Some(test_device);
                break;
            }
        }
        device.ok_or(DeviceError::NoDeviceFound())
    }
}

#[derive(Debug)]
pub struct DeviceState {
    hid_device: HidDevice,
    pub device_properties: DeviceProperties,
    /// Set once any active-refresh query beyond connected-status has received a response
    /// since connecting. Whether those queries get answered varies by environment (dongle,
    /// host USB/power state, individual unit — not just device model), so this is measured
    /// per-connection rather than assumed from the device type. See
    /// `Device::skip_refresh_after_eq_write`.
    non_connected_query_ever_answered: bool,
    /// Set once a full `active_refresh_state` cycle has completed since connecting, so
    /// `skip_refresh_after_eq_write` has real evidence before it ever skips anything.
    active_refresh_attempted: bool,
}

impl DeviceState {
    fn new(product_ids: &[u16], vendor_ids: &[u16]) -> Result<Vec<Self>, DeviceError> {
        let hid_api = HidApi::new()?;
        let mut potential_devices = HashSet::new();
        let mut error = Ok(());
        debug_println!(
            "Devices: {:?}",
            hid_api
                .device_list()
                .by_ref()
                .map(|d| { (d.vendor_id(), d.product_id(), d.product_string()) })
                .collect::<Vec<(u16, u16, Option<&str>)>>()
        );
        let device_candidates: Vec<(HidDevice, u16, u16)> = hid_api
            .device_list()
            .filter_map(|info| {
                if product_ids.contains(&info.product_id())
                    && vendor_ids.contains(&info.vendor_id())
                {
                    debug_println!(
                        "Selecting: {:x}:{:x} {:?}",
                        info.vendor_id(),
                        info.product_id(),
                        info.product_string()
                    );
                    match info.open_device(&hid_api) {
                        Ok(device) => Some((device, info.product_id(), info.vendor_id())),
                        Err(e) => {
                            debug_println!(
                                "Failed to open: {:x}:{:x} {:?}: {:?}",
                                info.vendor_id(),
                                info.product_id(),
                                info.product_string(),
                                e
                            );
                            error = Err(e);
                            None
                        }
                    }
                } else {
                    if let Some(name) = info.product_string()
                        && name.contains("HyperX")
                    {
                        potential_devices.insert((
                            info.vendor_id(),
                            info.product_id(),
                            info.product_string(),
                        ));
                    }
                    None
                }
            })
            .collect();

        if device_candidates.is_empty() {
            let mut potential_device_message = String::new();
            if !potential_devices.is_empty() {
                let names = potential_devices
                    .iter()
                    .map(|e| {
                        format!(
                            "    vendorID: 0x{:04X} productID: 0x{:04X} name: {}",
                            e.0,
                            e.1,
                            e.2.unwrap_or("Unknown")
                        )
                    })
                    .collect::<Vec<String>>()
                    .join(",\n");
                potential_device_message = format!(
                    "Found the following HyperX device{}: [\n{}\n]\nHowever, either {} not supported or the product ID is not yet known.",
                    if potential_devices.len() > 1 { "s" } else { "" },
                    names,
                    if potential_devices.len() > 1 {
                        "they are"
                    } else {
                        "it is"
                    }
                );
            }
            error?;
            return Err(DeviceError::NoDeviceFound(potential_device_message));
        }

        Ok(device_candidates
            .into_iter()
            .map(|(hid_device, product_id, vendor_id)| {
                let device_name = hid_device.get_product_string().ok().flatten();
                DeviceState {
                    hid_device,
                    device_properties: DeviceProperties::new(product_id, vendor_id, device_name),
                    non_connected_query_ever_answered: false,
                    active_refresh_attempted: false,
                }
            })
            .collect())
    }

    fn update_self_with_event(&mut self, event: &DeviceEvent) {
        match event {
            DeviceEvent::BatterLevel(level) => self.device_properties.battery_level = Some(*level),
            DeviceEvent::Charging(status) => self.device_properties.charging = Some(*status),
            DeviceEvent::Muted(status) => self.device_properties.muted = Some(*status),
            DeviceEvent::MicConnected(status) => {
                self.device_properties.mic_connected = Some(*status)
            }
            DeviceEvent::AutomaticShutdownAfter(duration) => {
                self.device_properties.automatic_shutdown_after = Some(*duration)
            }
            DeviceEvent::PairingInfo(info) => self.device_properties.pairing_info = Some(*info),
            DeviceEvent::ProductColor(color) => self.device_properties.product_color = Some(*color),
            DeviceEvent::SideToneOn(side) => self.device_properties.side_tone_on = Some(*side),
            DeviceEvent::SideToneVolume(volume) => {
                self.device_properties.side_tone_volume = Some(*volume)
            }
            DeviceEvent::SurroundSound(status) => {
                self.device_properties.surround_sound = Some(*status)
            }
            DeviceEvent::VoicePrompt(on) => self.device_properties.voice_prompt_on = Some(*on),
            DeviceEvent::WirelessConnected(connected) => {
                self.device_properties.connected = Some(*connected)
            }
            DeviceEvent::Silent(silent) => self.device_properties.silent = Some(*silent),
            DeviceEvent::RequireSIRKReset(_reset) => {
                debug_println!("requested SIRK reset {_reset}");
            }
            DeviceEvent::NoiseGateActive(on) => {
                self.device_properties.noise_gate_active = Some(*on)
            }
            DeviceEvent::EqualizerPreset(name) => {
                self.device_properties.active_eq_preset = Some(name.clone());
                self.device_properties.eq_synced = Some(true);
            }
        };
    }
}

/// What a listen for reports the headset sends on its own picked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenOutcome {
    /// No reports arrived.
    Nothing,
    /// Reports arrived and were applied.
    Updated,
    /// Reports arrived and were applied, and one said the headset just connected, so the state
    /// should be actively refreshed.
    Connected,
}

pub trait Device {
    /// Write a HID report to the device.
    ///
    /// On Windows, some HyperX dongles expose commands as **Feature reports** only.
    /// In that case, `hidapi::HidDevice::write()` fails with:
    /// `WriteFile: (0x00000001) Incorrect function.`
    ///
    /// Linux/macOS hidraw paths often accept the same bytes via output reports, so this can look
    /// "Windows-exclusive". We transparently fall back to `send_feature_report` when we detect
    /// this specific failure.
    /// Adapted from PR #20 by @navrozashvili
    /// Source: https://github.com/LennardKittner/HyperHeadset/pull/20
    fn write_hid_report(&mut self, packet: &[u8]) -> Result<(), HidError> {
        match self.get_device_state_mut().hid_device.write(packet) {
            Ok(_) => Ok(()),
            Err(write_err) => {
                #[cfg(target_os = "windows")]
                {
                    if let HidError::HidApiError { message } = &write_err {
                        // Windows HID stack returns ERROR_INVALID_FUNCTION (0x1) when the device
                        // doesn't support output reports / interrupt OUT.
                        if message.contains("Incorrect function")
                            || message.contains("(0x00000001)")
                        {
                            // If the feature report also fails, prefer returning the original
                            // write() error since that's what callers attempted.
                            if let Err(_feature_err) = self
                                .get_device_state_mut()
                                .hid_device
                                .send_feature_report(packet)
                            {
                                return Err(write_err);
                            }
                            return Ok(());
                        }
                    }
                }
                Err(write_err)
            }
        }
    }

    fn get_response_buffer(&self) -> Vec<u8> {
        [0u8; RESPONSE_BUFFER_SIZE].to_vec()
    }
    fn get_charging_packet(&self) -> Option<Vec<u8>>;
    fn get_battery_packet(&self) -> Option<Vec<u8>>;
    fn set_automatic_shut_down_packet(&self, shutdown_after: Duration) -> Option<Vec<u8>>;
    fn get_automatic_shut_down_packet(&self) -> Option<Vec<u8>>;
    fn get_mute_packet(&self) -> Option<Vec<u8>>;
    fn set_mute_packet(&self, mute: bool) -> Option<Vec<u8>>;
    fn get_surround_sound_packet(&self) -> Option<Vec<u8>>;
    fn set_surround_sound_packet(&self, surround_sound: bool) -> Option<Vec<u8>>;
    fn get_mic_connected_packet(&self) -> Option<Vec<u8>>;
    fn get_pairing_info_packet(&self) -> Option<Vec<u8>>;
    fn get_product_color_packet(&self) -> Option<Vec<u8>>;
    fn get_side_tone_packet(&self) -> Option<Vec<u8>>;
    fn set_side_tone_packet(&self, side_tone_on: bool) -> Option<Vec<u8>>;
    fn get_side_tone_volume_packet(&self) -> Option<Vec<u8>>;
    fn set_side_tone_volume_packet(&self, volume: u8) -> Option<Vec<u8>>;
    fn get_voice_prompt_packet(&self) -> Option<Vec<u8>>;
    fn set_voice_prompt_packet(&self, enable: bool) -> Option<Vec<u8>>;
    fn get_wireless_connected_status_packet(&self) -> Option<Vec<u8>>;
    fn get_sirk_packet(&self) -> Option<Vec<u8>>;
    fn reset_sirk_packet(&self) -> Option<Vec<u8>>;
    fn get_silent_mode_packet(&self) -> Option<Vec<u8>>;
    fn set_silent_mode_packet(&self, silence: bool) -> Option<Vec<u8>>;
    /// Build EQ packets — one packet per band (firmware only accepts one band per write).
    /// Bands: 0=32Hz, 1=64Hz, 2=125Hz, 3=250Hz, 4=500Hz, 5=1kHz, 6=2kHz, 7=4kHz, 8=8kHz, 9=16kHz
    /// dB values: -12.0 to +12.0
    fn set_equalizer_bands_packets(&self, _bands: &[(u8, f32)]) -> Option<Vec<Vec<u8>>> {
        None
    }
    /// Whether it's safe to skip the post-write property refresh after an EQ preset write.
    /// EQ state itself is always app-managed and never read back from any device, but the
    /// refresh also polls unrelated properties (battery, mute, ...), and whether those
    /// queries get real responses depends on the environment — dongle, host USB/power
    /// state, individual unit — not just the device model; the same headset can behave
    /// differently for different users. So this is derived from what this specific
    /// connection has actually observed (via `active_refresh_state`), not assumed from
    /// device type: skip only once a full refresh cycle has run and no query beyond
    /// connected-status has ever answered.
    fn skip_refresh_after_eq_write(&self) -> bool {
        let state = self.get_device_state();
        state.active_refresh_attempted && !state.non_connected_query_ever_answered
    }
    fn get_noise_gate_packet(&self) -> Option<Vec<u8>> {
        None
    }
    fn set_noise_gate_packet(&self, _enable: bool) -> Option<Vec<u8>> {
        None
    }
    fn get_event_from_device_response(&self, response: &[u8]) -> Option<Vec<DeviceEvent>>;
    fn get_device_state(&self) -> &DeviceState;
    fn get_device_state_mut(&mut self) -> &mut DeviceState;
    fn prepare_write(&mut self) {}
    /// whether the app should periodically listen for packets from the headsets
    fn allow_passive_refresh(&mut self) -> bool;

    // Helper methods to check if features are writable
    fn can_set_mute(&self) -> bool {
        self.set_mute_packet(false).is_some()
    }
    fn can_set_surround_sound(&self) -> bool {
        self.set_surround_sound_packet(false).is_some()
    }
    fn can_set_side_tone(&self) -> bool {
        self.set_side_tone_packet(false).is_some()
    }
    fn can_set_automatic_shutdown(&self) -> bool {
        self.set_automatic_shut_down_packet(Duration::from_secs(0))
            .is_some()
    }
    fn can_set_side_tone_volume(&self) -> bool {
        self.set_side_tone_volume_packet(0).is_some()
    }
    fn can_set_voice_prompt(&self) -> bool {
        self.set_voice_prompt_packet(false).is_some()
    }
    fn can_set_silent_mode(&self) -> bool {
        self.set_silent_mode_packet(false).is_some()
    }
    fn can_set_equalizer(&self) -> bool {
        self.set_equalizer_bands_packets(&[(0, 0.0)]).is_some()
    }
    fn can_set_noise_gate(&self) -> bool {
        self.set_noise_gate_packet(true).is_some()
    }

    // Initialize capability flags in device state
    fn init_capabilities(&mut self) {
        // Collect capabilities first to avoid borrowing conflicts
        let can_set_mute = self.can_set_mute();
        let can_set_surround_sound = self.can_set_surround_sound();
        let can_set_side_tone = self.can_set_side_tone();
        let can_set_automatic_shutdown = self.can_set_automatic_shutdown();
        let can_set_side_tone_volume = self.can_set_side_tone_volume();
        let can_set_voice_prompt = self.can_set_voice_prompt();
        let can_set_silent_mode = self.can_set_silent_mode();
        let can_set_equalizer = self.can_set_equalizer();
        let can_set_noise_gate = self.can_set_noise_gate();

        // Now set them in device state
        let state = self.get_device_state_mut();
        state.device_properties.can_set_mute = can_set_mute;
        state.device_properties.can_set_surround_sound = can_set_surround_sound;
        state.device_properties.can_set_side_tone = can_set_side_tone;
        state.device_properties.can_set_automatic_shutdown = can_set_automatic_shutdown;
        state.device_properties.can_set_side_tone_volume = can_set_side_tone_volume;
        state.device_properties.can_set_voice_prompt = can_set_voice_prompt;
        state.device_properties.can_set_silent_mode = can_set_silent_mode;
        state.device_properties.can_set_equalizer = can_set_equalizer;
        state.device_properties.can_set_noise_gate = can_set_noise_gate;
    }

    fn execute_headset_specific_functionality(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }

    fn wait_for_updates(&mut self, duration: Duration) -> Option<Vec<DeviceEvent>> {
        let mut buf = self.get_response_buffer();
        let res = self
            .get_device_state()
            .hid_device
            .read_timeout(&mut buf[..], duration.as_millis() as i32)
            .ok()?;

        if res == 0 {
            return None;
        }

        self.get_event_from_device_response(&buf)
    }

    /// Like `wait_for_updates`, but after the first report also reads every report already
    /// queued. Reading only one report per tick lets a backlog build up, and acting on stale
    /// mute reports flips the system mute back and forth.
    ///
    /// Fails only if the first read fails (e.g. the dongle was unplugged). A failure after that
    /// returns the reports read so far; the next call reports the error.
    fn drain_updates(&mut self, duration: Duration) -> Result<Vec<DeviceEvent>, DeviceError> {
        // Upper bound so a device that never stops sending can't stall the tick loop.
        const MAX_REPORTS: usize = 64;
        let mut events = Vec::new();
        let mut timeout = duration.as_millis() as i32;
        for _ in 0..MAX_REPORTS {
            let mut buf = self.get_response_buffer();
            match self
                .get_device_state()
                .hid_device
                .read_timeout(&mut buf[..], timeout)
            {
                Ok(res) if res > 0 => events.extend(
                    self.get_event_from_device_response(&buf)
                        .unwrap_or_default(),
                ),
                Err(error) if events.is_empty() => return Err(error.into()),
                _ => break,
            }
            timeout = 0;
        }
        Ok(events)
    }

    fn get_query_packets(&self) -> Vec<Vec<u8>> {
        vec![
            self.get_wireless_connected_status_packet(),
            self.get_charging_packet(),
            self.get_battery_packet(),
            self.get_automatic_shut_down_packet(),
            self.get_mute_packet(),
            self.get_surround_sound_packet(),
            self.get_mic_connected_packet(),
            self.get_pairing_info_packet(),
            self.get_product_color_packet(),
            self.get_side_tone_packet(),
            self.get_side_tone_volume_packet(),
            self.get_voice_prompt_packet(),
            self.get_sirk_packet(),
            self.get_silent_mode_packet(),
            self.get_noise_gate_packet(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Applies every report that has arrived during an active refresh and returns whether
    /// there were any. A report needn't answer the latest query: replies can be late, and
    /// reports caused by another process using the headset arrive here too.
    fn read_query_replies(
        &mut self,
        timeout: Duration,
        connected_status_packet_present: bool,
    ) -> bool {
        let events = self.drain_updates(timeout).unwrap_or_default();
        for event in &events {
            self.get_device_state_mut().update_self_with_event(event);
        }
        // Anything beyond a connected-status reply (if the device is queried for one) is
        // evidence this connection gets real responses to the rest, so refreshes stay
        // worthwhile after an EQ write.
        if events.iter().any(|event| {
            !connected_status_packet_present || !matches!(event, DeviceEvent::WirelessConnected(_))
        }) {
            self.get_device_state_mut()
                .non_connected_query_ever_answered = true;
        }
        !events.is_empty()
    }

    /// Refreshes the state by querying all available information
    fn active_refresh_state(&mut self) -> Result<(), DeviceError> {
        let packets = self.get_query_packets();
        // get_query_packets() puts the connected-status query first, but it's an
        // Option: some devices (e.g. cloud_ii_wireless_dts) return None for it because
        // it has a side effect there (resets state, unmuting the headset), and
        // get_query_packets() flattens Nones away. So packets[0] is only the
        // connected-status query when the device actually emits one; otherwise every
        // response below is evidence of a real answer.
        let connected_status_packet_present = self.get_wireless_connected_status_packet().is_some();
        self.execute_headset_specific_functionality()?;

        let mut responded = false;
        for packet in packets {
            self.prepare_write();
            debug_println!("Write packet: {packet:?}");
            self.write_hid_report(&packet)?;
            responded |=
                self.read_query_replies(Duration::from_secs(1), connected_status_packet_present);
            if !matches!(
                self.get_device_state().device_properties.connected,
                Some(true)
            ) {
                break;
            }
        }
        // Replies still on their way when the loop ends, e.g. the last query's when
        // another report was queued ahead of it: read until the headset goes quiet.
        if matches!(
            self.get_device_state().device_properties.connected,
            Some(true)
        ) {
            for _ in 0..MAX_LATE_READS {
                if !self.read_query_replies(LATE_REPLY_TIME_OUT, connected_status_packet_present) {
                    break;
                }
                responded = true;
            }
        }
        self.get_device_state_mut().active_refresh_attempted = true;

        if responded {
            Ok(())
        } else {
            Err(DeviceError::NoResponse())
        }
    }

    /// Refreshes the state by listening for events
    /// Also does an active refresh on new connections
    fn passive_refresh_state(&mut self) -> Result<(), DeviceError> {
        let mut request_active_refresh = false;
        if self.allow_passive_refresh() {
            let events = self
                .drain_updates(PASSIVE_REFRESH_TIME_OUT)
                .unwrap_or_default();
            request_active_refresh |= self.apply_events(&events);
        }
        if request_active_refresh {
            self.active_refresh_state()?;
        }

        Ok(())
    }

    /// Waits up to `timeout` for reports the device sends on its own (e.g. when the mute button
    /// is pressed) and applies them, without querying the device. If a report says the device
    /// just connected, it returns `ListenOutcome::Connected` and leaves the active refresh to
    /// the caller.
    /// Read errors are returned rather than treated as "no reports": a failed read returns
    /// immediately, so the caller's listen loop would otherwise spin once the device is gone.
    fn listen_for_updates(&mut self, timeout: Duration) -> Result<ListenOutcome, DeviceError> {
        let events = self.drain_updates(timeout)?;
        Ok(if self.apply_events(&events) {
            ListenOutcome::Connected
        } else if events.is_empty() {
            ListenOutcome::Nothing
        } else {
            ListenOutcome::Updated
        })
    }

    /// Applies `events` to the state. Returns whether the state should be actively refreshed.
    fn apply_events(&mut self, events: &[DeviceEvent]) -> bool {
        let mut request_active_refresh = false;
        for event in events {
            // Some headsets send this if they just turned on so we should refresh the state
            if matches!(event, DeviceEvent::WirelessConnected(true)) {
                request_active_refresh = true;
            }
            self.get_device_state_mut().update_self_with_event(event);
        }
        request_active_refresh
    }

    fn try_apply(&mut self, command: DeviceEvent) -> Result<(), String> {
        match command {
            DeviceEvent::AutomaticShutdownAfter(delay) => {
                if let Some(packet) = self.set_automatic_shut_down_packet(delay) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!(
                            "Failed to set automatic shutdown with error: {:?}",
                            err
                        ))?;
                    }
                } else {
                    Err("ERROR: Automatic shutdown is not supported on this device".to_string())?;
                }
            }
            DeviceEvent::Muted(mute) => {
                if let Some(packet) = self.set_mute_packet(mute) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!("Failed to mute with error: {:?}", err))?;
                    }
                } else {
                    Err(
                        "ERROR: Microphone mute control is not supported on this device (hardware button only)",
                    )?;
                }
            }
            DeviceEvent::SideToneOn(enable) => {
                if let Some(packet) = self.set_side_tone_packet(enable) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!("Failed to enable side tone with error: {:?}", err))?;
                    }
                } else {
                    Err("ERROR: Side tone control is not supported on this device".to_string())?;
                }
            }
            DeviceEvent::SideToneVolume(volume) => {
                if let Some(packet) = self.set_side_tone_volume_packet(volume) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!(
                            "Failed to set side tone volume with error: {:?}",
                            err
                        ))?;
                    }
                } else {
                    Err(
                        "ERROR: Side tone volume control is not supported on this device"
                            .to_string(),
                    )?;
                }
            }
            DeviceEvent::VoicePrompt(enable) => {
                if let Some(packet) = self.set_voice_prompt_packet(enable) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!(
                            "Failed to enable voice prompt with error: {:?}",
                            err
                        ))?;
                    }
                } else {
                    Err("ERROR: Voice prompt control is not supported on this device")?;
                }
            }
            DeviceEvent::SurroundSound(surround_sound) => {
                if let Some(packet) = self.set_surround_sound_packet(surround_sound) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!(
                            "Failed to set surround sound with error: {:?}",
                            err
                        ))?;
                    }
                } else {
                    Err("ERROR: Surround sound control is not supported on this device")?;
                }
            }
            DeviceEvent::Silent(mute_playback) => {
                if let Some(packet) = self.set_silent_mode_packet(mute_playback) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!("Failed to mute playback with error: {:?}", err))?;
                    }
                } else {
                    Err("ERROR: Playback mute control is not supported on this device")?;
                }
            }
            DeviceEvent::NoiseGateActive(activate) => {
                if let Some(packet) = self.set_noise_gate_packet(activate) {
                    self.prepare_write();
                    if let Err(err) = self.write_hid_report(&packet) {
                        Err(format!(
                            "Failed to activate noise gate with error: {:?}",
                            err
                        ))?;
                    }
                } else {
                    Err("ERROR: Activating noise gate is not supported on this device")?;
                }
            }
            #[cfg(feature = "eq-support")]
            DeviceEvent::EqualizerPreset(ref name) => {
                use crate::eq::presets;

                let record_eq = |dev: &mut Self, synced: bool| {
                    let props = &mut dev.get_device_state_mut().device_properties;
                    props.active_eq_preset = Some(name.clone());
                    props.eq_synced = Some(synced);
                    if let Err(e) = presets::save_selected_profile(&presets::SelectedProfile {
                        active_preset: Some(name.clone()),
                        synced,
                    }) {
                        eprintln!("Failed to save EQ profile: {e}");
                    }
                };

                let connected = self.get_device_state().device_properties.connected == Some(true);
                if !connected {
                    record_eq(self, false);
                    return Ok(());
                }

                let preset = presets::load_preset(name)
                    .ok_or_else(|| format!("EQ preset '{}' not found", name))?;
                let pairs: Vec<(u8, f32)> = preset
                    .bands
                    .iter()
                    .enumerate()
                    .map(|(i, &db)| (i as u8, db))
                    .collect();

                if let Some(packets) = self.set_equalizer_bands_packets(&pairs) {
                    for packet in packets {
                        self.prepare_write();
                        if let Err(err) = self.write_hid_report(&packet) {
                            record_eq(self, false);
                            Err(format!("Failed to apply EQ preset '{}': {:?}", name, err))?;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(3));
                    }
                    record_eq(self, true);
                } else {
                    Err("ERROR: Equalizer control is not supported on this device")?;
                }
            }
            _ => (),
        }
        Ok(())
    }

    fn clear_state(&mut self) {
        let product_id = self.get_device_state().device_properties.product_id;
        let vendor_id = self.get_device_state().device_properties.vendor_id;
        let device_name = self
            .get_device_state()
            .device_properties
            .device_name
            .clone();
        self.get_device_state_mut().device_properties =
            DeviceProperties::new(product_id, vendor_id, device_name)
    }
}
