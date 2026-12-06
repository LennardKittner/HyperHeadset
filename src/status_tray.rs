use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    Arc,
};

use hyper_headset::devices::{format_int_value, DeviceEvent, DeviceProperties, PropertyType};
use ksni::{
    menu::{StandardItem, SubMenu},
    Handle, MenuItem, ToolTip, Tray, TrayMethods,
};

use crate::tray_battery_icon_state::TrayBatteryIconState;

/// Escape underscores for ksni labels (single `_` is an accelerator prefix).
#[cfg(feature = "eq-support")]
fn escape_label(s: &str) -> String {
    s.replace('_', "__")
}

pub struct TrayHandler {
    handle: Handle<StatusTray>,
}

const NO_COMPATIBLE_DEVICE: &str = "No compatible device found.\nIs the dongle plugged in?\nIf you are using Linux did you\nadd the Udev rules?";
const HEADSET_NOT_CONNECTED: &str = "Headset is not connected";

impl TrayHandler {
    pub async fn new(tray: StatusTray) -> Result<Self, ksni::Error> {
        let handle = tray.spawn().await?;
        Ok(TrayHandler { handle })
    }

    pub async fn update(&self, properties: &DeviceProperties) {
        let device_properties = properties.clone();
        self.handle
            .update(|tray| {
                #[cfg(feature = "eq-support")]
                if let Some(ref to) = tray.pending_eq_transition {
                    // Clear pending transition once the target preset is confirmed active and synced.
                    if device_properties.active_eq_preset.as_deref() == Some(to.as_str())
                        && device_properties.eq_synced == Some(true)
                    {
                        tray.pending_eq_transition = None;
                    }
                }
                tray.device_properties = Some(device_properties);
            })
            .await;
    }

    pub async fn clear_state(&self) {
        self.handle
            .update(|tray| {
                #[cfg(feature = "eq-support")]
                {
                    tray.pending_eq_transition = None;
                }
                tray.device_properties = None;
            })
            .await;
    }
}

pub struct StatusTray {
    theme_name: Option<String>,
    device_properties: Option<DeviceProperties>,
    update_sender: Sender<DeviceEvent>,
    monochrome_icons: bool,
    auto_switch_audio: Arc<AtomicBool>,
    /// Target preset of an in-flight EQ switch, so the menu gives instant visual
    /// feedback before the main loop confirms the HID writes finished. Cleared once
    /// the target is confirmed active and synced.
    #[cfg(feature = "eq-support")]
    pending_eq_transition: Option<String>,
}

impl StatusTray {
    pub fn new(
        update_sender: Sender<DeviceEvent>,
        monochrome_icons: bool,
        auto_switch_audio: Arc<AtomicBool>,
    ) -> Self {
        let theme_name = linicon::get_system_theme();
        StatusTray {
            theme_name,
            device_properties: None,
            update_sender,
            monochrome_icons,
            auto_switch_audio,
            #[cfg(feature = "eq-support")]
            pending_eq_transition: None,
        }
    }

    fn exit_icon(&self) -> &'static str {
        if self.monochrome_icons {
            "application-exit-symbolic"
        } else {
            "application-exit"
        }
    }

    fn auto_switch_label(&self) -> &'static str {
        if self.auto_switch_audio.load(Ordering::Relaxed) {
            "Auto-switch audio: on"
        } else {
            "Auto-switch audio: off"
        }
    }
}

impl Tray for StatusTray {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn icon_name(&self) -> String {
        TrayBatteryIconState::from_device_properties(self.device_properties.as_ref())
            .linux_icon_name(self.monochrome_icons, self.theme_name.as_ref())
            .to_string()
    }

    fn tool_tip(&self) -> ToolTip {
        let auto_switch_line = self.auto_switch_label();
        let Some(device_properties) = self.device_properties.as_ref() else {
            return ToolTip {
                title: format!("HyperHeadset v{}", env!("CARGO_PKG_VERSION")),
                description: format!("{NO_COMPATIBLE_DEVICE}\n{auto_switch_line}"),
                icon_name: TrayBatteryIconState::NoDevice
                    .linux_icon_name(self.monochrome_icons, self.theme_name.as_ref()),
                icon_pixmap: Vec::new(),
            };
        };
        let mut description = if device_properties.connected.unwrap_or(false) {
            device_properties
                .to_string_with_padding(0)
                .lines()
                .filter(|l| !l.contains("Unknown"))
                .collect::<Vec<&str>>()
                .join("\n")
        } else {
            HEADSET_NOT_CONNECTED.to_string()
        };
        if !description.is_empty() {
            description.push('\n');
        }
        description.push_str(auto_switch_line);

        ToolTip {
            title: device_properties
                .device_name
                .clone()
                .unwrap_or("Unknown".to_string()),
            description,
            icon_name: TrayBatteryIconState::from_device_properties(Some(device_properties))
                .linux_icon_name(self.monochrome_icons, self.theme_name.as_ref())
                .to_string(),
            icon_pixmap: Vec::new(),
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let exit_icon = self.exit_icon();
        let make_exit = || StandardItem {
            label: "Quit".into(),
            icon_name: exit_icon.into(),
            activate: Box::new(|_| std::process::exit(0)),
            ..Default::default()
        };
        let make_about = || {
            let version_str = format!("HyperHeadset v{}", env!("CARGO_PKG_VERSION"));
            let version_str_clone = version_str.clone();
            let items: Vec<MenuItem<StatusTray>> = vec![
                StandardItem {
                    label: format!("{} (Copy)", version_str),
                    enabled: true,
                    activate: Box::new(move |_| {
                        let _ = hyper_headset::copy_to_clipboard(&version_str_clone);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: "GitHub (Open URL)".into(),
                    enabled: true,
                    activate: Box::new(|_| {
                        hyper_headset::open_url("https://github.com/LennardKittner/HyperHeadset");
                    }),
                    ..Default::default()
                }
                .into(),
            ];
            SubMenu {
                label: "About".into(),
                submenu: items,
                ..Default::default()
            }
        };
        let make_auto_switch = || StandardItem {
            label: self.auto_switch_label().into(),
            enabled: true,
            activate: Box::new(|this: &mut StatusTray| {
                this.auto_switch_audio.fetch_xor(true, Ordering::Relaxed);
            }),
            ..Default::default()
        };
        let mut menu_items: Vec<MenuItem<Self>> = Vec::new();

        let Some(device_properties) = self.device_properties.as_ref() else {
            menu_items.push(
                StandardItem {
                    label: NO_COMPATIBLE_DEVICE.to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
            menu_items.push(MenuItem::Separator);
            menu_items.push(make_auto_switch().into());
            menu_items.push(make_about().into());
            menu_items.push(make_exit().into());
            return menu_items;
        };

        if !device_properties.connected.unwrap_or(false) {
            menu_items.push(
                StandardItem {
                    label: HEADSET_NOT_CONNECTED.to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
            menu_items.push(MenuItem::Separator);
            menu_items.push(make_auto_switch().into());
            menu_items.push(make_about().into());
            menu_items.push(make_exit().into());
            return menu_items;
        }
        if let Some(issue) = device_properties.usb_quirk_issue {
            let mut warning_items: Vec<MenuItem<Self>> = issue
                .explanation()
                .iter()
                .map(|line| {
                    StandardItem {
                        label: line.to_string(),
                        enabled: false,
                        ..Default::default()
                    }
                    .into()
                })
                .collect();
            warning_items.push(MenuItem::Separator);
            warning_items.push(
                StandardItem {
                    label: "Fix (opens a terminal)".into(),
                    activate: Box::new(|_| hyper_headset::launch_usb_quirk_fix()),
                    ..Default::default()
                }
                .into(),
            );
            // Menus can't color text, so the emoji and themed icon carry the color.
            menu_items.push(
                SubMenu {
                    label: "⚠️ Headset replies blocked".into(),
                    icon_name: "dialog-warning".into(),
                    submenu: warning_items,
                    ..Default::default()
                }
                .into(),
            );
            menu_items.push(MenuItem::Separator);
        }
        for property in device_properties.get_properties() {
            match property {
                hyper_headset::devices::PropertyDescriptorWrapper::Int(property, []) => {
                    let Some(current_value) = property.data else {
                        continue;
                    };
                    let create_event = property.create_event;
                    menu_items.push(
                        StandardItem {
                            label: format!(
                                "{}: {}",
                                property.pretty_name,
                                format_int_value(current_value, property.suffix)
                            ),
                            enabled: false,
                            activate: Box::new(move |_| {
                                let _ = (create_event)(!current_value);
                            }),
                            ..Default::default()
                        }
                        .into(),
                    );
                }
                hyper_headset::devices::PropertyDescriptorWrapper::Int(property, options) => {
                    let writable = property.property_type == PropertyType::ReadWrite;
                    if property.data.is_none() && !writable {
                        continue;
                    }
                    let create_event = property.create_event;
                    let sub_menu = options
                        .iter()
                        .map(|val| {
                            let update_sender = self.update_sender.clone();
                            StandardItem {
                                label: format_int_value(*val, property.suffix),
                                enabled: writable,
                                activate: Box::new(move |_| {
                                    if let Some(command) = (create_event)(*val) {
                                        let _ = update_sender.send(command);
                                    }
                                }),
                                ..Default::default()
                            }
                            .into()
                        })
                        .collect();
                    let current_value = property
                        .data
                        .map(|value| format_int_value(value, property.suffix))
                        .unwrap_or_else(|| "Unknown".to_string());
                    menu_items.push(
                        SubMenu {
                            label: format!("{}: {}", property.pretty_name, current_value),
                            enabled: writable,
                            submenu: sub_menu,
                            ..Default::default()
                        }
                        .into(),
                    );
                }
                hyper_headset::devices::PropertyDescriptorWrapper::Bool(property) => {
                    let writable = property.property_type == PropertyType::ReadWrite;
                    if property.data.is_none() && !writable {
                        continue;
                    }
                    let current_value = property.data.unwrap_or(false);
                    let create_event = property.create_event;
                    let update_sender = self.update_sender.clone();
                    menu_items.push(
                        StandardItem {
                            label: format!(
                                "{}: {}{}",
                                property.pretty_name, current_value, property.suffix
                            ),
                            enabled: writable,
                            activate: Box::new(move |_| {
                                if let Some(command) = (create_event)(!current_value) {
                                    let _ = update_sender.send(command);
                                }
                            }),
                            ..Default::default()
                        }
                        .into(),
                    );
                }
                hyper_headset::devices::PropertyDescriptorWrapper::String(property) => {
                    let Some(current_value) = property.data else {
                        continue;
                    };
                    let create_event = property.create_event;
                    menu_items.push(
                        StandardItem {
                            label: format!(
                                "{}: {}{}",
                                property.pretty_name, current_value, property.suffix
                            ),
                            enabled: false,
                            activate: Box::new(move |_| {
                                let _ = (create_event)(String::new());
                            }),
                            ..Default::default()
                        }
                        .into(),
                    );
                }
                #[cfg(feature = "eq-support")]
                hyper_headset::devices::PropertyDescriptorWrapper::SelectEQ {
                    descriptor,
                    options,
                    active_preset,
                    synced,
                } => {
                    if options.is_empty() {
                        // No options available — show as read-only label if data exists
                        if let Some(ref current_value) = descriptor.data {
                            menu_items.push(
                                StandardItem {
                                    label: escape_label(&format!(
                                        "{}: {}{}",
                                        descriptor.pretty_name, current_value, descriptor.suffix
                                    )),
                                    enabled: false,
                                    ..Default::default()
                                }
                                .into(),
                            );
                        }
                        continue;
                    }

                    menu_items.push(MenuItem::Separator);

                    let active_name = active_preset.as_deref();
                    let active_index =
                        active_name.and_then(|name| options.iter().position(|n| n == name));

                    let applying_name = if !synced { active_name } else { None };

                    // Immediate visual feedback: pending_eq_transition is set on click before
                    // the main loop confirms the HID writes, so the spinner appears instantly.
                    // The previously active preset keeps its ✓ until the switch is confirmed.
                    let pending_target = self.pending_eq_transition.as_deref();

                    // Use StandardItem (not RadioGroup) so that clicking a preset closes the
                    // menu — KDE Plasma doesn't re-render radio toggle-state while a submenu
                    // is open, causing stale checked circles to accumulate across selections.
                    let preset_items = options.iter().enumerate().map(|(idx, name)| {
                        let label = if pending_target == Some(name.as_str()) {
                            // Spinner: user just selected this, HID writes in progress.
                            format!("↻ {}", escape_label(name))
                        } else if applying_name == Some(name.as_str()) {
                            escape_label(&format!("{} (applying...)", name))
                        } else if Some(idx) == active_index {
                            format!("✓ {}", escape_label(name))
                        } else {
                            format!("  {}", escape_label(name))
                        };
                        let name_clone = name.clone();
                        StandardItem {
                            label,
                            enabled: true,
                            activate: Box::new(move |this: &mut StatusTray| {
                                // Set immediately so the next menu() call shows feedback
                                // before the main loop has time to update device_properties.
                                this.pending_eq_transition = Some(name_clone.clone());
                                let _ = this
                                    .update_sender
                                    .send(DeviceEvent::EqualizerPreset(name_clone.clone()));
                            }),
                            ..Default::default()
                        }
                        .into()
                    });

                    // Trailing "Edit with..." entry only exists when eq-editor is compiled in;
                    // kept as a Vec (rather than pushing into submenu_items) so the binding
                    // never needs to be mut when the feature is off.
                    #[cfg(feature = "eq-editor")]
                    let editor_items: Vec<MenuItem<StatusTray>> = vec![
                        MenuItem::Separator,
                        StandardItem {
                            label: escape_label("Edit with: hyper_headset_cli --eq"),
                            enabled: true,
                            activate: Box::new(|_| {
                                hyper_headset::launch_eq_editor();
                            }),
                            ..Default::default()
                        }
                        .into(),
                    ];
                    #[cfg(not(feature = "eq-editor"))]
                    let editor_items: Vec<MenuItem<StatusTray>> = vec![];

                    let submenu_items: Vec<MenuItem<StatusTray>> =
                        preset_items.chain(editor_items).collect();

                    menu_items.push(
                        SubMenu {
                            label: escape_label(&format!(
                                "{}: {}",
                                descriptor.pretty_name,
                                descriptor.data.as_deref().unwrap_or("Unknown")
                            )),
                            submenu: submenu_items,
                            ..Default::default()
                        }
                        .into(),
                    );
                }
            }
        }

        menu_items.push(MenuItem::Separator);
        menu_items.push(make_auto_switch().into());
        menu_items.push(make_about().into());
        menu_items.push(make_exit().into());
        menu_items
    }
}
