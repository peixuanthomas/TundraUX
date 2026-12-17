//! Per-instance storage and localized notifications shared by hosts.
mod notification;
mod pages;

pub use notification::*;
pub use pages::{PageInstanceId, PageInstances};
