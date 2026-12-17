use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};

use crate::components::{
    Button, ComponentTone, DataTable, DialogLayout, FormLayout, PageAction, PageActionBar,
    PageActionStatus, Scrollbar, ScrollbarOrientation, Surface, terminal_width,
    truncate_to_terminal_width,
};
use crate::{AssetError, RenderContext, RuntimeAsciiAssets};

mod edit;
pub use edit::*;

const GRID_TILE_MIN_WIDTH: u16 = 20;
const GRID_TILE_HEIGHT: u16 = 7;
const GRID_TILE_GAP: u16 = 1;
fn empty_message() -> String {
    i18n::tr!("app-launcher-empty")
}

pub use app::launcher::{LauncherItemStatus, LauncherViewMode};

/// Describes where the Launcher entry originates. Built-in entries are supplied by
/// Tundra itself and are deliberately not written to the user Launcher store.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LauncherItemSource {
    #[default]
    External,
    BuiltIn,
}

/// Operations that the current Launcher entry permits.
///
/// Keeping these on the view model makes the UI independent of the persistence
/// rules for an entry. In particular, built-in applications can be shown beside
/// external ones without accidentally exposing destructive management actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LauncherItemCapabilities {
    pub removable: bool,
    pub reorderable: bool,
    pub configurable: bool,
}

impl LauncherItemCapabilities {
    pub const EXTERNAL: Self = Self {
        removable: true,
        reorderable: true,
        configurable: false,
    };

    pub const BUILT_IN: Self = Self {
        removable: false,
        reorderable: false,
        configurable: false,
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherItemViewModel {
    pub custom_icon: Option<String>,
    pub ico_path: Option<std::path::PathBuf>,
    pub id: String,
    pub name: String,
    pub path: String,
    pub type_label: String,
    pub status: LauncherItemStatus,
    pub source: LauncherItemSource,
    pub capabilities: LauncherItemCapabilities,
    pub selected: bool,
}

impl LauncherItemViewModel {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl Into<String>,
        type_label: impl Into<String>,
        status: LauncherItemStatus,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            path: path.into(),
            type_label: type_label.into(),
            status,
            custom_icon: None,
            ico_path: None,
            source: LauncherItemSource::External,
            capabilities: LauncherItemCapabilities::EXTERNAL,
            selected: false,
        }
    }

    /// A non-persisted, fixed Launcher entry supplied by Tundra itself.
    pub fn built_in(descriptor: app::BuiltInApplicationDescriptor) -> Self {
        Self {
            id: descriptor.id.to_string(),
            name: descriptor.localized_name().render_current(),
            path: descriptor.localized_description().render_current(),
            type_label: descriptor.localized_type_label().render_current(),
            status: LauncherItemStatus::Ready,
            custom_icon: None,
            ico_path: None,
            source: LauncherItemSource::BuiltIn,
            capabilities: LauncherItemCapabilities::BUILT_IN,
            selected: false,
        }
    }

    pub fn is_builtin(&self) -> bool {
        self.source == LauncherItemSource::BuiltIn
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherToolbarAction {
    Organize,
    Add,
    Open,
    Remove,
    Refresh,
    ToggleView,
    RunSettings,
}

impl LauncherToolbarAction {
    pub fn label(self) -> String {
        match self {
            Self::Organize => i18n::tr!("app-launcher-organize"),
            Self::Add => i18n::tr!("app-launcher-add"),
            Self::Open => i18n::tr!("app-launcher-open"),
            Self::Remove => i18n::tr!("app-launcher-remove"),
            Self::Refresh => i18n::tr!("app-launcher-refresh"),
            Self::ToggleView => i18n::tr!("app-launcher-view"),
            Self::RunSettings => i18n::tr!("app-launcher-run-settings"),
        }
    }

    pub const fn shortcut(self) -> &'static str {
        match self {
            Self::Organize => "F2",
            Self::Add => "Ins",
            Self::Open => "Enter",
            Self::Remove => "Del",
            Self::Refresh => "R/F5",
            Self::ToggleView => "V",
            Self::RunSettings => "F4",
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Organize => i18n::tr!("app-launcher-organize"),
            Self::Add => i18n::tr!("app-launcher-add"),
            Self::Open => i18n::tr!("app-launcher-open-description"),
            Self::Remove => i18n::tr!("app-launcher-remove-description"),
            Self::Refresh => i18n::tr!("app-launcher-refresh-description"),
            Self::ToggleView => i18n::tr!("app-launcher-view-description"),
            Self::RunSettings => i18n::tr!("app-launcher-run-settings-description"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherToolbarButtonViewModel {
    pub action: LauncherToolbarAction,
    pub label: String,
    pub description: String,
    pub enabled: bool,
}

impl LauncherToolbarButtonViewModel {
    pub fn new(action: LauncherToolbarAction, enabled: bool) -> Self {
        Self {
            action,
            label: action.label().to_string(),
            description: action.description(),
            enabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherConfirmationKind {
    Launch,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherConfirmationViewModel {
    pub kind: LauncherConfirmationKind,
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub cancel_label: String,
    pub confirm_selected: bool,
}

pub use crate::components::{
    GridDropSide as LauncherDropSide, GridDropTarget as LauncherDropTarget,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherViewModel {
    pub search: crate::components::TextInput,
    pub organizing: bool,
    pub items: Vec<LauncherItemViewModel>,
    pub sort: Option<crate::TableSort>,
    pub selected_index: Option<usize>,
    pub view_mode: LauncherViewMode,
    pub viewport_offset: usize,
    pub toolbar: Vec<LauncherToolbarButtonViewModel>,
    pub confirmation: Option<LauncherConfirmationViewModel>,
    pub run_settings: Option<crate::ManagementForm>,
    pub context_menu: Option<LauncherContextMenu>,
    pub entry_editor: Option<LauncherEntryEditor>,
    pub drop_target: Option<LauncherDropTarget>,
    ascii_assets: RuntimeAsciiAssets,
}

impl LauncherViewModel {
    pub fn from_grid(
        page: tundra_sdk::grid::Page<'_>,
        view_mode: LauncherViewMode,
        ascii_assets: RuntimeAsciiAssets,
    ) -> Self {
        use tundra_sdk::grid::Action;
        let selected_index = page
            .items
            .iter()
            .position(|item| Some(item.id.as_str()) == page.selected);
        let items = page
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| LauncherItemViewModel {
                id: item.id.clone(),
                name: item.name.clone(),
                path: item.description.clone(),
                type_label: item.category.clone(),
                status: item.status,
                custom_icon: item.custom_icon.clone(),
                ico_path: item.icon_path.as_ref().map(Into::into),
                source: if item.builtin {
                    LauncherItemSource::BuiltIn
                } else {
                    LauncherItemSource::External
                },
                capabilities: LauncherItemCapabilities {
                    configurable: item.actions.configure,
                    removable: item.actions.remove,
                    reorderable: page.reorderable,
                },
                selected: selected_index == Some(index),
            })
            .collect();
        let toolbar = page
            .toolbar
            .into_iter()
            .map(|(action, enabled)| {
                let mut button = LauncherToolbarButtonViewModel::new(
                    match action {
                        Action::Open => LauncherToolbarAction::Open,
                        Action::Add => LauncherToolbarAction::Add,
                        Action::Refresh => LauncherToolbarAction::Refresh,
                        Action::Remove => LauncherToolbarAction::Remove,
                        Action::ToggleView => LauncherToolbarAction::ToggleView,
                        Action::Organize => LauncherToolbarAction::Organize,
                        Action::RunSettings => LauncherToolbarAction::RunSettings,
                    },
                    enabled,
                );
                if action == Action::Organize && page.organizing {
                    button.label = i18n::tr!("app-launcher-organize-done");
                }
                button
            })
            .collect();
        Self {
            search: crate::components::TextInput::new("launcher.search")
                .with_horizontal_scroll(true),
            items,
            selected_index,
            view_mode,
            toolbar,
            ascii_assets,
            organizing: page.organizing,
            viewport_offset: 0,
            sort: None,
            confirmation: None,
            run_settings: None,
            context_menu: None,
            entry_editor: None,
            drop_target: None,
        }
    }

    pub fn new(
        items: Vec<LauncherItemViewModel>,
        selected_index: Option<usize>,
        view_mode: LauncherViewMode,
        can_manage: bool,
    ) -> Self {
        Self::try_new(items, selected_index, view_mode, can_manage)
            .expect("default ASCII Launcher assets must load")
    }

    pub fn try_new(
        items: Vec<LauncherItemViewModel>,
        selected_index: Option<usize>,
        view_mode: LauncherViewMode,
        can_manage: bool,
    ) -> Result<Self, AssetError> {
        let ascii_assets = RuntimeAsciiAssets::load_default()?;
        Ok(Self::with_ascii_assets(
            items,
            selected_index,
            view_mode,
            can_manage,
            ascii_assets,
        ))
    }

    pub fn with_ascii_assets(
        items: Vec<LauncherItemViewModel>,
        selected_index: Option<usize>,
        view_mode: LauncherViewMode,
        can_manage: bool,
        ascii_assets: RuntimeAsciiAssets,
    ) -> Self {
        let selected_index = selected_index
            .filter(|index| *index < items.len())
            .or_else(|| (!items.is_empty()).then_some(0));
        let selected_item = selected_index.and_then(|index| items.get(index));
        let can_open = selected_item.is_some_and(|item| {
            matches!(
                item.status,
                LauncherItemStatus::Ready
                    | LauncherItemStatus::Changed
                    | LauncherItemStatus::NeedsApproval
            )
        });
        let mut toolbar = vec![LauncherToolbarButtonViewModel::new(
            LauncherToolbarAction::Open,
            can_open,
        )];
        toolbar.push(LauncherToolbarButtonViewModel::new(
            LauncherToolbarAction::Refresh,
            true,
        ));
        toolbar.push(LauncherToolbarButtonViewModel::new(
            LauncherToolbarAction::ToggleView,
            true,
        ));
        toolbar.push(LauncherToolbarButtonViewModel::new(
            LauncherToolbarAction::RunSettings,
            can_manage && selected_item.is_some_and(|item| item.capabilities.configurable),
        ));

        if can_manage {
            toolbar.push(LauncherToolbarButtonViewModel::new(
                LauncherToolbarAction::Organize,
                true,
            ));
        }
        Self {
            search: crate::components::TextInput::new("launcher.search")
                .with_horizontal_scroll(true),
            items,
            selected_index,
            view_mode,
            viewport_offset: 0,
            organizing: false,
            sort: None,
            toolbar,
            confirmation: None,
            run_settings: None,
            context_menu: None,
            entry_editor: None,
            drop_target: None,
            ascii_assets,
        }
    }

    pub fn set_organizing(&mut self, organizing: bool, can_manage: bool) {
        self.organizing = organizing;
        self.toolbar.retain(|button| {
            !matches!(
                button.action,
                LauncherToolbarAction::Remove | LauncherToolbarAction::Organize
            )
        });
        if organizing {
            self.toolbar
                .retain(|button| button.action == LauncherToolbarAction::Refresh);
            self.toolbar.push(LauncherToolbarButtonViewModel::new(
                LauncherToolbarAction::Add,
                can_manage,
            ));
            self.toolbar.push(LauncherToolbarButtonViewModel::new(
                LauncherToolbarAction::Remove,
                can_manage
                    && self
                        .selected_item()
                        .is_some_and(|item| item.capabilities.removable),
            ));
        }
        if can_manage {
            let mut button =
                LauncherToolbarButtonViewModel::new(LauncherToolbarAction::Organize, true);
            if organizing {
                button.label = i18n::tr!("app-launcher-organize-done");
            }
            self.toolbar.push(button);
        }
    }

    pub fn selected_item(&self) -> Option<&LauncherItemViewModel> {
        self.selected_index.and_then(|index| self.items.get(index))
    }

    pub fn default_app_icon(&self) -> Option<&crate::AppIcon> {
        self.ascii_assets.app_icon("default")
    }

    pub fn item_icon(&self, item: &LauncherItemViewModel) -> Option<&crate::AppIcon> {
        if item.is_builtin() {
            self.ascii_assets
                .app_icon(&item.id)
                .or_else(|| self.default_app_icon())
        } else {
            self.default_app_icon()
        }
    }

    pub fn item_graphic_path(&self, item: &LauncherItemViewModel) -> Option<std::path::PathBuf> {
        if item.is_builtin() {
            self.ascii_assets.app_icon_image_path(&item.id)
        } else {
            item.ico_path.clone()
        }
    }

    pub fn item_graphic_bytes(&self, item: &LauncherItemViewModel) -> Option<&[u8]> {
        if item.is_builtin() {
            self.ascii_assets.app_icon_image_bytes(&item.id)
        } else {
            None
        }
    }
}

pub trait LauncherIconRenderer {
    /// Returns true when a native image was rendered for `item_id`.
    fn render_icon(&self, item_id: &str, frame: &mut Frame<'_>, area: Rect) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherHitTarget {
    Search,
    Toolbar(LauncherToolbarAction),
    Item(usize),
    Scrollbar,
    Confirm,
    Cancel,
    OverlaySurface,
    EmptyContent,
    EmptyOpenExplorer,
    SettingsField(usize),
    SettingsSave,
    SettingsCancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LauncherToolbarButtonLayout {
    pub action: LauncherToolbarAction,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LauncherItemLayout {
    pub index: usize,
    pub area: Rect,
    pub icon_area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LauncherConfirmationLayout {
    pub area: Rect,
    pub message: Rect,
    pub confirm: Rect,
    pub cancel: Rect,
    chrome: DialogLayout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherRunSettingsLayout {
    pub area: Rect,
    pub layout: FormLayout,
}

impl std::ops::Deref for LauncherRunSettingsLayout {
    type Target = FormLayout;

    fn deref(&self) -> &Self::Target {
        &self.layout
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherLayout {
    pub search: Rect,
    pub panel: Rect,
    pub toolbar: Rect,
    pub content: Rect,
    pub footer: Rect,
    pub toolbar_buttons: Vec<LauncherToolbarButtonLayout>,
    pub action_bar: crate::components::PageActionBarLayout,
    pub items: Vec<LauncherItemLayout>,
    pub visible_start: usize,
    pub visible_capacity: usize,
    pub columns: usize,
    pub scroll_content_len: usize,
    pub scrollbar: Option<Rect>,
    pub drop_indicator: Option<Rect>,
    pub confirmation: Option<LauncherConfirmationLayout>,
    pub run_settings: Option<LauncherRunSettingsLayout>,
    pub entry_editor: Option<LauncherEntryEditorLayout>,
    pub context_menu: Option<(Rect, Vec<Rect>)>,
    pub sort_headers: Vec<(usize, Rect)>,
    details: Rect,
    detail_widths: [u16; 4],
}

impl LauncherLayout {
    pub fn entry_overlay_area(&self) -> Option<Rect> {
        self.entry_editor
            .as_ref()
            .map(|editor| editor.area)
            .or_else(|| self.context_menu.as_ref().map(|(area, _)| *area))
    }

    pub fn overlay_area(&self) -> Option<Rect> {
        self.entry_overlay_area()
            .or_else(|| self.run_settings.as_ref().map(|form| form.area))
            .or_else(|| self.confirmation.map(|dialog| dialog.area))
    }

    pub fn hit_test(&self, x: u16, y: u16) -> Option<LauncherHitTarget> {
        if let Some(settings) = &self.run_settings {
            if contains(settings.submit, x, y) {
                return Some(LauncherHitTarget::SettingsSave);
            }
            if contains(settings.cancel, x, y) {
                return Some(LauncherHitTarget::SettingsCancel);
            }
            if let Some((index, _)) = settings
                .fields
                .iter()
                .find(|(_, area)| contains(*area, x, y))
            {
                return Some(LauncherHitTarget::SettingsField(*index));
            }
            return contains(settings.area, x, y).then_some(LauncherHitTarget::OverlaySurface);
        }
        if let Some(confirmation) = self.confirmation {
            if contains(confirmation.confirm, x, y) {
                return Some(LauncherHitTarget::Confirm);
            }
            if contains(confirmation.cancel, x, y) {
                return Some(LauncherHitTarget::Cancel);
            }
            return contains(confirmation.area, x, y).then_some(LauncherHitTarget::OverlaySurface);
        }
        if contains(self.search, x, y) {
            return Some(LauncherHitTarget::Search);
        }
        if self
            .action_bar
            .actions
            .iter()
            .any(|action| action.id.as_str() == "empty.explorer" && contains(action.area, x, y))
        {
            return Some(LauncherHitTarget::EmptyOpenExplorer);
        }
        if let Some(button) = self
            .toolbar_buttons
            .iter()
            .find(|button| contains(button.area, x, y))
        {
            return Some(LauncherHitTarget::Toolbar(button.action));
        }
        if self
            .scrollbar
            .is_some_and(|area| ScrollbarOrientation::VerticalRight.hit_test(area, (x, y)))
        {
            return Some(LauncherHitTarget::Scrollbar);
        }
        if let Some(item) = self.items.iter().find(|item| contains(item.area, x, y)) {
            return Some(LauncherHitTarget::Item(item.index));
        }
        contains(self.content, x, y).then_some(LauncherHitTarget::EmptyContent)
    }

    pub fn large_icon_drop_target(&self, x: u16, y: u16) -> Option<LauncherDropTarget> {
        crate::components::grid_drop_target(
            self.content,
            self.items.iter().map(|item| (item.index, item.area)),
            self.scrollbar,
            (x, y),
        )
    }
}

pub fn launcher_layout(main: Rect, model: &LauncherViewModel) -> LauncherLayout {
    let panel = main;
    let side = u16::from(main.width >= 96) * 2;
    let inner = Rect::new(
        panel.x + side,
        panel.y,
        panel.width.saturating_sub(side * 2),
        panel.height,
    );
    let bar = launcher_action_bar(model);
    let bar_height = bar.height(inner.width).min(inner.height.saturating_sub(1));
    let footer = Rect::new(
        inner.x,
        inner.bottom().saturating_sub(bar_height),
        inner.width,
        bar_height,
    );
    let action_bar = bar.layout(footer);
    let toolbar = footer;
    let refresh = model
        .toolbar
        .iter()
        .find(|button| button.action == LauncherToolbarAction::Refresh);
    let refresh_width = refresh
        .map(|button| {
            terminal_width(&format!("{} {}", button.action.shortcut(), button.label)) as u16 + 2
        })
        .unwrap_or(0)
        .min(inner.width / 2);
    let controls_height = u16::from(inner.y < footer.y);
    let search = Rect::new(
        inner.x,
        inner.y,
        inner
            .width
            .saturating_sub(refresh_width + u16::from(refresh_width > 0) * 2),
        controls_height,
    );
    let content_y = search
        .bottom()
        .saturating_add(u16::from(search.bottom().saturating_add(1) < footer.y));
    let content = Rect::new(
        inner.x,
        content_y,
        inner.width,
        footer.y.saturating_sub(content_y),
    );
    let mut toolbar_buttons = action_bar
        .actions
        .iter()
        .filter_map(|action| {
            model
                .toolbar
                .iter()
                .find(|button| action.id.as_str() == format!("toolbar.{:?}", button.action))
                .map(|button| LauncherToolbarButtonLayout {
                    action: button.action,
                    area: action.area,
                })
        })
        .collect::<Vec<_>>();
    if let Some(refresh) = refresh {
        toolbar_buttons.push(LauncherToolbarButtonLayout {
            action: refresh.action,
            area: Rect::new(
                inner.right().saturating_sub(refresh_width),
                inner.y,
                refresh_width,
                controls_height,
            ),
        });
    }
    let (items, visible_start, visible_capacity, scrollbar) = match model.view_mode {
        LauncherViewMode::LargeIcons => launcher_grid_layout(content, model),
        LauncherViewMode::Details => launcher_details_layout(content, model),
    };
    let columns = match model.view_mode {
        LauncherViewMode::LargeIcons => usize::from(
            (content
                .width
                .saturating_sub(u16::from(scrollbar.is_some()) * 2)
                / GRID_TILE_MIN_WIDTH)
                .max(1),
        ),
        LauncherViewMode::Details => 1,
    };
    let scroll_content_len = model.items.len().div_ceil(columns).saturating_mul(columns);
    let confirmation = model
        .confirmation
        .as_ref()
        .map(|confirmation| launcher_confirmation_layout(main, confirmation));
    let run_settings = model.run_settings.as_ref().map(|form| {
        let layout = form.layout(main);
        LauncherRunSettingsLayout {
            area: layout.form,
            layout,
        }
    });
    let entry_editor = model
        .entry_editor
        .as_ref()
        .map(|editor| launcher_entry_editor_layout(main, editor));
    let context_menu = model
        .context_menu
        .as_ref()
        .map(|menu| launcher_context_menu_layout(main, menu));
    let details = Rect {
        width: content
            .width
            .saturating_sub(u16::from(scrollbar.is_some()) * 2),
        ..content
    };
    let detail_widths = detail_widths(details.width);
    let sort_headers = if model.view_mode == LauncherViewMode::Details
        && confirmation.is_none()
        && run_settings.is_none()
        && context_menu.is_none()
        && entry_editor.is_none()
    {
        crate::table_header_areas(details, &detail_widths)
    } else {
        Vec::new()
    };
    let drop_indicator = if model.view_mode == LauncherViewMode::LargeIcons {
        model.drop_target.and_then(|target| {
            items
                .iter()
                .find(|item| item.index == target.item_index)
                .map(|item| target.indicator(item.area))
        })
    } else {
        None
    };
    LauncherLayout {
        search,
        panel,
        toolbar,
        content,
        footer,
        toolbar_buttons,
        action_bar,
        items,
        visible_start,
        visible_capacity,
        columns,
        scroll_content_len,
        scrollbar,
        drop_indicator,
        confirmation,
        run_settings,
        entry_editor,
        context_menu,
        sort_headers,
        details,
        detail_widths,
    }
}

fn launcher_action_bar(model: &LauncherViewModel) -> PageActionBar {
    let mut actions = Vec::new();
    if model.items.is_empty() && model.search.value().is_empty() {
        actions.push(
            PageAction::new(
                "empty.explorer",
                i18n::tr!("app-launcher-empty-open-explorer"),
            )
            .primary(),
        );
    }
    for action in [
        LauncherToolbarAction::Open,
        LauncherToolbarAction::ToggleView,
        LauncherToolbarAction::RunSettings,
        LauncherToolbarAction::Remove,
        LauncherToolbarAction::Add,
        LauncherToolbarAction::Organize,
    ] {
        if let Some(button) = model.toolbar.iter().find(|button| button.action == action) {
            let mode_label = (action == LauncherToolbarAction::ToggleView).then(|| {
                i18n::tr!(
                    "app-launcher-view-mode",
                    mode = launcher_view_mode_label(model.view_mode)
                )
            });
            let label = mode_label.as_deref().unwrap_or(&button.label);
            let page = PageAction::new(
                format!("toolbar.{action:?}"),
                format!("{} {label}", action.shortcut()),
            )
            .disabled(!button.enabled);
            actions.push(match action {
                LauncherToolbarAction::Open if !model.items.is_empty() => page.primary(),
                LauncherToolbarAction::Remove => page.danger(),
                _ => page,
            });
        }
    }
    let mut status = vec![PageActionStatus {
        text: if model.organizing {
            i18n::tr!("app-launcher-organizing-count", count = model.items.len())
        } else {
            i18n::tr!("app-launcher-item-count", count = model.items.len())
        },
        tone: ComponentTone::Muted,
    }];
    if let Some(item) = model.selected_item().filter(|item| !item.is_builtin()) {
        status.push(PageActionStatus {
            text: item.path.clone(),
            tone: ComponentTone::Muted,
        });
    }
    PageActionBar::new("launcher")
        .with_status(status)
        .with_actions(actions)
}

fn launcher_grid_layout(
    content: Rect,
    model: &LauncherViewModel,
) -> (Vec<LauncherItemLayout>, usize, usize, Option<Rect>) {
    let mut columns = usize::from((content.width / GRID_TILE_MIN_WIDTH).max(1));
    let rows = usize::from((content.height / GRID_TILE_HEIGHT).max(1));
    let needs_scrollbar =
        model.items.len() > columns.saturating_mul(rows) && content.width > 0 && content.height > 0;
    let grid_width = content.width.saturating_sub(u16::from(needs_scrollbar) * 2);
    if needs_scrollbar {
        columns = usize::from((grid_width / GRID_TILE_MIN_WIDTH).max(1));
    }
    let capacity = columns.saturating_mul(rows).max(1);
    let start = visible_start(
        model.items.len(),
        model.selected_index,
        model.viewport_offset,
        capacity,
        columns,
    );
    let column_width = if columns == 0 {
        grid_width
    } else {
        grid_width / u16::try_from(columns).unwrap_or(u16::MAX).max(1)
    };
    let mut items = Vec::new();
    for (slot, index) in (start..model.items.len()).take(capacity).enumerate() {
        if grid_width == 0 || content.height == 0 {
            break;
        }
        let column = slot % columns;
        let row = slot / columns;
        let x = content.x.saturating_add(
            u16::try_from(column)
                .unwrap_or(u16::MAX)
                .saturating_mul(column_width),
        );
        let y = content.y.saturating_add(
            u16::try_from(row)
                .unwrap_or(u16::MAX)
                .saturating_mul(GRID_TILE_HEIGHT),
        );
        let width = if column + 1 == columns {
            grid_width.saturating_sub(x.saturating_sub(content.x))
        } else {
            column_width
        };
        let area = Rect::new(
            x,
            y,
            width.saturating_sub(if columns > 1 { GRID_TILE_GAP } else { 0 }),
            GRID_TILE_HEIGHT
                .saturating_sub(GRID_TILE_GAP)
                .min(content.bottom().saturating_sub(y)),
        );
        let label_rows = 1 + u16::from(model.items[index].status != LauncherItemStatus::Ready);
        let icon_area = Rect::new(
            area.x,
            area.y,
            area.width,
            area.height.saturating_sub(label_rows).min(4),
        );
        items.push(LauncherItemLayout {
            index,
            area,
            icon_area,
        });
    }
    let scrollbar = needs_scrollbar.then(|| {
        Rect::new(
            content.right().saturating_sub(1),
            content.y,
            1,
            content.height,
        )
    });
    (items, start, capacity, scrollbar)
}

fn launcher_details_layout(
    content: Rect,
    model: &LauncherViewModel,
) -> (Vec<LauncherItemLayout>, usize, usize, Option<Rect>) {
    let rows_area = Rect::new(
        content.x,
        content.y.saturating_add(u16::from(content.height > 0)),
        content.width,
        content.height.saturating_sub(1),
    );
    let capacity = usize::from(rows_area.height).max(1);
    let start = visible_start(
        model.items.len(),
        model.selected_index,
        model.viewport_offset,
        capacity,
        1,
    );
    let needs_scrollbar = model.items.len() > capacity;
    let row_width = rows_area
        .width
        .saturating_sub(u16::from(needs_scrollbar) * 2);
    let items = (start..model.items.len())
        .take(capacity)
        .take(usize::from(rows_area.height))
        .enumerate()
        .map(|(slot, index)| {
            let area = Rect::new(
                rows_area.x,
                rows_area
                    .y
                    .saturating_add(u16::try_from(slot).unwrap_or(u16::MAX)),
                row_width,
                1,
            );
            LauncherItemLayout {
                index,
                area,
                icon_area: Rect::new(area.x, area.y, 3.min(area.width), area.height),
            }
        })
        .collect();
    let scrollbar = needs_scrollbar.then(|| {
        Rect::new(
            rows_area.right().saturating_sub(1),
            rows_area.y,
            1,
            rows_area.height,
        )
    });
    (items, start, capacity, scrollbar)
}

fn visible_start(
    item_count: usize,
    selected_index: Option<usize>,
    requested: usize,
    capacity: usize,
    columns: usize,
) -> usize {
    if item_count == 0 || capacity == 0 {
        return 0;
    }
    let columns = columns.max(1);
    // Count the final partial row so the bottom scrollbar position can reveal
    // the last entry without placing it outside the grid.
    let max_start = item_count
        .div_ceil(columns)
        .saturating_mul(columns)
        .saturating_sub(capacity);
    let mut start = requested.min(max_start);
    start -= start % columns;
    if let Some(selected) = selected_index.filter(|selected| *selected < item_count) {
        if selected < start {
            start = selected - selected % columns;
        } else if selected >= start.saturating_add(capacity) {
            let selected_row = selected / columns;
            let visible_rows = (capacity / columns).max(1);
            start = selected_row
                .saturating_sub(visible_rows.saturating_sub(1))
                .saturating_mul(columns)
                .min(max_start);
            start -= start % columns;
        }
    }
    start
}

fn launcher_confirmation_layout(
    area: Rect,
    confirmation: &LauncherConfirmationViewModel,
) -> LauncherConfirmationLayout {
    let width = area.width.saturating_sub(4).min(72);
    let content_width = DialogLayout::content_width(width);
    let lines = crate::management_wrapped_lines(&confirmation.message, content_width.max(1));
    let height = (lines.len() as u16).saturating_add(7).min(area.height);
    let dialog = Rect::new(
        area.x.saturating_add(area.width.saturating_sub(width) / 2),
        area.y
            .saturating_add(area.height.saturating_sub(height) / 2),
        width,
        height,
    );
    let widths = [
        terminal_width(&format!("Esc {}", confirmation.cancel_label)) as u16 + 2,
        terminal_width(&format!("Y {}", confirmation.confirm_label)) as u16 + 2,
    ];
    let footer_rows =
        1 + u16::from(widths[0].saturating_add(widths[1]).saturating_add(1) > content_width);
    let chrome = DialogLayout::new(dialog, footer_rows, None);
    let actions = crate::right_aligned_actions(chrome.footer, &widths);
    LauncherConfirmationLayout {
        area: dialog,
        message: chrome.body,
        confirm: actions[1],
        cancel: actions[0],
        chrome,
    }
}

pub fn render_launcher_content(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &LauncherViewModel,
    context: &RenderContext,
    icons: Option<&dyn LauncherIconRenderer>,
) {
    let layout = launcher_layout(main, model);
    render_launcher_content_with_layout(frame, main, model, context, icons, &layout);
}

pub fn render_launcher_content_with_layout(
    frame: &mut Frame<'_>,
    _main: Rect,
    model: &LauncherViewModel,
    context: &RenderContext,
    icons: Option<&dyn LauncherIconRenderer>,
    layout: &LauncherLayout,
) {
    let theme = &context.compatibility_theme();
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, layout.panel, context);
    render_launcher_toolbar(frame, layout, model, context);
    let input_theme = DialogLayout::body_theme(context);
    model.search.render_borderless_frame_with_prefix(
        frame,
        layout.search,
        &input_theme,
        &format!("{} ", i18n::tr!("app-launcher-search")),
    );
    match model.view_mode {
        LauncherViewMode::LargeIcons => render_launcher_grid(frame, layout, model, context, icons),
        LauncherViewMode::Details => {
            render_launcher_details(frame, layout, model, context);
            if let Some(icons) = icons {
                for item_layout in &layout.items {
                    if let Some(item) = model.items.get(item_layout.index)
                        && item.ico_path.is_some()
                    {
                        icons.render_icon(&item.id, frame, item_layout.icon_area);
                    }
                }
            }
        }
    }
    if let Some(indicator) = layout.drop_indicator {
        crate::components::render_grid_drop_indicator(frame, indicator, theme);
    }
    launcher_action_bar(model).render_layout(frame, &layout.action_bar, context);
    if let Some(scrollbar) = layout.scrollbar {
        render_launcher_scrollbar(frame, scrollbar, layout, model, context);
    }
}

fn render_launcher_toolbar(
    frame: &mut Frame<'_>,
    layout: &LauncherLayout,
    model: &LauncherViewModel,
    context: &RenderContext,
) {
    let theme = &context.compatibility_theme();
    for button_layout in layout
        .toolbar_buttons
        .iter()
        .filter(|button| button.action == LauncherToolbarAction::Refresh)
    {
        let Some(button) = model
            .toolbar
            .iter()
            .find(|button| button.action == button_layout.action)
        else {
            continue;
        };
        let mut component = Button::new(
            format!("launcher.toolbar.{:?}", button.action),
            format!("{} {}", button.action.shortcut(), button.label),
        );
        component.set_disabled(!button.enabled);
        component.render_inline_frame(frame, button_layout.area, theme);
    }
}

fn render_launcher_grid(
    frame: &mut Frame<'_>,
    layout: &LauncherLayout,
    model: &LauncherViewModel,
    context: &RenderContext,
    icons: Option<&dyn LauncherIconRenderer>,
) {
    let theme = &context.compatibility_theme();
    if model.items.is_empty() {
        frame.render_widget(
            Paragraph::new(if model.search.value().is_empty() {
                empty_message()
            } else {
                i18n::tr!("app-launcher-no-matches")
            })
            .style(theme.muted_style())
            .alignment(HorizontalAlignment::Center)
            .wrap(Wrap { trim: true }),
            layout.content,
        );
        return;
    }
    for item_layout in &layout.items {
        let Some(item) = model.items.get(item_layout.index) else {
            continue;
        };
        let selected = model.selected_index == Some(item_layout.index) || item.selected;
        let mut surface = Button::new(format!("launcher.item.{}", item.id), item.name.clone())
            .with_current(selected)
            .with_surface_border(false);
        surface.set_disabled(!model.organizing && item.status != LauncherItemStatus::Ready);
        surface.set_focused(
            !model.search.state.focused && model.selected_index == Some(item_layout.index),
        );
        surface.render_surface_frame(frame, item_layout.area, theme);
        let label_style = surface.surface_style(item_layout.area, theme);
        let style = label_style.remove_modifier(Modifier::UNDERLINED);
        let rendered_native = (item.ico_path.is_some() || item.custom_icon.is_none())
            && !surface.state.disabled
            && item_layout.icon_area.width > 0
            && item_layout.icon_area.height > 0
            && icons.is_some_and(|icons| icons.render_icon(&item.id, frame, item_layout.icon_area));
        if !rendered_native {
            render_default_ascii_icon(frame, item_layout.icon_area, model, item, style);
        }
        let area = item_layout.area;
        let name_y = item_layout.icon_area.bottom();
        let label = if model.organizing && item.capabilities.reorderable {
            crate::components::grid_drag_label(&item.name, area.width, label_style)
        } else {
            Line::styled(fit_text(&item.name, area.width), label_style).centered()
        };
        frame.render_widget(
            Paragraph::new(label),
            Rect::new(area.x, name_y, area.width, 1),
        );
        let status_y = name_y.saturating_add(1);
        if item.status != LauncherItemStatus::Ready && status_y < area.bottom() {
            let mut status_style = style.remove_modifier(Modifier::BOLD);
            if style.bg == Some(context.theme.surface) || style.bg == Some(context.theme.raised) {
                status_style = status_style.fg(context.theme.muted);
            }
            frame.render_widget(
                Paragraph::new(launcher_status_label(item.status))
                    .style(status_style)
                    .alignment(HorizontalAlignment::Center),
                Rect::new(area.x, status_y, area.width, 1),
            );
        }
    }
}

fn render_default_ascii_icon(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &LauncherViewModel,
    item: &LauncherItemViewModel,
    style: Style,
) {
    if let Some(icon) = item.custom_icon.as_ref().filter(|icon| !icon.is_empty()) {
        edit::render_custom_icon(frame, area, icon, style);
        return;
    }
    let Some(icon) = model.item_icon(item) else {
        return;
    };
    for (row, line) in icon
        .lines()
        .iter()
        .take(usize::from(area.height))
        .enumerate()
    {
        frame.render_widget(
            Paragraph::new(fit_text(line, area.width))
                .style(style)
                .alignment(HorizontalAlignment::Center),
            Rect::new(
                area.x,
                area.y
                    .saturating_add(u16::try_from(row).unwrap_or(u16::MAX)),
                area.width,
                1,
            ),
        );
    }
}

fn render_launcher_details(
    frame: &mut Frame<'_>,
    layout: &LauncherLayout,
    model: &LauncherViewModel,
    context: &RenderContext,
) {
    let theme = &context.compatibility_theme();
    if model.items.is_empty() {
        frame.render_widget(
            Paragraph::new(if model.search.value().is_empty() {
                empty_message()
            } else {
                i18n::tr!("app-launcher-no-matches")
            })
            .style(theme.muted_style())
            .alignment(HorizontalAlignment::Center)
            .wrap(Wrap { trim: true }),
            layout.details,
        );
        return;
    }
    let widths = layout.detail_widths;
    let header = [
        fit_text(&i18n::tr!("app-launcher-column-name"), widths[0]),
        fit_text(&i18n::tr!("app-launcher-type"), widths[1]),
        fit_text(&i18n::tr!("app-launcher-integrity"), widths[2]),
        fit_text(&i18n::tr!("app-launcher-path"), widths[3]),
    ];
    let rows = layout.items.iter().map(|row| {
        let item = &model.items[row.index];
        vec![
            fit_text(&format!("    {}", item.name), widths[0]),
            fit_text(&item.type_label, widths[1]),
            fit_text(&launcher_status_label(item.status), widths[2]),
            fit_text(&item.path, widths[3]),
        ]
    });
    let tones = layout
        .items
        .iter()
        .map(|row| {
            let item = &model.items[row.index];
            match item.status {
                _ if model.selected_index == Some(row.index) || item.selected => {
                    ComponentTone::Accent
                }
                LauncherItemStatus::Ready => ComponentTone::Default,
                _ => ComponentTone::Warning,
            }
        })
        .collect();
    let mut table = DataTable::new("launcher.details", header, rows)
        .with_column_widths(widths.to_vec())
        .with_row_tones(tones)
        .bordered(false);
    table.selected = layout
        .items
        .iter()
        .position(|row| model.selected_index == Some(row.index));
    table.capture_focused_row = table.selected.filter(|_| !model.search.state.focused);
    table.row_ids = layout
        .items
        .iter()
        .map(|row| model.items[row.index].id.clone())
        .collect();
    table.state.focused = false;
    let table_context = RenderContext {
        theme: crate::ThemeTokens {
            accent_strong: context.theme.accent,
            ..context.theme
        },
        ..context.clone()
    };
    table.render_frame(frame, layout.details, &table_context);
    crate::render_table_headers(
        frame,
        &layout.sort_headers,
        &[
            i18n::tr!("app-launcher-column-name"),
            i18n::tr!("app-launcher-type"),
            i18n::tr!("app-launcher-integrity"),
            i18n::tr!("app-launcher-path"),
        ],
        model.sort,
        "launcher",
        context,
    );
}

fn detail_widths(width: u16) -> [u16; 4] {
    let name = (width.saturating_mul(28) / 100).max(8);
    let kind = (width.saturating_mul(16) / 100).max(6);
    let integrity = (width.saturating_mul(18) / 100).max(8);
    let used = name.saturating_add(kind).saturating_add(integrity);
    [name, kind, integrity, width.saturating_sub(used)]
}

fn render_launcher_scrollbar(
    frame: &mut Frame<'_>,
    area: Rect,
    layout: &LauncherLayout,
    model: &LauncherViewModel,
    context: &RenderContext,
) {
    if area.height == 0 || model.items.is_empty() {
        return;
    }
    Scrollbar::new(
        layout.scroll_content_len,
        layout.visible_capacity,
        layout.visible_start,
    )
    .render_frame(frame, area, context);
}

fn render_launcher_confirmation(
    frame: &mut Frame<'_>,
    layout: LauncherConfirmationLayout,
    dialog: &LauncherConfirmationViewModel,
    context: &RenderContext,
) {
    let theme = &DialogLayout::footer_theme(context);
    layout.chrome.render_frame(frame, &dialog.title, context);
    frame.render_widget(
        Paragraph::new(dialog.message.clone()).wrap(Wrap { trim: true }),
        layout.message,
    );
    let mut confirm = Button::new(
        "launcher.confirmation.confirm",
        format!("Y {}", dialog.confirm_label),
    )
    .with_emphasis(
        if dialog.kind == LauncherConfirmationKind::Remove
            && theme.color_capability == crate::ColorCapability::Ansi
        {
            crate::components::ButtonEmphasis::Danger
        } else {
            crate::components::ButtonEmphasis::Primary
        },
    );
    confirm.state.selected = dialog.confirm_selected;
    confirm.render_inline_frame(frame, layout.confirm, theme);

    let mut cancel = Button::new(
        "launcher.confirmation.cancel",
        format!("Esc {}", dialog.cancel_label),
    );
    cancel.state.selected = !dialog.confirm_selected;
    cancel.render_inline_frame(frame, layout.cancel, theme);
}

fn launcher_view_mode_label(mode: LauncherViewMode) -> String {
    match mode {
        LauncherViewMode::LargeIcons => i18n::tr!("app-launcher-large-icons"),
        LauncherViewMode::Details => i18n::tr!("app-launcher-details"),
    }
}

fn launcher_status_label(status: LauncherItemStatus) -> String {
    match status {
        LauncherItemStatus::Ready => i18n::tr!("app-launcher-ready"),
        LauncherItemStatus::Checking => i18n::tr!("app-launcher-checking"),
        LauncherItemStatus::Changed => i18n::tr!("app-launcher-changed"),
        LauncherItemStatus::Missing => i18n::tr!("app-launcher-missing"),
        LauncherItemStatus::NeedsApproval => i18n::tr!("app-launcher-needs-approval"),
        LauncherItemStatus::Unsupported => i18n::tr!("app-launcher-unsupported"),
    }
}

fn fit_text(value: &str, width: u16) -> String {
    let width = usize::from(width);
    if width == 0 {
        return String::new();
    }
    if terminal_width(value) <= width {
        return value.to_string();
    }

    let content_width = width.saturating_sub(1);
    let mut fitted = truncate_to_terminal_width(value, content_width);
    fitted.push('…');
    fitted
}

fn contains(area: Rect, x: u16, y: u16) -> bool {
    area.width > 0
        && area.height > 0
        && x >= area.x
        && x < area.right()
        && y >= area.y
        && y < area.bottom()
}

pub fn render_launcher_overlay(
    frame: &mut Frame<'_>,
    main: Rect,
    model: &LauncherViewModel,
    context: &RenderContext,
) {
    let layout = launcher_layout(main, model);
    render_launcher_overlay_with_layout(frame, main, model, context, &layout);
}

pub fn render_launcher_overlay_with_layout(
    frame: &mut Frame<'_>,
    _main: Rect,
    model: &LauncherViewModel,
    context: &RenderContext,
    layout: &LauncherLayout,
) {
    if edit::render_entry_overlay(frame, model, context, layout) {
        return;
    }
    if let (Some(form), Some(settings)) = (&model.run_settings, &layout.run_settings) {
        form.render_in(frame, &settings.layout, context);
        return;
    }
    if let (Some(dialog), Some(dialog_layout)) = (&model.confirmation, layout.confirmation) {
        render_launcher_confirmation(frame, dialog_layout, dialog, context);
    }
}

pub fn launcher_sort_headers(
    layout: &LauncherLayout,
    _model: &LauncherViewModel,
) -> Vec<(usize, Rect)> {
    layout.sort_headers.clone()
}
