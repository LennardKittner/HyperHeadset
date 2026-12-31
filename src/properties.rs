use std::fmt::Debug;

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
pub enum PropertyType {
    ReadOnly,
    AlwaysReadOnly,
    ReadWrite,
}

#[derive(Debug)]
pub enum PropertyDescriptorWrapper<E> {
    Int(PropertyDescriptor<u8, E>, &'static [u8]),
    Bool(PropertyDescriptor<bool, E>),
    String(PropertyDescriptor<String, E>),
    #[cfg(feature = "eq-support")]
    SelectEQ {
        descriptor: PropertyDescriptor<String, E>,
        options: Vec<String>,
        active_preset: Option<String>,
        synced: bool,
    },
}

pub struct PropertyDescriptor<T: 'static, E> {
    pub name: &'static str,
    pub pretty_name: &'static str,
    pub data: Option<T>,
    pub suffix: &'static str,
    pub property_type: PropertyType,
    pub create_event: Option<fn(T) -> E>,
}

impl<T: Debug, E> Debug for PropertyDescriptor<T, E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PropertyDescriptor")
            .field("pretty_name", &self.pretty_name)
            .field("data", &self.data)
            .field("suffix", &self.suffix)
            .field("property_type", &self.property_type)
            .finish()
    }
}

pub fn format_int_value(value: u8, suffix: &str) -> String {
    if value == 0 && suffix == "min" {
        "never".to_string()
    } else {
        format!("{}{}", value, suffix)
    }
}
