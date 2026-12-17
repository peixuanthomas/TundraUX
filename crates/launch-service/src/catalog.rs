use i18n::{LocalizedText, msg};
use platform::PlatformKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltInApplicationDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub type_label: &'static str,
    pub admin_only: bool,
    pub platforms: &'static [PlatformKind],
}

fn catalog_text(value: &'static str) -> LocalizedText {
    if value.starts_with("app-") {
        msg!(value).into()
    } else {
        value.into()
    }
}

impl BuiltInApplicationDescriptor {
    pub fn localized_name(&self) -> LocalizedText {
        catalog_text(self.name)
    }

    pub fn localized_description(&self) -> LocalizedText {
        catalog_text(self.description)
    }

    pub fn localized_type_label(&self) -> LocalizedText {
        msg!("app-catalog-builtin-type").into()
    }

    pub fn available_on_platform(&self, platform: PlatformKind) -> bool {
        self.platforms.contains(&platform)
    }
}

pub const COMMAND_LINE_ID: &str = "builtin.command-line";
pub const EDITOR_ID: &str = "builtin.editor";
pub const SCRIPT_EDITOR_ID: &str = "builtin.script-editor";
