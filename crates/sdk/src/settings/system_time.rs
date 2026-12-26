//! Settings plans for the system clock services advertised by the host.

pub enum ServerPicker {
    Inspect(&'static str),
    Choose(Vec<(String, String)>),
}

pub enum Change {
    Timezone(String),
    ToggleAutomatic,
    Server { id: String, value: String },
}
