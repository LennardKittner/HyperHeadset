use std::io;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    sync::mpsc::{self, Sender},
};

use clap::Parser;

use crate::arguments::{handle_arguments, prep_for_parsing, ApplicationArguments};
use crate::devices::Headset;
#[cfg(not(feature = "eq-support"))]
use crate::{debug_log_error, debug_log_error_ret};

pub const SOCKET_PATH: &str = "/hyper_headset.sock";

pub struct SocketHandler {
    command_rx: Receiver<(u64, ApplicationArguments)>,
    new_connection_rx: Receiver<(u64, Option<mpsc::Sender<String>>)>,
    clients: HashMap<u64, Sender<String>>,
}

impl SocketHandler {
    pub fn new() -> io::Result<SocketHandler> {
        let socket_path =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or("/run".to_string()) + SOCKET_PATH;

        if std::fs::metadata(&socket_path).is_ok() {
            std::fs::remove_file(&socket_path)?;
        }
        let socket = UnixListener::bind(socket_path)?;

        let (command_tx, command_rx) = mpsc::channel::<(u64, ApplicationArguments)>();
        let (new_connection_tx, new_connection_rx) =
            mpsc::channel::<(u64, Option<mpsc::Sender<String>>)>();
        std::thread::spawn(move || {
            for (client_id, stream) in socket.incoming().enumerate() {
                let stream = match stream {
                    Ok(stream) => stream,
                    Err(err) => {
                        eprintln!("Failed to establish socket connection with err: {err:}");
                        continue;
                    }
                };

                let new_connection_tx = new_connection_tx.clone();
                let command_tx = command_tx.clone();
                std::thread::spawn(move || {
                    let (state_tx, state_rx) = mpsc::channel::<String>();
                    debug_log_error!(new_connection_tx.send((client_id as u64, Some(state_tx))));

                    let Ok(mut writer) = debug_log_error_ret!(stream.try_clone()) else {
                        return;
                    };
                    let reader = BufReader::new(stream);
                    for line in reader.lines() {
                        let Ok(line) = line else {
                            continue;
                        };
                        let args =
                            match ApplicationArguments::try_parse_from(prep_for_parsing(&line)) {
                                Ok(args) => args,
                                // --version is handled through the error
                                Err(err) => {
                                    debug_log_error!(writer.write_all(err.to_string().as_bytes()));
                                    continue;
                                }
                            };
                        debug_log_error!(command_tx.send((client_id as u64, args)));
                        let response = match state_rx.recv() {
                            Ok(response) => format!("{response}\n"),
                            Err(err) => format!("{err:?}\n"),
                        };
                        debug_log_error!(writer.write_all(response.as_bytes()));
                    }
                    debug_log_error!(new_connection_tx.send((client_id as u64, None)));
                });
            }
        });

        Ok(SocketHandler {
            command_rx,
            new_connection_rx,
            clients: HashMap::new(),
        })
    }

    pub fn handle_client_requests(&mut self, device: &mut Headset, timeout: Duration) {
        let first = self.command_rx.recv_timeout(timeout);
        for (client_id, arguments) in first.into_iter().chain(self.command_rx.try_iter()) {
            let result = match handle_arguments(true, &arguments, device) {
                Ok(result) => result,
                Err(err) => format!("Err({err})"),
            };
            if !self.clients.contains_key(&client_id) {
                let first = self
                    .new_connection_rx
                    .recv_timeout(Duration::from_millis(500));
                for (client_id, sender) in
                    first.into_iter().chain(self.new_connection_rx.try_iter())
                {
                    match sender {
                        Some(sender) => self.clients.insert(client_id, sender),
                        None => self.clients.remove(&client_id),
                    };
                }
            }
            if let Some(client) = self.clients.get(&client_id) {
                debug_log_error!(client.send(result));
            }
        }
    }
}
