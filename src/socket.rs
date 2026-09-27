use std::io;
use std::os::unix::net::UnixStream;
use std::time::Duration;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::UnixListener as TokioUnixListener;
use tokio::net::UnixStream as TokioUnixStream;
use tokio::sync::mpsc;
use tokio::sync::mpsc::Receiver;
use tokio::sync::mpsc::Sender;

use clap::Parser;

use crate::arguments::{ApplicationArguments, handle_arguments_async, prep_for_parsing};
use crate::async_device::AsyncHeadset;
#[cfg(not(feature = "eq-support"))]
use crate::debug_log_error;
use crate::devices::{DeviceEvent, DeviceProperties};
use crate::{CHANNEL_BUFFER_SIZE, debug_println};

/// path to the socket
pub const SOCKET_PATH: &str = "/hyper_headset.sock";

/// how long to wait for a missing client
const NEW_CONNECTION_TIMEOUT: Duration = Duration::from_millis(250);

/// Lets the application interface with the server as a client
pub struct SocketClient {
    cached_state: DeviceProperties,
    socket: UnixStream,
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

    /// create a new client and connect to the server
    pub fn new() -> io::Result<SocketClient> {
        let socket_path =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or("/run".to_string()) + SOCKET_PATH;
        let mut socket = UnixStream::connect(socket_path)?;
        let cached_state = SocketClient::get_state(&mut socket)?;

        Ok(SocketClient {
            cached_state,
            socket,
        })
    }

    /// get the cached device properties
    pub fn get_device_properties(&self) -> DeviceProperties {
        self.cached_state.clone()
    }

    /// refresh the device properties
    pub fn refresh(&mut self) -> io::Result<()> {
        self.cached_state = SocketClient::get_state(&mut self.socket)?;
        Ok(())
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

        if response.trim() == "Ok" {
            Ok(())
        } else {
            Err(response)
        }
    }
}

/// Handles the socket and connected clients
pub struct SocketHandler {
    command_rx: Receiver<(u64, ApplicationArguments)>,
    new_connection_rx: Receiver<(u64, Option<mpsc::Sender<String>>)>,
    clients: HashMap<u64, Sender<String>>,
    request_buffer: Vec<(u64, ApplicationArguments)>,
}

/// Per client run loop (server side)
async fn handle_client(
    client_id: u64,
    new_connection_tx: Sender<(u64, Option<mpsc::Sender<String>>)>,
    command_tx: Sender<(u64, ApplicationArguments)>,
    stream: TokioUnixStream,
) {
    let (state_tx, mut state_rx) = mpsc::channel::<String>(CHANNEL_BUFFER_SIZE);
    debug_log_error!(new_connection_tx.send((client_id, Some(state_tx))).await);

    let (reader, mut writer) = stream.into_split();

    let reader = TokioBufReader::new(reader);
    let mut lines = reader.lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let args = match ApplicationArguments::try_parse_from(prep_for_parsing(&line)) {
            Ok(args) => args,
            // --version is handled through the error
            // --help is handled explicitly so only options supported by the headset are listed
            Err(err) => {
                debug_log_error!(writer.write_all(err.to_string().as_bytes()).await);
                continue;
            }
        };
        debug_log_error!(command_tx.send((client_id, args)).await);
        let Some(respone) = state_rx.recv().await else {
            return;
        };
        debug_log_error!(writer.write_all(format!("{respone}\n\0").as_bytes()).await);
    }
    debug_log_error!(new_connection_tx.send((client_id, None)).await);
}

impl SocketHandler {
    /// checks if the socket already present and a server is listening
    pub fn socket_present() -> bool {
        let socket_path =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or("/run".to_string()) + SOCKET_PATH;
        UnixStream::connect(socket_path).is_ok()
    }

    /// create a new socket and listen for clients
    pub async fn new() -> io::Result<SocketHandler> {
        let socket_path =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or("/run".to_string()) + SOCKET_PATH;

        println!("Starting socket at {socket_path}");

        if std::fs::metadata(&socket_path).is_ok() {
            std::fs::remove_file(&socket_path)?;
        }
        let socket = TokioUnixListener::bind(socket_path)?;

        let (command_tx, command_rx) =
            mpsc::channel::<(u64, ApplicationArguments)>(CHANNEL_BUFFER_SIZE);
        let (new_connection_tx, new_connection_rx) =
            mpsc::channel::<(u64, Option<mpsc::Sender<String>>)>(CHANNEL_BUFFER_SIZE);
        tokio::spawn(async move {
            let mut client_id = 0;
            loop {
                let (stream, _) = match socket.accept().await {
                    Ok(stream) => stream,
                    Err(err) => {
                        eprintln!("Failed to establish socket connection with err: {err:}");
                        continue;
                    }
                };

                let new_connection_tx = new_connection_tx.clone();
                let command_tx = command_tx.clone();
                tokio::spawn(async move {
                    handle_client(client_id as u64, new_connection_tx, command_tx, stream).await;
                });
                client_id += 1;
            }
        });

        Ok(SocketHandler {
            command_rx,
            new_connection_rx,
            clients: HashMap::new(),
            request_buffer: Vec::new(),
        })
    }

    /// listen for new client commands
    /// This function is safe to cancel
    pub async fn recv_client_commands(&mut self) {
        self.command_rx
            .recv_many(&mut self.request_buffer, CHANNEL_BUFFER_SIZE)
            .await;
    }

    /// handles the commands relieved from `recv_client_commands`
    /// This function is separate from the receiving function to allow safe cancellation of the
    /// receiving function.
    /// This function is not safe to cancel.
    pub async fn handle_client_requests(&mut self, device: &mut AsyncHeadset) {
        for (client_id, arguments) in self.request_buffer.drain(..) {
            let result = match handle_arguments_async(true, &arguments, device).await {
                Ok(result) => result,
                Err(err) => format!("Err({err})"),
            };
            if !self.clients.contains_key(&client_id) {
                let mut buffer = Vec::new();
                if tokio::time::timeout(
                    NEW_CONNECTION_TIMEOUT,
                    self.new_connection_rx
                        .recv_many(&mut buffer, CHANNEL_BUFFER_SIZE),
                )
                .await
                .is_err()
                {
                    debug_println!("Client {client_id} not found");
                    continue;
                }
                for (client_id, sender) in buffer {
                    match sender {
                        Some(sender) => self.clients.insert(client_id, sender),
                        None => self.clients.remove(&client_id),
                    };
                }
            }
            if let Some(client) = self.clients.get(&client_id) {
                debug_log_error!(client.send(result).await);
            }
        }
    }
}
