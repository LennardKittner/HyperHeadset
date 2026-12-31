use std::time::Duration;

use crate::{
    CHANNEL_BUFFER_SIZE, DELAY_BETWEEN_RECONNECT_ATTEMPS, debug_log_error, debug_log_error_ret,
    headset::{
        ConnectOptions, DeviceError, DeviceEvent, DeviceProperties, Headset,
        connect_compatible_device,
    },
};
use tokio::sync::{
    mpsc::{self, error::TryRecvError},
    oneshot,
    watch::{self, error::RecvError},
};

const REFRESH_INTERVALL: Duration = Duration::from_millis(100);

/// commands send to the runner
enum AsyncCommands {
    Execute(Vec<DeviceEvent>, oneshot::Sender<Result<(), String>>),
    ActiveRefresh(oneshot::Sender<Result<(), DeviceError>>),
    PassiveRefresh(oneshot::Sender<Result<(), DeviceError>>),
}

/// an async wrapper around `Headset`
/// all function are save to be candled
pub struct AsyncHeadset {
    send_commands: mpsc::Sender<AsyncCommands>,
    receive_state: watch::Receiver<Option<DeviceProperties>>,
    receive_err: mpsc::Receiver<DeviceError>,
}

fn run_loop(
    mut recv_commands: mpsc::Receiver<AsyncCommands>,
    send_state: watch::Sender<Option<DeviceProperties>>,
    send_err: mpsc::Sender<DeviceError>,
    connect_options: &ConnectOptions,
    mut initial_device: Option<Headset>,
) {
    'reconnect: loop {
        // (Re-)connect to device
        let mut device = {
            if let Some(initial_device) = initial_device.take() {
                initial_device
            } else {
                let _ = send_state.send(None);
                loop {
                    match connect_compatible_device(connect_options) {
                        Ok(d) => {
                            break d;
                        }
                        Err(e) => {
                            debug_log_error!(send_err.blocking_send(e));
                        }
                    }
                    handle_requests(&mut recv_commands, &send_err, None);
                    std::thread::sleep(DELAY_BETWEEN_RECONNECT_ATTEMPS);
                }
            }
        };

        // Run tick loop while connected
        let mut run_counter = 0;
        let mut last_device_state = device.device_properties();
        let _ = send_state.send(Some(last_device_state.clone()));
        loop {
            if let Err(e) = if run_counter % 300 == 0 {
                device.active_refresh_state()
            } else {
                // to keep the same "tick rate" as a headset which supports passive refresh
                if !device.allow_passive_refresh() {
                    std::thread::sleep(REFRESH_INTERVALL);
                }
                device.passive_refresh_state()
            } {
                let minor_error = e.is_minor_error();
                debug_log_error!(send_err.blocking_send(e));
                // no response does not require a reconnect
                if !minor_error {
                    continue 'reconnect;
                }
            };
            run_counter += 1;
            let new_device_state = device.device_properties();
            if last_device_state != new_device_state {
                let _ = send_state.send(Some(new_device_state.clone()));
                last_device_state = new_device_state;
            }
            if handle_requests(&mut recv_commands, &send_err, Some(&mut device)) {
                continue 'reconnect;
            }
        }
    }
}

/// handle requests and return whether a reconnect is necessary
fn handle_requests(
    recv_commands: &mut mpsc::Receiver<AsyncCommands>,
    send_err: &mpsc::Sender<DeviceError>,
    mut device: Option<&mut Headset>,
) -> bool {
    let mut buffer = Vec::new();
    while let Ok(cmd) = recv_commands.try_recv() {
        buffer.push(cmd);
    }

    for command in buffer {
        let Some(ref mut device) = device else {
            match command {
                AsyncCommands::Execute(_, sender) => {
                    let _ = sender.send(Err(DeviceError::NoDeviceFound(String::new()).to_string()));
                }
                AsyncCommands::ActiveRefresh(sender) | AsyncCommands::PassiveRefresh(sender) => {
                    let _ = sender.send(Err(DeviceError::NoDeviceFound(String::new())));
                }
            }
            continue;
        };

        match command {
            AsyncCommands::Execute(commands, sender) => {
                if commands.is_empty() {
                    let _ = sender.send(Ok(()));
                    continue;
                }
                let mut result = Ok(());
                for command in commands {
                    if let Err(r) = device.try_apply(command) {
                        result = Err(r);
                        break;
                    }
                }
                let _ = sender.send(result);
                if let Err(e) = device.passive_refresh_state() {
                    let minor_error = e.is_minor_error();
                    debug_log_error!(send_err.blocking_send(e));
                    if !minor_error {
                        return true;
                    }
                }
                if let Err(e) = device.active_refresh_state() {
                    let minor_error = e.is_minor_error();
                    debug_log_error!(send_err.blocking_send(e));
                    if !minor_error {
                        return true;
                    }
                }
            }
            AsyncCommands::ActiveRefresh(sender) => {
                let result = device.active_refresh_state();
                let major_error = result.as_ref().is_err_and(|e| !e.is_minor_error());
                let _ = sender.send(result);
                if major_error {
                    return true;
                }
            }
            AsyncCommands::PassiveRefresh(sender) => {
                let result = device.passive_refresh_state();
                let major_error = result.as_ref().is_err_and(|e| !e.is_minor_error());
                let _ = sender.send(result);
                if major_error {
                    return true;
                }
            }
        }
    }
    false
}

impl AsyncHeadset {
    /// create a new async headset this will spawn a separate thread managing the sync device
    pub fn new(connect_options: ConnectOptions) -> AsyncHeadset {
        let (send_commands, recv_commands) = mpsc::channel(CHANNEL_BUFFER_SIZE);
        let (send_state, receive_state) = watch::channel(None);
        let (send_err, receive_err) = mpsc::channel(CHANNEL_BUFFER_SIZE);
        std::thread::spawn(move || {
            run_loop(recv_commands, send_state, send_err, &connect_options, None);
        });
        Self {
            send_commands,
            receive_state,
            receive_err,
        }
    }

    pub fn from_sync_device(connect_options: ConnectOptions, device: Headset) -> AsyncHeadset {
        let (send_commands, recv_commands) = mpsc::channel(CHANNEL_BUFFER_SIZE);
        let (send_state, receive_state) = watch::channel(None);
        let (send_err, receive_err) = mpsc::channel(CHANNEL_BUFFER_SIZE);
        std::thread::spawn(move || {
            run_loop(
                recv_commands,
                send_state,
                send_err,
                &connect_options,
                Some(device),
            );
        });
        Self {
            send_commands,
            receive_state,
            receive_err,
        }
    }

    /// get all errors encountered by the refresh thread
    pub fn drain_error(&mut self) -> Result<DeviceError, TryRecvError> {
        self.receive_err.try_recv()
    }

    /// get the current properties
    pub fn device_properties(&mut self) -> Option<DeviceProperties> {
        self.receive_state.borrow_and_update().clone()
    }

    /// wait until the state is updated
    pub async fn wait_for_update(&mut self) -> Result<(), RecvError> {
        self.receive_state.changed().await
    }

    /// refresh the state by querying the headset
    pub async fn active_refresh_state(&mut self) -> Result<(), DeviceError> {
        let (sender, receiver) = oneshot::channel();
        let _ = self
            .send_commands
            .send(AsyncCommands::ActiveRefresh(sender))
            .await;
        if let Ok(ret) = debug_log_error_ret!(receiver.await) {
            ret
        } else {
            Ok(())
        }
    }

    /// refresh the state by querying the headset
    pub async fn passive_refresh_state(&mut self) -> Result<(), DeviceError> {
        let (sender, receiver) = oneshot::channel();
        let _ = self
            .send_commands
            .send(AsyncCommands::PassiveRefresh(sender))
            .await;
        if let Ok(ret) = debug_log_error_ret!(receiver.await) {
            ret
        } else {
            Ok(())
        }
    }

    /// try to apply a command
    /// it may fail if the device does not support the specific command
    pub async fn try_apply(&mut self, command: Vec<DeviceEvent>) -> Result<(), String> {
        let (sender, receiver) = oneshot::channel();
        let _ = self
            .send_commands
            .send(AsyncCommands::Execute(command, sender))
            .await;
        if let Ok(ret) = debug_log_error_ret!(receiver.await) {
            ret
        } else {
            Ok(())
        }
    }
}
