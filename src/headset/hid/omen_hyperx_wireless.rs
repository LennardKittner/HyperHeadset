use crate::{
    debug_println,
    headset::{Device, DeviceEvent, DeviceState},
};
use std::time::{Duration, Instant};

const HP: u16 = 0x03F0;
pub(super) const VENDOR_IDS: [u16; 1] = [HP];
/// HP OMEN built-in "HyperX Wireless Audio" receiver.
/// The receiver enumerates as `0x099C` (HID-only) while idle / disconnected and
/// re-enumerates as `0x0AA0` (USB Audio + HID) once a paired headset connects.
pub(super) const PRODUCT_IDS: [u16; 2] = [0x0AA0, 0x099C];

const REPORT_ID_COMMAND: u8 = 0x0C;
const REPORT_ID_NOTIFICATION: u8 = 0x0D;
const REPORT_ID_CONSUMER_CONTROL: u8 = 0x02;

const TARGET_DONGLE: (u8, u8) = (0x01, 0x01);
const TARGET_HEADSET: (u8, u8) = (0x02, 0x02);

const OP_SET: u8 = 0x01;
const OP_GET: u8 = 0x02;
const OP_NOTIFY: u8 = 0x03;

const PACKET_SIZE: usize = 64;
const MIN_WRITE_INTERVAL: Duration = Duration::from_millis(50);

// Dongle commands (target 0x01, 0x01)
const DONGLE_WIRELESS_STATUS_CMD_ID: u8 = 0x01;

// Headset commands (target 0x02, 0x02)
const PLAYBACK_MUTE_CMD_ID: u8 = 0x02;
const AUTO_SHUTDOWN_CMD_ID: u8 = 0x03;
const MUTE_CMD_ID: u8 = 0x04;
const SIDE_TONE_ON_CMD_ID: u8 = 0x05;
const SIDE_TONE_VOLUME_CMD_ID: u8 = 0x06;
const NOISE_GATE_CMD_ID: u8 = 0x07;
const MIC_CONNECTED_NOTIFY_ID: u8 = 0x0C;
const BATTERY_CMD_ID: u8 = 0x0D;
const HW_MUTE_CMD_ID: u8 = 0x0E;
const PLAYBACK_MUTE_NOTIFY_ID: u8 = 0x0F;

fn make_packet(target: (u8, u8), op: u8, cmd: u8, value: Option<u8>) -> Vec<u8> {
    let mut packet = vec![0u8; PACKET_SIZE];
    packet[0] = REPORT_ID_COMMAND;
    packet[1] = target.0;
    packet[2] = target.1;
    packet[3] = op;
    packet[4] = cmd;
    if let Some(val) = value {
        packet[5] = val;
    }
    packet
}

pub(super) struct OmenHyperXWireless {
    state: DeviceState,
    last_write: Option<Instant>,
}

impl OmenHyperXWireless {
    pub(super) fn new_from_state(state: DeviceState) -> Self {
        OmenHyperXWireless {
            state,
            last_write: None,
        }
    }
}

impl Device for OmenHyperXWireless {
    fn get_charging_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn get_battery_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(TARGET_HEADSET, OP_GET, BATTERY_CMD_ID, None))
    }

    fn set_automatic_shut_down_packet(&self, shutdown_after: Duration) -> Option<Vec<u8>> {
        let minutes = (shutdown_after.as_secs() / 60).min(u8::MAX as u64) as u8;
        Some(make_packet(
            TARGET_HEADSET,
            OP_SET,
            AUTO_SHUTDOWN_CMD_ID,
            Some(minutes),
        ))
    }

    fn get_automatic_shut_down_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_GET,
            AUTO_SHUTDOWN_CMD_ID,
            None,
        ))
    }

    fn get_mute_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(TARGET_HEADSET, OP_GET, MUTE_CMD_ID, None))
    }

    fn set_mute_packet(&self, mute: bool) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_SET,
            MUTE_CMD_ID,
            Some(mute as u8),
        ))
    }

    fn get_surround_sound_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn set_surround_sound_packet(&self, _surround_sound: bool) -> Option<Vec<u8>> {
        None
    }

    fn get_mic_connected_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn get_pairing_info_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn get_product_color_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn get_side_tone_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_GET,
            SIDE_TONE_ON_CMD_ID,
            None,
        ))
    }

    fn set_side_tone_packet(&self, side_tone_on: bool) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_SET,
            SIDE_TONE_ON_CMD_ID,
            Some(side_tone_on as u8),
        ))
    }

    fn get_side_tone_volume_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_GET,
            SIDE_TONE_VOLUME_CMD_ID,
            None,
        ))
    }

    fn set_side_tone_volume_packet(&self, volume: u8) -> Option<Vec<u8>> {
        let clamped = (volume as i8).clamp(-5, 5) as u8;
        Some(make_packet(
            TARGET_HEADSET,
            OP_SET,
            SIDE_TONE_VOLUME_CMD_ID,
            Some(clamped),
        ))
    }

    fn get_voice_prompt_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn set_voice_prompt_packet(&self, _enable: bool) -> Option<Vec<u8>> {
        None
    }

    fn get_wireless_connected_status_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_DONGLE,
            OP_GET,
            DONGLE_WIRELESS_STATUS_CMD_ID,
            None,
        ))
    }

    fn get_sirk_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn reset_sirk_packet(&self) -> Option<Vec<u8>> {
        None
    }

    fn get_silent_mode_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_GET,
            PLAYBACK_MUTE_CMD_ID,
            None,
        ))
    }

    fn set_silent_mode_packet(&self, silence: bool) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_SET,
            PLAYBACK_MUTE_CMD_ID,
            Some(silence as u8),
        ))
    }

    fn get_noise_gate_packet(&self) -> Option<Vec<u8>> {
        Some(make_packet(TARGET_HEADSET, OP_GET, NOISE_GATE_CMD_ID, None))
    }

    fn set_noise_gate_packet(&self, enable: bool) -> Option<Vec<u8>> {
        Some(make_packet(
            TARGET_HEADSET,
            OP_SET,
            NOISE_GATE_CMD_ID,
            Some(enable as u8),
        ))
    }

    fn get_event_from_device_response(&self, response: &[u8]) -> Option<Vec<DeviceEvent>> {
        parse_response(response)
    }

    fn get_device_state(&self) -> &DeviceState {
        &self.state
    }

    fn get_device_state_mut(&mut self) -> &mut DeviceState {
        &mut self.state
    }

    fn prepare_write(&mut self) {
        if let Some(last) = self.last_write {
            let elapsed = last.elapsed();
            if elapsed < MIN_WRITE_INTERVAL {
                std::thread::sleep(MIN_WRITE_INTERVAL - elapsed);
            }
        }
        self.last_write = Some(Instant::now());
    }

    fn allow_passive_refresh(&mut self) -> bool {
        true
    }
}

fn parse_response(response: &[u8]) -> Option<Vec<DeviceEvent>> {
    if response.first().copied() == Some(REPORT_ID_CONSUMER_CONTROL) {
        return None;
    }
    debug_println!("Read packet: {:?}", response);
    if response.len() < 8 {
        return None;
    }

    let report_id = response[0];
    let target = (response[1], response[2]);
    let op = response[3];
    let cmd = response[4];

    if target == TARGET_DONGLE && report_id == REPORT_ID_COMMAND && op == OP_GET {
        return match cmd {
            DONGLE_WIRELESS_STATUS_CMD_ID => {
                Some(vec![DeviceEvent::WirelessConnected(response[5] == 1)])
            }
            _ => {
                debug_println!("Unknown dongle event: {:?}", response);
                None
            }
        };
    }

    let is_headset_msg = target == TARGET_HEADSET
        && ((report_id == REPORT_ID_COMMAND && (op == OP_GET || op == OP_SET))
            || (report_id == REPORT_ID_NOTIFICATION && op == OP_NOTIFY));

    if !is_headset_msg {
        return None;
    }

    match (cmd, response[5], response[6], response[7]) {
        (BATTERY_CMD_ID, v_hi, v_lo, level) => {
            if v_hi != 0 || v_lo != 0 {
                Some(vec![DeviceEvent::BatterLevel(level)])
            } else {
                None
            }
        }
        (AUTO_SHUTDOWN_CMD_ID, minutes, _, _) => Some(vec![DeviceEvent::AutomaticShutdownAfter(
            Duration::from_secs(minutes as u64 * 60),
        )]),
        (MUTE_CMD_ID, status, _, _) | (HW_MUTE_CMD_ID, status, _, _) => {
            if status <= 1 {
                Some(vec![DeviceEvent::Muted(status == 1)])
            } else {
                None
            }
        }
        (SIDE_TONE_ON_CMD_ID, status, _, _) => {
            if status <= 1 {
                Some(vec![DeviceEvent::SideToneOn(status == 1)])
            } else {
                None
            }
        }
        (SIDE_TONE_VOLUME_CMD_ID, status, _, _) => {
            let volume = if status >= 251 {
                (status as i32 | -256i32) as u8
            } else if (0..=5).contains(&status) {
                status
            } else {
                0u8
            };
            Some(vec![DeviceEvent::SideToneVolume(volume)])
        }
        (PLAYBACK_MUTE_CMD_ID, status, _, _) | (PLAYBACK_MUTE_NOTIFY_ID, status, _, _) => {
            Some(vec![DeviceEvent::Silent(status == 1)])
        }
        (NOISE_GATE_CMD_ID, status, _, _) => Some(vec![DeviceEvent::NoiseGateActive(status == 1)]),
        (MIC_CONNECTED_NOTIFY_ID, status, _, _) => {
            Some(vec![DeviceEvent::MicConnected(status == 1)])
        }
        _ => {
            debug_println!("Unknown headset event: {:?}", response);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dongle_wireless_status() {
        let mut pkt = [0u8; 64];
        pkt[..6].copy_from_slice(&[0x0C, 0x01, 0x01, 0x02, 0x01, 0x01]);
        let events = parse_response(&pkt).unwrap();
        assert!(matches!(
            events.as_slice(),
            [DeviceEvent::WirelessConnected(true)]
        ));

        pkt[5] = 0x00;
        let events = parse_response(&pkt).unwrap();
        assert!(matches!(
            events.as_slice(),
            [DeviceEvent::WirelessConnected(false)]
        ));
    }

    #[test]
    fn parses_battery_response() {
        let mut pkt = [0u8; 64];
        pkt[..8].copy_from_slice(&[0x0C, 0x02, 0x02, 0x02, 0x0D, 0x10, 0x04, 0x61]);
        let events = parse_response(&pkt).unwrap();
        assert!(matches!(events.as_slice(), [DeviceEvent::BatterLevel(97)]));

        // Zero voltage should be ignored
        pkt[5] = 0;
        pkt[6] = 0;
        assert!(parse_response(&pkt).is_none());
    }

    #[test]
    fn parses_mute_and_hardware_mute_notifications() {
        let mut pkt = [0u8; 64];
        pkt[..6].copy_from_slice(&[0x0D, 0x02, 0x02, 0x03, 0x0E, 0x01]);
        let events = parse_response(&pkt).unwrap();
        assert!(matches!(events.as_slice(), [DeviceEvent::Muted(true)]));

        pkt[..6].copy_from_slice(&[0x0D, 0x02, 0x02, 0x03, 0x04, 0x00]);
        let events = parse_response(&pkt).unwrap();
        assert!(matches!(events.as_slice(), [DeviceEvent::Muted(false)]));

        // Ignore sentinel value 0x02
        pkt[5] = 0x02;
        assert!(parse_response(&pkt).is_none());
    }

    #[test]
    fn parses_sidetone_playback_mute_auto_shutdown_noise_gate_and_mic() {
        let mut pkt = [0u8; 64];

        pkt[..6].copy_from_slice(&[0x0D, 0x02, 0x02, 0x03, 0x05, 0x01]);
        assert!(matches!(
            parse_response(&pkt).unwrap().as_slice(),
            [DeviceEvent::SideToneOn(true)]
        ));

        pkt[..6].copy_from_slice(&[0x0C, 0x02, 0x02, 0x02, 0x06, 0xFB]);
        assert!(matches!(
            parse_response(&pkt).unwrap().as_slice(),
            [DeviceEvent::SideToneVolume(251)]
        ));

        pkt[..6].copy_from_slice(&[0x0D, 0x02, 0x02, 0x03, 0x0F, 0x01]);
        assert!(matches!(
            parse_response(&pkt).unwrap().as_slice(),
            [DeviceEvent::Silent(true)]
        ));

        pkt[..6].copy_from_slice(&[0x0C, 0x02, 0x02, 0x02, 0x03, 0x05]);
        assert!(matches!(
            parse_response(&pkt).unwrap().as_slice(),
            [DeviceEvent::AutomaticShutdownAfter(d)] if *d == Duration::from_secs(300)
        ));

        pkt[..6].copy_from_slice(&[0x0C, 0x02, 0x02, 0x02, 0x07, 0x01]);
        assert!(matches!(
            parse_response(&pkt).unwrap().as_slice(),
            [DeviceEvent::NoiseGateActive(true)]
        ));

        pkt[..6].copy_from_slice(&[0x0D, 0x02, 0x02, 0x03, 0x0C, 0x01]);
        assert!(matches!(
            parse_response(&pkt).unwrap().as_slice(),
            [DeviceEvent::MicConnected(true)]
        ));
    }

    #[test]
    fn ignores_consumer_control_and_short_packets() {
        assert!(parse_response(&[0x02, 0x01]).is_none());
        assert!(parse_response(&[0x0C, 0x02]).is_none());
    }
}
