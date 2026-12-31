use hyper_headset::{
    PropertyDescriptor, PropertyDescriptorWrapper, PropertyType, headset::DeviceEvent,
};

#[derive(Debug)]
pub(super) enum GenericEvent {
    DeviceEvent(DeviceEvent),
    ApplicationEvent(ApplicationEvent),
}

#[derive(Debug)]
pub(super) enum ApplicationEvent {
    SyncSystemMute(bool),
    MonochromeIcons(bool),
    AutoSwitchAudio(bool),
}

impl From<ApplicationEvent> for GenericEvent {
    fn from(value: ApplicationEvent) -> Self {
        GenericEvent::ApplicationEvent(value)
    }
}

impl From<DeviceEvent> for GenericEvent {
    fn from(value: DeviceEvent) -> Self {
        GenericEvent::DeviceEvent(value)
    }
}

#[derive(Debug, Clone)]
pub(super) struct ApplicationSettings {
    pub(super) system_mute: bool,
    pub(super) audio_switcher: bool,
    pub(super) monochrome_icons: bool,
}

impl ApplicationSettings {
    pub(super) fn get_properties(&self) -> Vec<PropertyDescriptorWrapper<ApplicationEvent>> {
        vec![
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "sync_system_mute",
                pretty_name: "Sync system mute",
                data: Some(self.system_mute),
                suffix: "",
                property_type: PropertyType::ReadWrite,
                create_event: Some(ApplicationEvent::SyncSystemMute),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "monochrome_icons",
                pretty_name: "Monochrome icons",
                data: Some(self.monochrome_icons),
                suffix: "",
                property_type: PropertyType::ReadWrite,
                create_event: Some(ApplicationEvent::MonochromeIcons),
            }),
            PropertyDescriptorWrapper::Bool(PropertyDescriptor {
                name: "auto_switch_audio",
                pretty_name: "Auto switch audio",
                data: Some(self.audio_switcher),
                suffix: "",
                property_type: PropertyType::ReadWrite,
                create_event: Some(ApplicationEvent::AutoSwitchAudio),
            }),
        ]
    }
}
