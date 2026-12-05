use std::io;
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::debug_println;
use crate::devices::DeviceProperties;

/// An audio output sink reported by PulseAudio / PipeWire (`pactl list sinks`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct AudioSink {
    name: String,
    vendor_id: Option<u16>,
    product_id: Option<u16>,
}

fn parse_hex_u16(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().trim_matches('"');
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    u16::from_str_radix(hex, 16).ok()
}

/// Parses the plain-text output of `LC_ALL=C pactl list sinks`.
fn parse_pactl_sinks(output: &str) -> Vec<AudioSink> {
    let mut sinks = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_vid: Option<u16> = None;
    let mut current_pid: Option<u16> = None;

    let flush = |sinks: &mut Vec<AudioSink>,
                 name: &mut Option<String>,
                 vid: &mut Option<u16>,
                 pid: &mut Option<u16>| {
        if let Some(name) = name.take() {
            sinks.push(AudioSink {
                name,
                vendor_id: vid.take(),
                product_id: pid.take(),
            });
        } else {
            *vid = None;
            *pid = None;
        }
    };

    for line in output.lines() {
        if line.starts_with("Sink #") {
            flush(
                &mut sinks,
                &mut current_name,
                &mut current_vid,
                &mut current_pid,
            );
            continue;
        }
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("Name:") {
            current_name = Some(name.trim().to_string());
        } else if let Some(val) = trimmed.strip_prefix("device.vendor.id =") {
            current_vid = parse_hex_u16(val);
        } else if let Some(val) = trimmed.strip_prefix("device.product.id =") {
            current_pid = parse_hex_u16(val);
        } else if (current_vid.is_none() || current_pid.is_none())
            && trimmed.starts_with("alsa.components =")
        {
            if let Some(val) = trimmed.strip_prefix("alsa.components =") {
                if let Some(usb) = val.trim().trim_matches('"').strip_prefix("USB") {
                    if let Some((v, p)) = usb.split_once(':') {
                        current_vid = current_vid.or_else(|| parse_hex_u16(v));
                        current_pid = current_pid.or_else(|| parse_hex_u16(p));
                    }
                }
            }
        }
    }
    flush(
        &mut sinks,
        &mut current_name,
        &mut current_vid,
        &mut current_pid,
    );
    sinks
}

/// Lists available PulseAudio / PipeWire audio output sinks via `pactl`.
fn list_audio_sinks() -> io::Result<Vec<AudioSink>> {
    let output = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["list", "sinks"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "pactl list sinks exited with {}",
            output.status
        )));
    }
    Ok(parse_pactl_sinks(&String::from_utf8_lossy(&output.stdout)))
}

/// Returns the current default audio output sink name, or `None` if `pactl` is unavailable or
/// fails.
fn get_default_audio_sink() -> Option<String> {
    let output = Command::new("pactl")
        .args(["get-default-sink"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// Sets the default audio output sink and moves active playback streams to it via `pactl`.
fn set_default_audio_sink(sink_name: &str) -> io::Result<()> {
    let status = Command::new("pactl")
        .args(["set-default-sink", sink_name])
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "pactl set-default-sink exited with {status}"
        )));
    }
    if let Ok(output) = Command::new("pactl")
        .args(["list", "short", "sink-inputs"])
        .output()
    {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if let Some(index) = line.split_whitespace().next() {
                    let _ = Command::new("pactl")
                        .args(["move-sink-input", index, sink_name])
                        .status();
                }
            }
        }
    }
    Ok(())
}

/// Automatically switches the default Linux audio output sink when the headset powers on or off.
pub struct AudioSwitcher {
    enabled: Arc<AtomicBool>,
    fallback_sink: Option<String>,
    previous_sink: Option<String>,
    last_connected: Option<bool>,
}

impl AudioSwitcher {
    pub fn new(enabled: Arc<AtomicBool>, fallback_sink: Option<String>) -> Self {
        Self {
            enabled,
            fallback_sink,
            previous_sink: None,
            last_connected: None,
        }
    }

    pub fn sync(&mut self, props: &DeviceProperties) {
        let Some(connected) = props.connected else {
            return;
        };
        let was_connected = self.last_connected;
        if was_connected == Some(connected) {
            return;
        }
        self.last_connected = Some(connected);

        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }

        let sinks = match list_audio_sinks() {
            Ok(sinks) => sinks,
            Err(e) => {
                debug_println!("Auto-switch audio skipped (could not list sinks): {e}");
                return;
            }
        };

        let Some(headset_sink) = sinks.iter().find(|s| {
            s.vendor_id == Some(props.vendor_id) && s.product_id == Some(props.product_id)
        }) else {
            debug_println!(
                "Auto-switch audio: no sink matched USB {:04x}:{:04x}",
                props.vendor_id,
                props.product_id
            );
            return;
        };

        let current_default = get_default_audio_sink();

        if connected {
            if current_default.as_deref() != Some(headset_sink.name.as_str()) {
                if let Some(current) = current_default {
                    self.previous_sink = Some(current);
                }
                debug_println!(
                    "Headset connected, switching audio to {}",
                    headset_sink.name
                );
                if let Err(e) = set_default_audio_sink(&headset_sink.name) {
                    eprintln!("Failed to switch audio to headset sink: {e}");
                }
            }
        } else if current_default.as_deref() == Some(headset_sink.name.as_str()) {
            let has_sink =
                |name: &str| name != headset_sink.name && sinks.iter().any(|s| s.name == name);
            let target = self
                .fallback_sink
                .as_deref()
                .filter(|name| has_sink(name))
                .or_else(|| self.previous_sink.as_deref().filter(|name| has_sink(name)))
                .or_else(|| {
                    sinks
                        .iter()
                        .find(|s| s.name != headset_sink.name)
                        .map(|s| s.name.as_str())
                });

            if let Some(target) = target {
                debug_println!("Headset disconnected, switching audio to {target}");
                if let Err(e) = set_default_audio_sink(target) {
                    eprintln!("Failed to switch audio to fallback sink: {e}");
                }
            } else {
                debug_println!("Headset disconnected, no fallback audio sink available");
            }
        } else if was_connected.is_none() {
            // Startup with headset already off: remember the current non-headset sink.
            if let Some(current) = current_default {
                self.previous_sink = Some(current);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pactl_sinks_with_vendor_and_product_ids() {
        let sample = "\
Sink #1
\tState: SUSPENDED
\tName: alsa_output.pci-0000_00_1f.3.analog-stereo
\tProperties:
\t\tdevice.description = \"Built-in Audio Analog Stereo\"
Sink #2
\tState: RUNNING
\tName: alsa_output.usb-Example_Headset-00.analog-stereo
\tProperties:
\t\tdevice.vendor.id = \"0x03f0\"
\t\tdevice.product.id = \"0x05b7\"
Sink #3
\tState: IDLE
\tName: alsa_output.usb-Example_Speakers-00.analog-stereo
\tProperties:
\t\talsa.components = \"USB1234:5678\"
";
        let sinks = parse_pactl_sinks(sample);
        assert_eq!(
            sinks,
            vec![
                AudioSink {
                    name: "alsa_output.pci-0000_00_1f.3.analog-stereo".into(),
                    vendor_id: None,
                    product_id: None,
                },
                AudioSink {
                    name: "alsa_output.usb-Example_Headset-00.analog-stereo".into(),
                    vendor_id: Some(0x03f0),
                    product_id: Some(0x05b7),
                },
                AudioSink {
                    name: "alsa_output.usb-Example_Speakers-00.analog-stereo".into(),
                    vendor_id: Some(0x1234),
                    product_id: Some(0x5678),
                },
            ]
        );
    }
}
