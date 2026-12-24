//! Settings plans for the system clock services advertised by the host.
use super::TimeSync;
use crate::management::ManagementField as Field;

pub enum ServerPicker {
    Inspect(&'static str),
    Choose(Vec<(String, String)>),
}

pub enum Change {
    Timezone(String),
    ToggleAutomatic,
    Server { id: String, value: String },
}

pub struct TimeRules {
    pub timezone_action: &'static str,
    pub servers_action: &'static str,
    pub form_help: fn(&str, String, String) -> String,
    pub servers: fn(Option<&[Field]>) -> ServerPicker,
    pub summary: for<'a> fn(
        bool,
        bool,
        &dyn Fn(&str) -> Option<&'a [Field]>,
        &dyn Fn(&str) -> Option<String>,
    ) -> TimeSync,
    pub action: fn(&Change) -> &'static str,
    pub value: fn(Change, &[Field]) -> Option<(String, String)>,
}
