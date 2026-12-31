use std::{fmt::Display, time::Duration};

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use crate::{PropertyDescriptor, PropertyDescriptorWrapper, PropertyType, format_int_value};

#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProperties {
    pub product_id: u16,
    pub vendor_id: u16,
    pub device_name: Option<String>,
    pub battery_level: Option<u8>,
    pub charging: Option<ChargingStatus>,
    pub muted: Option<bool>,
    pub mic_connected: Option<bool>,
    pub automatic_shutdown_after: Option<Duration>,
    pub pairing_info: Option<u8>,
    pub product_color: Option<Color>,
    pub side_tone_on: Option<bool>,
    pub side_tone_volume: Option<u8>,
    pub surround_sound: Option<bool>,
    pub voice_prompt_on: Option<bool>,
    pub connected: Option<bool>,
    pub silent: Option<bool>,
    pub noise_gate_active: Option<bool>,
    // EQ state — managed by the application, not queried from firmware
    pub active_eq_preset: Option<String>,
    pub eq_synced: Option<bool>,
    pub eq_preset_options: Vec<String>,
    // Capability flags - set once during device initialization
    pub can_set_mute: bool,
    pub can_set_surround_sound: bool,
    pub can_set_side_tone: bool,
    pub can_set_automatic_shutdown: bool,
    pub can_set_side_tone_volume: bool,
    pub can_set_voice_prompt: bool,
    pub can_set_silent_mode: bool,
    pub can_set_equalizer: bool,
    pub can_set_noise_gate: bool,
}

impl Display for DeviceProperties {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string_with_readonly_info(25))
    }
}

impl DeviceProperties {
    pub fn new(product_id: u16, vendor_id: u16, device_name: Option<String>) -> DeviceProperties {
        DeviceProperties {
            product_id,
            vendor_id,
            device_name,
            battery_level: None,
            charging: None,
            muted: None,
            mic_connected: None,
            automatic_shutdown_after: None,
            pairing_info: None,
            product_color: None,
            side_tone_on: None,
            side_tone_volume: None,
            surround_sound: None,
            voice_prompt_on: None,
            connected: None,
            silent: None,
            noise_gate_active: None,
            can_set_mute: false,
            can_set_surround_sound: false,
            can_set_side_tone: false,
            can_set_automatic_shutdown: false,
            can_set_side_tone_volume: false,
            can_set_voice_prompt: false,
            can_set_silent_mode: false,
            can_set_equalizer: false,
            can_set_noise_gate: false,
            active_eq_preset: None,
            eq_synced: None,
            eq_preset_options: Vec::new(),
        }
    }

    pub fn get_properties(&self) -> Vec<PropertyDescriptorWrapper<DeviceEvent>> {
        vec![
            PropertyDescriptorWrapper::String(PropertyDescriptor {
                name: "charging_status",
                pretty_name: "Charging status",
                data: self.charging.map(|c| c.to_string()),
                suffix: "",
                property_type: PropertyType::AlwaysReadOnly,
                create_event: None,
            }),
            PropertyDescriptorWrapper::Int(
                PropertyDescriptor {
                    name: "battery_level",
                    pretty_name: "Battery level",
                    data: self.battery_level,
                    suffix: "%",
                    property_type: PropertyType::AlwaysReadOnly,
                    create_event: None,
                },
                &[],
            ),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "mic_muted",
                pretty_name: "Muted",
                data: self.muted,
                suffix: "",
                property_type: if self.can_set_mute {
                    PropertyType::ReadWrite
                } else {
                    PropertyType::ReadOnly
                },
                create_event: Some(DeviceEvent::Muted),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "mic_connected",
                pretty_name: "Mic connected",
                data: self.mic_connected,
                suffix: "",
                property_type: PropertyType::AlwaysReadOnly,
                create_event: None,
            }),
            PropertyDescriptorWrapper::Int(
                PropertyDescriptor {
                    name: "automatic_shutdown_interval",
                    pretty_name: "Automatic shutdown after",
                    data: self
                        .automatic_shutdown_after
                        .map(|t| (t.as_secs() / 60) as u8),
                    suffix: "min",
                    property_type: if self.can_set_automatic_shutdown {
                        PropertyType::ReadWrite
                    } else {
                        PropertyType::ReadOnly
                    },
                    create_event: Some(|t| {
                        DeviceEvent::AutomaticShutdownAfter(Duration::from_secs(u64::from(t) * 60))
                    }),
                },
                &[0, 5, 10, 15, 20, 30, 40, 60],
            ),
            PropertyDescriptorWrapper::Int(
                PropertyDescriptor {
                    name: "pairing_info",
                    pretty_name: "Pairing info",
                    data: self.pairing_info,
                    suffix: "",
                    property_type: PropertyType::AlwaysReadOnly,
                    create_event: None,
                },
                &[],
            ),
            PropertyDescriptorWrapper::String(PropertyDescriptor {
                name: "product_color",
                pretty_name: "Product color",
                data: self.product_color.map(|c| c.to_string()),
                suffix: "",
                property_type: PropertyType::AlwaysReadOnly,
                create_event: None,
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "side_tone_enabled",
                pretty_name: "Side tone",
                data: self.side_tone_on,
                suffix: "",
                property_type: if self.can_set_side_tone {
                    PropertyType::ReadWrite
                } else {
                    PropertyType::ReadOnly
                },
                create_event: Some(DeviceEvent::SideToneOn),
            }),
            PropertyDescriptorWrapper::Int(
                PropertyDescriptor {
                    name: "side_tone_volume",
                    pretty_name: "Side tone volume",
                    data: self.side_tone_volume,
                    suffix: "",
                    property_type: if self.can_set_side_tone_volume {
                        PropertyType::ReadWrite
                    } else {
                        PropertyType::ReadOnly
                    },
                    create_event: Some(DeviceEvent::SideToneVolume),
                },
                &[0, 25, 50, 75, 100, 125, 150, 175, 200, 225, 250],
            ),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "surround_sound_enabled",
                pretty_name: "Surround sound",
                data: self.surround_sound,
                suffix: "",
                property_type: if self.can_set_surround_sound {
                    PropertyType::ReadWrite
                } else {
                    PropertyType::ReadOnly
                },
                create_event: Some(DeviceEvent::SurroundSound),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "voice_prompt_enabled",
                pretty_name: "Voice prompt",
                data: self.voice_prompt_on,
                suffix: "",
                property_type: if self.can_set_voice_prompt {
                    PropertyType::ReadWrite
                } else {
                    PropertyType::ReadOnly
                },
                create_event: Some(DeviceEvent::VoicePrompt),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "playback_muted",
                pretty_name: "Playback muted",
                data: self.silent,
                suffix: "",
                property_type: if self.can_set_silent_mode {
                    PropertyType::ReadWrite
                } else {
                    PropertyType::ReadOnly
                },
                create_event: Some(DeviceEvent::Silent),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "noise_gate_enabled",
                pretty_name: "Noise gate active",
                data: self.noise_gate_active,
                suffix: "",
                property_type: if self.can_set_noise_gate {
                    PropertyType::ReadWrite
                } else {
                    PropertyType::ReadOnly
                },
                create_event: Some(DeviceEvent::NoiseGateActive),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "connected",
                pretty_name: "Connected",
                data: self.connected,
                suffix: "",
                property_type: PropertyType::AlwaysReadOnly,
                create_event: None,
            }),
            #[cfg(feature = "eq-support")]
            PropertyDescriptorWrapper::SelectEQ {
                descriptor: PropertyDescriptor {
                    name: "active_eq_preset",
                    pretty_name: "Active EQ preset",
                    data: self.active_eq_preset.as_ref().map(|name| {
                        if self.eq_synced == Some(true) {
                            name.clone()
                        } else {
                            format!("{} (not synced)", name)
                        }
                    }),
                    suffix: "",
                    property_type: if self.can_set_equalizer {
                        PropertyType::ReadWrite
                    } else {
                        PropertyType::AlwaysReadOnly
                    },
                    create_event: Some(DeviceEvent::EqualizerPreset),
                },
                options: self.eq_preset_options.clone(),
                active_preset: self.active_eq_preset.clone(),
                synced: self.eq_synced.unwrap_or(false),
            },
        ]
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self).unwrap_or("Serialization failed".to_string())
    }

    pub fn to_string_with_padding(&self, padding: usize) -> String {
        self.get_properties()
            .iter()
            .filter_map(|prop| {
                let (name, data, suffix) = match prop {
                    PropertyDescriptorWrapper::Int(property_descriptor, _) => (
                        property_descriptor.pretty_name,
                        &property_descriptor
                            .data
                            .map(|v| format_int_value(v, property_descriptor.suffix)),
                        "",
                    ),
                    PropertyDescriptorWrapper::Bool(property_descriptor) => (
                        property_descriptor.pretty_name,
                        &property_descriptor.data.map(|v| v.to_string()),
                        property_descriptor.suffix,
                    ),
                    PropertyDescriptorWrapper::String(property_descriptor) => (
                        property_descriptor.pretty_name,
                        &property_descriptor.data,
                        property_descriptor.suffix,
                    ),
                    #[cfg(feature = "eq-support")]
                    PropertyDescriptorWrapper::SelectEQ { descriptor, .. } => {
                        (descriptor.pretty_name, &descriptor.data, descriptor.suffix)
                    }
                };
                data.as_ref()
                    .map(|data| format!("{:<padding$} {}{}", name.to_string() + ":", data, suffix))
            })
            .collect::<Vec<String>>()
            .join("\n")
    }

    pub fn to_string_with_readonly_info(&self, padding: usize) -> String {
        self.get_properties()
            .iter()
            .filter_map(|prop| {
                let (name, data, suffix, property_type) = match prop {
                    PropertyDescriptorWrapper::Int(property_descriptor, _) => (
                        property_descriptor.pretty_name,
                        &property_descriptor
                            .data
                            .map(|v| format_int_value(v, property_descriptor.suffix)),
                        "",
                        property_descriptor.property_type,
                    ),
                    PropertyDescriptorWrapper::Bool(property_descriptor) => (
                        property_descriptor.pretty_name,
                        &property_descriptor.data.map(|v| v.to_string()),
                        property_descriptor.suffix,
                        property_descriptor.property_type,
                    ),
                    PropertyDescriptorWrapper::String(property_descriptor) => (
                        property_descriptor.pretty_name,
                        &property_descriptor.data,
                        property_descriptor.suffix,
                        property_descriptor.property_type,
                    ),
                    #[cfg(feature = "eq-support")]
                    PropertyDescriptorWrapper::SelectEQ { descriptor, .. } => (
                        descriptor.pretty_name,
                        &descriptor.data,
                        descriptor.suffix,
                        descriptor.property_type,
                    ),
                };

                data.as_ref().map(|data| {
                    let readonly_marker = if property_type == PropertyType::ReadOnly {
                        " (read-only)"
                    } else {
                        ""
                    };
                    format!(
                        "{:<padding$} {}{}{}",
                        name.to_string() + ":",
                        data,
                        suffix,
                        readonly_marker
                    )
                })
            })
            .collect::<Vec<String>>()
            .join("\n")
    }
}

#[derive(Debug, Clone)]
pub enum DeviceEvent {
    BatterLevel(u8),
    Muted(bool),
    MicConnected(bool),
    Charging(ChargingStatus),
    AutomaticShutdownAfter(Duration),
    PairingInfo(u8),
    ProductColor(Color),
    SideToneOn(bool),
    SideToneVolume(u8),
    VoicePrompt(bool),
    WirelessConnected(bool),
    SurroundSound(bool),
    Silent(bool),
    RequireSIRKReset(bool),
    NoiseGateActive(bool),
    EqualizerPreset(String),
}

impl Display for DeviceEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                DeviceEvent::BatterLevel(v) => format!("battery_level {}", v),
                DeviceEvent::Muted(v) => format!("mute {}", v),
                DeviceEvent::MicConnected(v) => format!("mic_connected {}", v),
                DeviceEvent::Charging(charging_status) => format!("charging {}", charging_status),
                DeviceEvent::AutomaticShutdownAfter(duration) => {
                    format!("automatic_shutdown {}", duration.as_secs() / 60)
                }
                DeviceEvent::PairingInfo(v) => format!("pairing_info {}", v),
                DeviceEvent::ProductColor(color) => format!("product_color {}", color),
                DeviceEvent::SideToneOn(v) => format!("enable_side_tone {}", v),
                DeviceEvent::SideToneVolume(v) => format!("side_tone_volume {}", v),
                DeviceEvent::VoicePrompt(v) => format!("enable_voice_prompt {}", v),
                DeviceEvent::WirelessConnected(v) => format!("wireless_connected {}", v),
                DeviceEvent::SurroundSound(v) => format!("surround_sound {}", v),
                DeviceEvent::Silent(v) => format!("mute_playback {}", v),
                DeviceEvent::RequireSIRKReset(v) => format!("require_sirk_reset {}", v),
                DeviceEvent::NoiseGateActive(v) => format!("activate_noise_gate {}", v),
                DeviceEvent::EqualizerPreset(v) => format!("eq_profile {}", v),
            }
        )
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color {
    BlackBlack,
    WhiteWhite,
    BlackRed,
    UnknownColor(u8),
}

impl Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Color::BlackBlack => "Black".to_string(),
                Color::WhiteWhite => "White".to_string(),
                Color::BlackRed => "Red".to_string(),
                Color::UnknownColor(n) => format!("Unknown color {}", n),
            }
        )
    }
}

impl From<u8> for Color {
    fn from(color: u8) -> Self {
        match color {
            0 => Color::BlackBlack,
            1 => Color::WhiteWhite,
            2 => Color::BlackRed,
            _ => Color::UnknownColor(color),
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChargingStatus {
    NotCharging,
    Charging,
    FullyCharged,
    ChargeError,
}

impl Display for ChargingStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                ChargingStatus::NotCharging => "Not charging",
                ChargingStatus::Charging => "Charging",
                ChargingStatus::FullyCharged => "Fully charged",
                ChargingStatus::ChargeError => "Charging error!",
            }
        )
    }
}

impl From<u8> for ChargingStatus {
    fn from(value: u8) -> ChargingStatus {
        match value {
            0 => ChargingStatus::NotCharging,
            1 => ChargingStatus::Charging,
            2 => ChargingStatus::FullyCharged,
            _ => ChargingStatus::ChargeError,
        }
    }
}
