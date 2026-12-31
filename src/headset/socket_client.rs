use std::io;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, RwLock};

use crate::debug_log_error;
use crate::headset::{DeviceError, DeviceEvent, DeviceProperties};

/// name of the socket it will be crated at XDG_RUNTIME_DIR/run
pub const SOCKET_NAME: &str = "/hyper_headset.sock";

/// returns the socket path
pub fn get_socket_path() -> String {
    std::env::var("XDG_RUNTIME_DIR").unwrap_or("/run".to_string()) + SOCKET_NAME
}

/// Lets the application interface with the server as a client
pub struct SocketClient {
    socket: UnixStream,
    last_valid_state: DeviceProperties,
    state: Arc<RwLock<Result<DeviceProperties, DeviceError>>>,
}

/// handle updates received from the subscribe socket
fn update_socket_handler(
    mut socket: UnixStream,
    state: Arc<RwLock<Result<DeviceProperties, DeviceError>>>,
) {
    debug_log_error!(socket.write_all("subscribe\n".as_bytes()));
    let mut reader = BufReader::new(socket);
    let mut buffer = Vec::new();
    debug_log_error!(reader.read_until(0, &mut buffer));
    if buffer != [b'O', b'k', b'\n', 0]
        && let Ok(mut state) = state.write()
    {
        *state = Err(DeviceError::NoResponse())
    }
    loop {
        let mut buffer = Vec::new();
        let read_len = reader.read_until(0, &mut buffer);
        if matches!(read_len, Err(_) | Ok(0)) {
            break;
        }
        if buffer.last() == Some(&0) {
            buffer.pop();
        }
        let trimmed = buffer.as_slice().trim_ascii_end();
        let Ok(mut state) = state.write() else {
            return;
        };
        *state = match serde_json::from_slice::<DeviceProperties>(trimmed).ok() {
            Some(new_state) => Ok(new_state),
            None => match serde_json::from_slice::<DeviceError>(trimmed).ok() {
                Some(err) => Err(err),
                None => Err(DeviceError::NoResponse()),
            },
        };
    }
}

impl SocketClient {
    /// get device state from server
    fn get_state(socket: &mut UnixStream) -> io::Result<DeviceProperties> {
        socket.write_all("json\n".as_bytes())?;
        let mut reader = BufReader::new(socket);
        let mut buffer = Vec::new();
        reader.read_until(0, &mut buffer)?;
        if buffer.last() == Some(&0) {
            buffer.pop();
        }
        let trimmed = buffer.as_slice().trim_ascii_end();
        match serde_json::from_slice(trimmed) {
            Ok(state) => Ok(state),
            Err(err) => Err(io::Error::new(io::ErrorKind::InvalidData, err)),
        }
    }

    /// create a new client and connect the server
    pub fn new() -> io::Result<SocketClient> {
        let socket_path = get_socket_path();
        let mut command_socket = UnixStream::connect(&socket_path)?;
        let update_socket = UnixStream::connect(&socket_path)?;
        let initial_state = SocketClient::get_state(&mut command_socket)?;
        let state = Arc::new(RwLock::new(Ok(initial_state.clone())));
        let state_clone = state.clone();
        std::thread::spawn(move || update_socket_handler(update_socket, state_clone));

        Ok(SocketClient {
            socket: command_socket,
            last_valid_state: initial_state,
            state,
        })
    }

    pub fn refresh(&mut self) -> Result<(), DeviceError> {
        match self.state.read().ok().map(|guard| guard.clone()) {
            Some(Ok(state)) => {
                self.last_valid_state = state;
                Ok(())
            }
            Some(Err(e)) => Err(e.clone()),
            None => Err(DeviceError::NoDeviceFound(String::new()))?,
        }
    }

    /// get the cached device properties
    pub fn get_device_properties(&self) -> DeviceProperties {
        match self.state.read().ok().map(|guard| guard.clone()) {
            Some(Ok(state)) => state,
            _ => self.last_valid_state.clone(),
        }
    }

    /// send a command to the server
    pub fn try_apply(&mut self, command: DeviceEvent) -> Result<(), String> {
        self.socket
            .write_all(format!("{command}\n").as_bytes())
            .map_err(|err| err.to_string())?;
        let mut reader = BufReader::new(&self.socket);
        let mut buffer = Vec::new();
        let _ = reader
            .read_until(0, &mut buffer)
            .map_err(|err| err.to_string());
        let response = String::from_utf8(buffer.to_vec()).map_err(|err| err.to_string())?;

        if response == "Ok\n\0" {
            Ok(())
        } else {
            Err(response)
        }
    }
}
