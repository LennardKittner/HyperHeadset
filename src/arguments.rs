const SHOW_ALL_OPTIONS: bool = false;

use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    sync::{LazyLock, OnceLock},
    time::Duration,
};

use crate::{
    async_device::AsyncHeadset,
    devices::{DeviceEvent, DeviceProperties, Headset},
};
use clap::{CommandFactory, Parser};

/// Whether the app should use verbose logging
pub static VERBOSE: OnceLock<bool> = OnceLock::new();

/// Keywords used in program arguments
static KEYWORDS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let mut keywords = Vec::new();

    for arg in ApplicationArguments::command().get_arguments() {
        if let Some(name) = arg.get_long() {
            keywords.push(name.to_string());
        }
        for alias in arg.get_aliases().unwrap_or(vec![]) {
            keywords.push(alias.to_string());
        }
    }
    keywords.push("version".to_string());

    keywords.into_iter().collect()
});

/// Specify which argument set to use
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ArgumentSet {
    Cli,
    Tray,
    Server,
}

impl ArgumentSet {
    fn get_additional_args(&self) -> Vec<&'static str> {
        match self {
            Self::Cli => vec!["verbose", "server", "refresh_interval", "help", "json"],
            Self::Tray => vec![
                "verbose",
                "help",
                "press_mute_key",
                "monochrome_icons",
                "auto_switch_audio",
                "fallback_sink",
            ],
            Self::Server => vec!["subscribe", "raw", "help", "raw", "json"],
        }
    }
    fn get_description(&self) -> &'static str {
        match self {
            Self::Cli => "A CLI application for monitoring and managing HyperX headsets.",
            Self::Tray => "A tray application for monitoring and managing HyperX headsets.",
            Self::Server => {
                "The HyperHeadset socket / server interface. Prefixing a command with \"--\" is optional."
            }
        }
    }
}

#[derive(Debug)]
pub enum ApplicationEvent {
    SyncSystemMute(bool),
    MonochromeIcons(bool),
    AutoSwitchAudio(bool),
}

#[derive(Debug, Parser, Clone)]
#[command(
    name = env!("CARGO_PKG_NAME"),
    version = env!("CARGO_PKG_VERSION"),
    author = env!("CARGO_PKG_AUTHORS"),
    about = "A CLI application for monitoring and managing HyperX headsets.",
    after_help = "Help only lists commands supported by this headset.",
    disable_help_flag = true,
)]
pub struct ApplicationArguments {
    #[arg(
        long,
        alias = "automatic_shutdown",
        value_parser = clap::value_parser!(u8),
        help = "Set the delay in minutes after which the headset will automatically shutdown.\n0 will disable automatic shutdown."
    )]
    pub automatic_shutdown: Option<u8>,

    #[arg(
        long,
        value_parser = clap::value_parser!(bool),
        help = "Mute or unmute the headset."
    )]
    pub mute: Option<bool>,

    #[arg(
        long,
        alias = "enable_side_tone",
        value_parser = clap::value_parser!(bool),
        help = "Enable or disable side tone."
    )]
    pub enable_side_tone: Option<bool>,

    #[arg(
        long,
        alias = "side_tone_volume",
        value_parser = clap::value_parser!(u8),
        help = "Set the side tone volume."
    )]
    pub side_tone_volume: Option<u8>,

    #[arg(
        long,
        alias = "enable_voice_prompt",
        value_parser = clap::value_parser!(bool),
        help = "Enable voice prompt. This may not be supported on your device."
    )]
    pub enable_voice_prompt: Option<bool>,

    #[arg(
        long,
        alias = "surround_sound",
        value_parser = clap::value_parser!(bool),
        help = "Enables surround sound. This may be on by default and cannot be changed on your device."
    )]
    pub surround_sound: Option<bool>,

    #[arg(
        long,
        alias = "mute_playback",
        value_parser = clap::value_parser!(bool),
        help = "Mute or unmute playback. This may not be supported on your device."
    )]
    pub mute_playback: Option<bool>,

    #[arg(
        long,
        alias = "activate_noise_gate",
        value_parser = clap::value_parser!(bool),
        help = "Activates noise gate."
    )]
    pub activate_noise_gate: Option<bool>,

    #[arg(
        long,
        alias = "refresh_interval",
        default_value = "3",
        help = "Set the refresh interval (in seconds)"
    )]
    pub refresh_interval: u64,

    #[cfg(feature = "eq-support")]
    #[arg(
        long,
        value_name = "BAND=DB,...",
        help = "Set full EQ profile. Unspecified bands reset to 0 dB.\n\
                BAND: index 0-9 or frequency (1khz, 250hz). Bare integers are indices, not Hz.\n\
                \x20 [0=32Hz, 1=64Hz, 2=125Hz, 3=250Hz, 4=500Hz, 5=1kHz, 6=2kHz, 7=4kHz, 8=8kHz, 9=16kHz]\n\
                DB: -12.0 to 12.0.\n\
                Example: --eq-profile 5=-12.0,1khz=3.0,16khz=4.0"
    )]
    pub eq_profile: Option<String>,

    #[cfg(feature = "eq-support")]
    #[arg(
        long,
        action = clap::ArgAction::Append,
        value_name = "BAND=DB[,...]",
        help = "Adjust specific bands. Repeatable, comma-separated (last write wins per band).\n\
                Others unchanged. Use alone or with --eq-profile (overrides on top of the profile).\n\
                See --eq-profile for band/dB reference.\n\
                Example: --eq-band 5=-12.0,1khz=3.0 --eq-band 1=-12.0",
    )]
    pub eq_band: Vec<String>,

    #[arg(
        long,
        alias = "press_mute_key",
        action = clap::ArgAction::Set,
        default_value = "true",
        help = "The app will simulate pressing the microphone mute key whenever the headset is muted or unmuted."
    )]
    pub press_mute_key: bool,

    #[arg(
        long,
        alias = "monochrome_icons",
        action = clap::ArgAction::Set,
        default_value = "false",
        help = "Use the symbolic (monochrome) variants of the system tray icons"
    )]
    pub monochrome_icons: bool,

    #[arg(
        long,
        alias = "auto_switch_audio",
        action = clap::ArgAction::Set,
        num_args = 0..=1,
        default_value = "false",
        default_missing_value = "true",
        help = "Automatically switch the default audio output when the headset connects or disconnects"
    )]
    pub auto_switch_audio: bool,

    #[arg(
        long,
        alias = "fallback_sink",
        value_name = "SINK",
        help = "Audio output sink name to switch to when the headset disconnects (defaults to the previously active sink)"
    )]
    pub fallback_sink: Option<String>,

    #[arg(long, short = 'v', action = clap::ArgAction::SetTrue, help = "Use verbose output")]
    pub verbose: bool,

    #[arg(long, short = 'h', action = clap::ArgAction::SetTrue, help = "Print help")]
    pub help: bool,

    #[arg(long, action = clap::ArgAction::SetTrue, help = "The headset state as formatted string.")]
    pub raw: bool,

    #[arg(long, action = clap::ArgAction::SetTrue, help = "Use JSON output. Time is in seconds.")]
    pub json: bool,

    #[arg(long, action = clap::ArgAction::SetTrue, help = "Keep the application running and accept commands from stdin and, on Linux, via a Unix socket.")]
    pub server: bool,

    #[arg(long, action = clap::ArgAction::SetTrue, help = "When ever the state updated an update is send in JSON format", hide = true)]
    pub subscribe: bool,

    #[cfg(feature = "eq-editor")]
    #[arg(
        long,
        action = clap::ArgAction::SetTrue,
        help = "Open interactive EQ editor (TUI).\nThis may not be supported on your device."
    )]
    pub eq: bool,
}

impl ApplicationArguments {
    /// wrapper around try_parse only parsing arguments from the given `argument_set` and commands
    /// available for the device
    pub fn try_parse_from_with<I, T>(
        argument_set: ArgumentSet,
        properties: &Option<DeviceProperties>,
        args: I,
    ) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        create_command_for_headset(argument_set, properties).try_get_matches_from(&args)?;
        Self::try_parse_from(&args)
    }

    pub fn parse_with_set(
        argument_set: ArgumentSet,
        properties: &Option<DeviceProperties>,
    ) -> Self {
        create_command_for_headset(argument_set, properties).get_matches();
        ApplicationArguments::parse()
    }
}

/// create a command only containing option in the argument set and supported by the device
pub fn create_command_for_headset(
    argument_set: ArgumentSet,
    properties: &Option<DeviceProperties>,
) -> clap::Command {
    let mut cmd = ApplicationArguments::command();

    if SHOW_ALL_OPTIONS {
        return cmd;
    }

    type Check = fn(&DeviceProperties) -> bool;

    let properties = if let Some(properties) = properties {
        properties
    } else {
        &DeviceProperties::new(0, 0, None)
    };
    let options: HashMap<&str, Check> = HashMap::from([
        (
            "automatic_shutdown",
            (|d| d.can_set_automatic_shutdown) as Check,
        ),
        ("mute", |d| d.can_set_mute),
        ("enable_side_tone", |d| d.can_set_side_tone),
        ("side_tone_volume", |d| d.can_set_side_tone_volume),
        ("enable_voice_prompt", |d| d.can_set_voice_prompt),
        ("surround_sound", |d| d.can_set_surround_sound),
        ("mute_playback", |d| d.can_set_silent_mode),
        ("activate_noise_gate", |d| d.can_set_noise_gate),
        #[cfg(feature = "eq-support")]
        ("eq_profile", |d| d.can_set_equalizer),
        #[cfg(feature = "eq-support")]
        ("eq_band", |d| d.can_set_equalizer),
        #[cfg(feature = "eq-editor")]
        ("eq", |d| d.can_set_equalizer),
    ]);

    let additional_args = argument_set.get_additional_args();

    if argument_set == ArgumentSet::Cli {
        cmd = cmd.mut_arg("refresh_interval", |a| a.requires("server"));
    }

    let args = cmd.get_arguments().filter(|arg| {
        let id = arg.get_id().as_str();
        additional_args.contains(&id) || options.get(id).map(|f| f(properties)).unwrap_or(false)
    });

    let current_device_message = if let Some(ref device_name) = properties.device_name {
        format!("\nCurrent headset: {device_name}")
    } else {
        "\nNo compatible headset detected.".to_string()
    };

    clap::Command::new(env!("CARGO_PKG_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .author(env!("CARGO_PKG_AUTHORS"))
        .about(argument_set.get_description())
        .after_help(format!(
            "Help only lists commands supported by this headset.{current_device_message}"
        ))
        .disable_help_flag(true)
        .args(args)
}

/// Adds "--" to flags and prepends ">" as the application name
pub fn prep_for_parsing(input: &str) -> Vec<String> {
    ("> ".to_string() + input)
        .split_whitespace()
        .map(|entry| {
            //This could cause problems if the name of an eq preset is the same as a keyword but, I
            //think that trade-off is fine
            if KEYWORDS.contains(entry) {
                "--".to_string() + entry
            } else {
                entry.to_string()
            }
        })
        .collect::<Vec<_>>()
}

/// Meta information for the
#[derive(Debug, PartialEq, Eq)]
pub enum MetaInfo {
    None,
    NewSubscriber,
}

/// Handle application arguments also issues commands to the headset
pub fn handle_arguments(
    argument_set: ArgumentSet,
    arguments: &ApplicationArguments,
    device: &mut Headset,
) -> Result<(MetaInfo, String), String> {
    let commands = extract_commands(arguments);

    let commands_issued = !commands.is_empty();
    for command in commands {
        device.try_apply(command)?;
    }

    if commands_issued {
        device.passive_refresh_state().map_err(|e| e.to_string())?;
        device.active_refresh_state().map_err(|e| e.to_string())?;
    }

    let mut meta_info = MetaInfo::None;
    if arguments.subscribe {
        meta_info = MetaInfo::NewSubscriber;
    }

    if arguments.help {
        return Ok((
            meta_info,
            create_command_for_headset(argument_set, &Some(device.device_properties()))
                .render_long_help()
                .to_string(),
        ));
    }
    if arguments.json {
        return Ok((meta_info, device.device_properties().to_json()));
    }
    if arguments.raw {
        return Ok((meta_info, device.device_properties().to_string()));
    }
    Ok((meta_info, "Ok".to_string()))
}

/// Handle application arguments also issues commands to the headset
/// Some arguments only make sense as launch arguments, which can be disabled using
pub async fn handle_arguments_async(
    argument_set: ArgumentSet,
    arguments: &ApplicationArguments,
    device: &mut AsyncHeadset,
) -> Result<(MetaInfo, String), String> {
    let commands = extract_commands(arguments);

    device.try_apply(commands).await?;

    let mut meta_info = MetaInfo::None;
    if arguments.subscribe {
        meta_info = MetaInfo::NewSubscriber;
    }

    if arguments.help {
        return Ok((
            meta_info,
            create_command_for_headset(
                argument_set,
                &Some(device.device_properties()).ok_or("No device state found".to_string())?,
            )
            .render_long_help()
            .to_string(),
        ));
    }
    if arguments.json {
        return Ok((
            meta_info,
            device
                .device_properties()
                .ok_or("No device state found".to_string())?
                .to_json(),
        ));
    }
    if arguments.raw {
        return Ok((
            meta_info,
            device
                .device_properties()
                .ok_or("No device state found".to_string())?
                .to_string(),
        ));
    }
    Ok((meta_info, "Ok".to_string()))
}

fn extract_commands(arguments: &ApplicationArguments) -> Vec<DeviceEvent> {
    let mut commands = Vec::new();

    if let Some(delay) = arguments.automatic_shutdown {
        commands.push(DeviceEvent::AutomaticShutdownAfter(Duration::from_secs(
            delay as u64 * 60,
        )));
    }
    if let Some(mute) = arguments.mute {
        commands.push(DeviceEvent::Muted(mute));
    }
    if let Some(enable) = arguments.enable_side_tone {
        commands.push(DeviceEvent::SideToneOn(enable));
    }
    if let Some(volume) = arguments.side_tone_volume {
        commands.push(DeviceEvent::SideToneVolume(volume));
    }
    if let Some(enable) = arguments.enable_voice_prompt {
        commands.push(DeviceEvent::VoicePrompt(enable));
    }
    if let Some(surround_sound) = arguments.surround_sound {
        commands.push(DeviceEvent::SurroundSound(surround_sound));
    }
    if let Some(mute_playback) = arguments.mute_playback {
        commands.push(DeviceEvent::Silent(mute_playback));
    }
    if let Some(activate) = arguments.activate_noise_gate {
        commands.push(DeviceEvent::NoiseGateActive(activate));
    }
    commands
}
