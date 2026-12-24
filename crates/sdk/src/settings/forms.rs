//! Settings form labels, rules and editable preference values.
use super::{AutoAdminPolicy, Field, Group, Picker, StatusTextAlignment};
use crate::Text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reset {
    Settings,
    UserData,
}

pub enum PickerAccess {
    Personal,
    Global,
    Unavailable,
    Error(Text),
}

pub struct FormRules {
    pub timeout_options: &'static [u64],
    pub top_bar_alignments: &'static [StatusTextAlignment],
    pub auto_admin_policies: &'static [AutoAdminPolicy],
    pub status_alignment_label: fn(StatusTextAlignment) -> String,
    pub timeout_index: fn(u64) -> usize,
    pub timeout_label: fn(u64) -> String,
    pub color_error: fn() -> Text,
    pub validate_color: fn(&str) -> Option<Text>,
    pub validate_weather: fn(&str) -> Option<Text>,
    pub weather_location: fn(&str) -> Option<String>,
    pub weather_confirmation: fn(&str) -> Option<(Text, Text)>,
    pub validate_extensions: fn(&str) -> Option<Text>,
    pub validate_server: fn(&str, usize) -> Option<Text>,
    pub reset_confirmation: fn(Reset) -> (Text, Text),
    pub picker_access: fn(Picker, bool, bool) -> PickerAccess,
    pub browser_search_label: fn() -> Text,
    pub browser_selection: fn(Field, &[Group]) -> Field,
    pub parse_extensions: fn(&str) -> Result<Vec<String>, Text>,
    pub format_extensions: fn(&[String]) -> String,
    pub storage_key: fn(Field) -> Option<&'static str>,
}
