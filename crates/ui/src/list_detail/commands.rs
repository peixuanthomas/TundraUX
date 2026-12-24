use std::collections::BTreeSet;

use tundra_sdk::{Command, ListDetail, Role, Shortcut};

use crate::components::{
    Button, ButtonEmphasis, ComponentTone, ContextMenuItem, PageAction, terminal_width,
};
use crate::{Key, KeyModifiers, KeyStroke};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CommandId {
    Category(String),
    Action(String),
    Details,
    Back,
    Select,
    More,
}

impl CommandId {
    pub(super) fn control_id(&self, page: &str) -> String {
        match self {
            Self::Category(id) => format!("{page}.category.{id}"),
            Self::Action(id) => format!("{page}.action.{id}"),
            Self::Details => format!("{page}.details.open"),
            Self::Back => format!("{page}.details.back"),
            Self::Select => format!("{page}.selection"),
            Self::More => format!("{page}.more"),
        }
    }
}

pub(super) struct ListCommand {
    pub(super) id: CommandId,
    pub(super) label: String,
    pub(super) shortcut: Option<KeyStroke>,
    pub(super) role: Role,
    pub(super) disabled: Option<String>,
}

impl ListCommand {
    fn local(id: CommandId, label: String, shortcut: Option<KeyStroke>) -> Self {
        Self {
            id,
            label,
            shortcut,
            role: Role::Normal,
            disabled: None,
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.disabled.is_none()
    }

    pub(super) fn action(&self, page: &str) -> PageAction {
        let action =
            PageAction::new(self.id.control_id(page), &self.label).disabled(!self.enabled());
        match self.role {
            Role::Normal => action,
            Role::Primary => action.primary(),
            Role::Danger => action.danger(),
        }
    }

    pub(super) fn button(&self, page: &str) -> Button {
        let mut button = Button::new(self.id.control_id(page), &self.label)
            .with_bracketed_label(false)
            .with_emphasis(match self.role {
                Role::Normal => ButtonEmphasis::Normal,
                Role::Primary => ButtonEmphasis::Primary,
                Role::Danger => ButtonEmphasis::Danger,
            });
        button.set_disabled(!self.enabled());
        button
    }

    fn description(&self) -> String {
        match &self.disabled {
            Some(reason) => i18n::tr!("sdk-ui-inline-join", left = &self.label, right = reason),
            None => self.label.clone(),
        }
    }

    pub(super) fn width(&self) -> usize {
        self.label
            .lines()
            .map(terminal_width)
            .max()
            .unwrap_or(0)
            .saturating_add(2)
    }
}

pub(super) struct Commands {
    pub(super) categories: Vec<ListCommand>,
    pub(super) refresh: Option<ListCommand>,
    pub(super) actions: Vec<ListCommand>,
    pub(super) details: ListCommand,
    pub(super) back: ListCommand,
    pub(super) select: Option<ListCommand>,
    pub(super) more: ListCommand,
}

impl Commands {
    pub(super) fn new(page: &ListDetail<'_>) -> Self {
        let mut details = ListCommand::local(
            CommandId::Details,
            i18n::tr!("sdk-ui-open-details"),
            Some(KeyStroke::plain(Key::F(4))),
        );
        if page.selection.current.is_none() {
            details.disabled = Some(i18n::tr!("sdk-ui-empty"));
        }
        let back = ListCommand::local(
            CommandId::Back,
            i18n::tr!("sdk-ui-back"),
            Some(KeyStroke::plain(Key::Escape)),
        );
        let select = page.multi.then(|| {
            let mut command = ListCommand::local(
                CommandId::Select,
                i18n::tr!(if page.selection.mode {
                    "sdk-ui-finish-selection"
                } else {
                    "sdk-ui-select"
                }),
                None,
            );
            if page.rows.is_empty() && !page.selection.mode {
                command.disabled = Some(i18n::tr!("sdk-ui-empty"));
            }
            command
        });
        let more = ListCommand::local(
            CommandId::More,
            i18n::tr!("sdk-ui-more"),
            Some(KeyStroke::new(Key::F(10), KeyModifiers::SHIFT)),
        );
        let mut bound = BTreeSet::from([KeyStroke::plain(Key::F(1)), KeyStroke::plain(Key::F(4))]);
        let mut resolve = |source: &Command, category| {
            let shortcut = source
                .shortcut
                .map(|key| match key {
                    Shortcut::Function(number) => Key::F(number),
                    Shortcut::Letter(letter) => Key::Char(letter.to_ascii_lowercase()),
                })
                .map(KeyStroke::plain)
                .filter(|key| bound.insert(key.clone()));
            ListCommand {
                id: if category {
                    CommandId::Category(source.id.clone())
                } else {
                    CommandId::Action(source.id.clone())
                },
                label: source.label.render_current(),
                shortcut,
                role: source.role,
                disabled: source.disabled.as_ref().map(|text| text.render_current()),
            }
        };
        let categories = page
            .categories
            .iter()
            .map(|item| resolve(item, true))
            .collect();
        let refresh = page.refresh.as_ref().map(|item| resolve(item, false));
        let actions = page
            .actions
            .iter()
            .map(|item| resolve(item, false))
            .collect::<Vec<_>>();
        Self {
            categories,
            refresh,
            actions,
            details,
            back,
            select,
            more,
        }
    }

    pub(super) fn all(&self) -> impl Iterator<Item = &ListCommand> {
        self.categories
            .iter()
            .chain(&self.refresh)
            .chain(&self.actions)
            .chain([&self.details, &self.back, &self.more])
            .chain(&self.select)
    }

    pub(super) fn footer(&self, width: u16, full_details: bool) -> Vec<&ListCommand> {
        if full_details {
            return vec![&self.back];
        }
        let normal = self
            .actions
            .iter()
            .filter(|command| command.role == Role::Normal)
            .collect::<Vec<_>>();
        let prominent = self
            .actions
            .iter()
            .filter(|command| command.role == Role::Danger)
            .chain(
                self.actions
                    .iter()
                    .filter(|command| command.role == Role::Primary),
            )
            .collect::<Vec<_>>();
        let mut leading = self
            .select
            .iter()
            .chain([&self.details])
            .collect::<Vec<_>>();
        let mandatory_width = leading
            .iter()
            .chain(&prominent)
            .map(|command| command.width() + 1)
            .sum::<usize>();
        let needed = mandatory_width
            + normal
                .iter()
                .map(|command| command.width() + 1)
                .sum::<usize>();
        let available = usize::from(width) + 1;
        if needed <= available || normal.is_empty() {
            leading.extend(normal);
        } else {
            let mut spare = available.saturating_sub(mandatory_width + self.more.width() + 1);
            for command in normal {
                let width = command.width() + 1;
                if width <= spare {
                    leading.push(command);
                    spare -= width;
                }
            }
            leading.push(&self.more);
        }
        leading.extend(prominent);
        // The action bar fills each row from right to left.
        leading.reverse();
        leading
    }

    pub(super) fn menu_items(&self, page: &str, full_details: bool) -> Vec<ContextMenuItem> {
        self.actions
            .iter()
            .chain([if full_details {
                &self.back
            } else {
                &self.details
            }])
            .chain(&self.select)
            .chain(&self.refresh)
            .map(|command| {
                ContextMenuItem::new(command.id.control_id(page), command.description())
                    .disabled(!command.enabled())
                    .tone(match command.role {
                        Role::Danger => ComponentTone::Danger,
                        Role::Primary => ComponentTone::Accent,
                        Role::Normal => ComponentTone::Default,
                    })
            })
            .collect()
    }

    pub(super) fn help_text(&self, multi: bool) -> String {
        use tundra_sdk::management::ListCommand::{ReverseSort, SortColumn};
        let mut lines = vec![
            help_line("Tab / Shift+Tab", i18n::tr!("sdk-ui-help-focus")),
            help_line("↑ / ↓", i18n::tr!("sdk-ui-help-move")),
            help_line("/", i18n::tr!("sdk-ui-help-search")),
            help_line(&SortColumn.keys(), i18n::tr!("sdk-ui-help-sort")),
            help_line(&ReverseSort.keys(), i18n::tr!("sdk-ui-help-reverse")),
        ];
        if multi {
            let toggle = i18n::tr!("sdk-ui-help-toggle");
            lines.extend([
                help_line("Shift+Enter", toggle.clone()),
                help_line(&i18n::tr!("sdk-ui-help-modifier-click"), toggle),
                help_line(
                    &i18n::tr!("sdk-ui-help-shift-click"),
                    i18n::tr!("sdk-ui-help-range"),
                ),
            ]);
        }
        lines.extend(self.all().map(|command| {
            let label = command.description();
            let Some(shortcut) = &command.shortcut else {
                return label;
            };
            let keys = if command.id == CommandId::Details {
                format!("Enter / {}", shortcut.label())
            } else {
                shortcut.label()
            };
            help_line(&keys, label)
        }));
        lines.join("\n")
    }
}

fn help_line(keys: &str, label: String) -> String {
    i18n::tr!("sdk-ui-help-entry", keys = keys, label = label)
}
