//! Settings form labels, rules and editable preference values.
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
