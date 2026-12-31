#[cfg(target_os = "linux")]
mod airoha_race;
pub mod async_device;
#[cfg(target_os = "linux")]
pub mod bluetooth;
pub mod device_properties;
pub mod hid;
#[cfg(target_os = "linux")]
pub mod socket_client;

pub use device_properties::{ChargingStatus, Color, DeviceEvent, DeviceProperties};
pub use hid::{Device, DeviceState, ListenOutcome};

use std::{io, sync::Arc, time::Duration};

use hidapi::HidError;
use serde::{Deserialize, Serialize};
use thistermination::TerminationFull;

use hid::connect_hid_device;
#[cfg(target_os = "linux")]
use socket_client::SocketClient;

/// A connected headset, either over USB HID (the dongle) or, as a fallback on
/// Linux, over Bluetooth. Frontends (tray, CLI) consume this uniformly via the
/// small interface below, regardless of the underlying backend.
pub enum Headset {
    Hid(Box<dyn Device + Send>),
    #[cfg(target_os = "linux")]
    Bluetooth(bluetooth::BluetoothHeadset),
    #[cfg(target_os = "linux")]
    SocketClient(SocketClient),
}

impl Headset {
    /// Returns the underlying HID device when this headset is connected over the
    /// dongle, or `None` when it is a Bluetooth fallback. Frontends use this to
    /// gate HID-only features (e.g. the equalizer) without matching on the enum,
    /// which would be an irrefutable pattern on platforms without a Bluetooth arm.
    pub fn hid_mut(&mut self) -> Option<&mut Box<dyn Device + Send>> {
        match self {
            Headset::Hid(device) => Some(device),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(_) => None,
            #[cfg(target_os = "linux")]
            Headset::SocketClient(_) => None,
        }
    }

    /// get the current properties
    pub fn device_properties(&self) -> DeviceProperties {
        match self {
            Headset::Hid(device) => device.get_device_state().device_properties.clone(),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(bt) => bt.device_properties(),
            #[cfg(target_os = "linux")]
            Headset::SocketClient(socket_client) => socket_client.get_device_properties(),
        }
    }

    /// refresh the state by querying the headset
    pub fn active_refresh_state(&mut self) -> Result<(), DeviceError> {
        match self {
            Headset::Hid(device) => device.active_refresh_state(),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(bt) => bt.refresh(),
            #[cfg(target_os = "linux")]
            Headset::SocketClient(socket_client) => socket_client.refresh(),
        }
    }

    /// refresh the state by listening for transitions form the headset
    pub fn passive_refresh_state(&mut self) -> Result<(), DeviceError> {
        match self {
            Headset::Hid(device) => device.passive_refresh_state(),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(bt) => bt.refresh(),
            #[cfg(target_os = "linux")]
            Headset::SocketClient(socket_client) => socket_client.refresh(),
        }
    }

    /// Waits up to `timeout` for reports the headset sends on its own and applies them, without
    /// querying it. Only call this when `allow_passive_refresh` is true.
    pub fn listen(&mut self, timeout: Duration) -> Result<ListenOutcome, DeviceError> {
        match self {
            Headset::Hid(device) => device.listen_for_updates(timeout),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(_) => Ok(ListenOutcome::Nothing),
            //TODO: or handle
            #[cfg(target_os = "linux")]
            Headset::SocketClient(_) => Ok(ListenOutcome::Nothing),
        }
    }

    /// whether passive refresh is allowed
    pub fn allow_passive_refresh(&mut self) -> bool {
        match self {
            Headset::Hid(device) => device.allow_passive_refresh(),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(_) => false,
            #[cfg(target_os = "linux")]
            Headset::SocketClient(_) => true,
        }
    }

    /// try to apply a command
    /// it my fail if the device does not support the specific command
    pub fn try_apply(&mut self, command: DeviceEvent) -> Result<(), String> {
        match self {
            Headset::Hid(device) => device.try_apply(command),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(_) => {
                Err("This setting cannot be changed over Bluetooth".to_string())
            }
            #[cfg(target_os = "linux")]
            Headset::SocketClient(socket_client) => socket_client.try_apply(command),
        }
    }

    /// whether to refresh after and equalizer write
    pub fn skip_refresh_after_eq_write(&self) -> bool {
        match self {
            Headset::Hid(device) => device.skip_refresh_after_eq_write(),
            #[cfg(target_os = "linux")]
            Headset::Bluetooth(_) => false,
            #[cfg(target_os = "linux")]
            Headset::SocketClient(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
/// Encompasses options considered during connection to a device backend.
pub struct ConnectOptions {
    #[cfg(target_os = "linux")]
    pub use_socket: bool,
}

/// Connect to a compatible headset: a USB HID dongle if present, otherwise
/// (on Linux) fall back to a Bluetooth-connected HyperX headset.
pub fn connect_compatible_device(connect_options: &ConnectOptions) -> Result<Headset, DeviceError> {
    #[cfg(target_os = "linux")]
    if connect_options.use_socket
        && let Ok(socket_client) = SocketClient::new()
    {
        return Ok(Headset::SocketClient(socket_client));
    }
    match connect_hid_device() {
        Ok(device) => Ok(Headset::Hid(device)),
        Err(error) => {
            #[cfg(target_os = "linux")]
            {
                if let Ok(Some(bt)) = bluetooth::BluetoothHeadset::find() {
                    return Ok(Headset::Bluetooth(bt));
                }
            }
            Err(error)
        }
    }
}

#[derive(TerminationFull, Serialize, Deserialize, Clone)]
pub enum DeviceError {
    #[serde(skip_serializing)]
    #[serde(skip_deserializing)]
    #[termination(msg("{0:?}"))]
    HidError(Arc<HidError>),
    #[serde(skip_serializing)]
    #[serde(skip_deserializing)]
    #[termination(msg("{0:?}"))]
    IoError(Arc<io::Error>),
    #[termination(msg("No device found."))]
    NoDeviceFound(String),
    #[termination(msg("No response. Is the headset turned on?"))]
    HeadSetOff(),
    #[termination(msg("No response."))]
    NoResponse(),
    #[termination(msg("Unknown response: {0:?} with length: {1:?}"))]
    UnknownResponse([u8; 8], usize),
}

impl From<HidError> for DeviceError {
    fn from(e: HidError) -> Self {
        Self::HidError(Arc::new(e))
    }
}

impl From<io::Error> for DeviceError {
    fn from(e: io::Error) -> Self {
        Self::IoError(Arc::new(e))
    }
}

impl DeviceError {
    /// an error that does not require reconnecting to the device
    pub fn is_minor_error(&self) -> bool {
        matches!(
            self,
            DeviceError::HeadSetOff()
                | DeviceError::NoResponse()
                | DeviceError::UnknownResponse(_, _)
        )
    }
}
