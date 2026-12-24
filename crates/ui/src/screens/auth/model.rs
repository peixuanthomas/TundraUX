use std::collections::BTreeMap;
use tundra_sdk::wizard::{ActionKind, Event, FieldKind, Id, Page, Preview};

pub use tundra_sdk::wizard::{
    Graphics as SetupIconSupport, SetupLanguageOption, SetupTimezoneOption,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WizardInput {
    Focus(Id),
    Event(Event),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WizardInteraction {
    pub focused: Option<Id>,
    pub page_offset: u16,
    pub list_offsets: BTreeMap<Id, usize>,
    pub pointer_scrolled: bool,
}

impl WizardInteraction {
    pub fn begin_step(&mut self, page: &Page) {
        self.page_offset = 0;
        self.pointer_scrolled = false;
        self.focused = page
            .fields
            .iter()
            .find(|field| field.enabled())
            .map(|field| field.id)
            .or_else(|| {
                page.actions
                    .iter()
                    .find(|action| action.kind == ActionKind::Primary && action.enabled)
                    .map(|action| action.id)
            });
    }

    pub fn list_offset(&self, field: Id) -> usize {
        self.list_offsets.get(&field).copied().unwrap_or(0)
    }

    pub fn scroll_to(&mut self, field: Option<Id>, offset: usize) {
        self.pointer_scrolled = true;
        if let Some(field) = field {
            self.list_offsets.insert(field, offset);
        } else {
            self.page_offset = offset.min(usize::from(u16::MAX)) as u16;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetupViewModel {
    pub page: Page,
    pub interaction: WizardInteraction,
    pub launch_note: Option<String>,
    pub error: Option<String>,
    pub preview_theme: Option<crate::TundraTheme>,
    pub local_time: String,
    pub icon_assets: Option<crate::RuntimeAsciiAssets>,
}

impl SetupViewModel {
    pub fn new(page: Page) -> Self {
        let mut interaction = WizardInteraction::default();
        interaction.begin_step(&page);
        Self {
            page,
            interaction,
            launch_note: None,
            error: None,
            preview_theme: None,
            local_time: String::new(),
            icon_assets: None,
        }
    }

    pub fn focus_order(&self) -> impl Iterator<Item = Id> + '_ {
        self.page
            .steps
            .iter()
            .filter(|step| step.id != self.page.step)
            .filter_map(|step| step.review.as_ref())
            .filter(|action| action.enabled)
            .map(|action| action.id)
            .chain(
                self.page
                    .fields
                    .iter()
                    .filter(|field| field.enabled())
                    .map(|field| field.id),
            )
            .chain(
                self.page
                    .actions
                    .iter()
                    .filter(|action| action.enabled)
                    .map(|action| action.id),
            )
    }

    pub fn move_focus(&self, delta: isize) -> Option<Id> {
        let order: Vec<_> = self.focus_order().collect();
        if order.is_empty() {
            return None;
        }
        let index = order
            .iter()
            .position(|id| Some(*id) == self.interaction.focused)
            .map_or(if delta < 0 { order.len() - 1 } else { 0 }, |index| {
                (index as isize + delta).rem_euclid(order.len() as isize) as usize
            });
        Some(order[index])
    }

    pub fn keyboard_action(
        &self,
        command: &str,
        key: tundra_sdk::help::Key,
        pressing: bool,
        layout: &super::SetupLayout,
    ) -> Option<WizardInput> {
        use tundra_sdk::help::Key;
        let direction = if matches!(
            key,
            Key::BackTab | Key::Left | Key::Up | Key::PageUp | Key::Home
        ) {
            -1
        } else {
            1
        };
        let field = self.interaction.focused.and_then(|id| self.page.field(id));
        let list = field.filter(|field| field.kind == FieldKind::List);
        let event = match command {
            "focus" => return self.move_focus(direction).map(WizardInput::Focus),
            "choice" => self.change_choice(direction),
            "list"
                if field.is_some_and(|field| {
                    matches!(
                        field.kind,
                        FieldKind::List | FieldKind::Choices { cycle: false, .. }
                    )
                }) =>
            {
                self.change_choice(direction)
            }
            "list" => return self.move_focus(direction).map(WizardInput::Focus),
            "page" => {
                let field = list?;
                let rows = layout
                    .field_layout(field.id)
                    .map_or(1, |field| field.visible_rows.max(1));
                self.change_choice(direction * rows as isize)
            }
            "ends" if list.is_some() => self.change_choice(if direction < 0 {
                isize::MIN
            } else {
                isize::MAX
            }),
            "activate" if pressing => self.activate_focus(false),
            "enter" if pressing => self.activate_focus(true),
            _ if pressing => self.command(command),
            _ => None,
        }?;
        Some(WizardInput::Event(event))
    }

    pub fn command(&self, name: &str) -> Option<Event> {
        let action = self.page.command(name).filter(|action| action.enabled)?;
        Some(Event::Invoke(action.id))
    }

    pub fn activate_focus(&self, enter: bool) -> Option<Event> {
        let focused = self.interaction.focused?;
        if let Some(action) = self.page.action(focused).filter(|action| action.enabled) {
            return Some(Event::Invoke(action.id));
        }
        if enter {
            let action = self
                .page
                .actions
                .iter()
                .find(|action| action.kind == ActionKind::Primary && action.enabled)?;
            Some(Event::Invoke(action.id))
        } else {
            let field = self.page.field(focused)?;
            if matches!(field.kind, FieldKind::Choices { cycle: true, .. }) {
                self.change_choice(1)
            } else {
                None
            }
        }
    }

    pub fn change_choice(&self, delta: isize) -> Option<Event> {
        let field = self.page.field(self.interaction.focused?)?;
        let selected = field.selected_index().unwrap_or(0);
        let choices: Vec<_> = field
            .choices
            .iter()
            .enumerate()
            .filter(|(_, choice)| choice.enabled)
            .collect();
        if choices.is_empty() {
            return None;
        }
        let base = choices.iter().position(|(index, _)| *index == selected);
        let wrap = matches!(
            field.kind,
            FieldKind::Choices {
                arrows_wrap: true,
                ..
            }
        );
        let next = if let Some(base) = base {
            if wrap {
                (base as isize + delta).rem_euclid(choices.len() as isize) as usize
            } else {
                base.saturating_add_signed(delta).min(choices.len() - 1)
            }
        } else {
            let (index, _) = if delta < 0 {
                choices
                    .iter()
                    .rev()
                    .find(|(index, _)| *index < selected)
                    .unwrap_or(&choices[0])
            } else {
                choices
                    .iter()
                    .find(|(index, _)| *index > selected)
                    .unwrap_or(&choices[choices.len() - 1])
            };
            choices
                .iter()
                .position(|(candidate, _)| candidate == index)?
        };
        (choices[next].0 != selected).then(|| Event::Choose {
            field: field.id,
            value: choices[next].1.value.clone(),
        })
    }

    pub fn native_icon_previews_enabled(&self) -> bool {
        matches!(self.page.preview, Preview::Icons { images: true, .. })
            && self
                .icon_assets
                .as_ref()
                .is_some_and(|assets| assets.theme_id() == crate::DEFAULT_THEME_ID)
    }

    pub(super) fn scheme(&self) -> &'static ascii_assets::ColorScheme {
        let schemes = ascii_assets::color_schemes();
        self.page
            .appearance
            .as_ref()
            .and_then(|appearance| {
                schemes
                    .iter()
                    .find(|scheme| Some(&scheme.id) == appearance.scheme.as_ref())
            })
            .unwrap_or(&schemes[0])
    }
}
