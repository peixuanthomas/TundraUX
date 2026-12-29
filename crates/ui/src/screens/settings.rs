mod animation;
pub use animation::{SettingsAnimationEditorViewModel, SettingsAnimationLayout};
mod applications;
pub use applications::{SettingsApplication, SettingsApplicationsLayout};
mod default_apps;
pub use default_apps::{
    DefaultAppRow, DefaultAppsAction, DefaultAppsLayout, DefaultAppsState, DefaultAppsViewModel,
};
mod forms;
mod number;
mod picker;
pub use number::{SettingsNumberEditorViewModel, SettingsNumberLayout};
pub use picker::{SettingsPickerLayout, SettingsPickerOptionLayout};
mod slider;
pub use slider::SettingsSliderLayout;
mod update;
pub use update::{
    SettingsUpdateConfirmationViewModel, SettingsUpdateGraphLayout, SettingsUpdateHistoryInput,
    SettingsUpdateHistoryView, SettingsUpdateLayout, SettingsUpdatePanel, SettingsUpdateViewModel,
};

use ratatui::Frame;
use ratatui::layout::{Constraint, HorizontalAlignment, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Paragraph, Wrap};

use crate::components::{
    Button, ButtonEmphasis, ComponentTone, DataTable, DialogLayout, List as ComponentList,
    ListItem as ComponentListItem, Scrollbar, SidebarWorkspaceLayout, Surface, TextInput,
    terminal_width, truncate_to_terminal_width, visible_scrolled_rect,
};
use crate::{RenderContext, TimezoneMapWidget, TundraTheme};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SettingsCategory {
    #[default]
    Appearance,
    RegionTime,
    System,
    Sound,
    Display,
    Wifi,
    Bluetooth,
    Applications,
    DefaultApps,
    Update,
    Reset,
}

impl SettingsCategory {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::RegionTime,
        Self::System,
        Self::Applications,
        Self::DefaultApps,
        Self::Update,
        Self::Reset,
    ];

    pub fn is_system_device(self) -> bool {
        matches!(
            self,
            Self::Sound | Self::Display | Self::Wifi | Self::Bluetooth
        )
    }

    pub fn label(self) -> String {
        match self {
            Self::Appearance => i18n::tr!("ui-settings-appearance"),
            Self::RegionTime => i18n::tr!("ui-settings-region-time"),
            Self::System => i18n::tr!("ui-settings-system"),
            Self::Sound => i18n::tr!("ui-settings-sound"),
            Self::Display => i18n::tr!("ui-settings-display"),
            Self::Wifi => i18n::tr!("ui-settings-wifi"),
            Self::Bluetooth => i18n::tr!("ui-settings-bluetooth"),
            Self::Applications => i18n::tr!("ui-settings-applications"),
            Self::DefaultApps => i18n::tr!("ui-settings-default-apps"),
            Self::Update => i18n::tr!("ui-settings-update"),
            Self::Reset => i18n::tr!("settings-reset"),
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Appearance => i18n::tr!("ui-settings-theme-motion-icons-colors-and-borders"),
            Self::RegionTime => i18n::tr!("ui-settings-language-city-and-timezone"),
            Self::System => i18n::tr!("ui-settings-storage-pressure-warning-thresholds"),
            Self::Sound => i18n::tr!("ui-settings-sound-description"),
            Self::Display => i18n::tr!("ui-settings-display-description"),
            Self::Wifi => i18n::tr!("ui-settings-wifi-description"),
            Self::Bluetooth => i18n::tr!("ui-settings-bluetooth-description"),
            Self::Applications => i18n::tr!("ui-settings-applications-description"),
            Self::DefaultApps => i18n::tr!("ui-settings-default-apps-description"),
            Self::Update => i18n::tr!("ui-settings-version-commits-and-source-updates"),
            Self::Reset => i18n::tr!("settings-reset-description"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SettingsFocus {
    Categories,
    #[default]
    Content,
}

pub use tundra_sdk::settings::{
    Field as SettingsField, Group as SettingsCardViewModel, Item as SettingsItemViewModel,
    Kind as SettingsControlKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsControl {
    Field(SettingsField),
    RestoreDefaults,
}

pub use tundra_sdk::settings::Picker as SettingsPickerKind;

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsPickerOptionViewModel {
    pub source_index: Option<usize>,
    pub keywords: Vec<String>,
    pub label: String,
    pub detail: String,
    pub enabled: bool,
    pub timezone_id: Option<String>,
    pub longitude: Option<f64>,
    pub latitude: Option<f64>,
}

impl SettingsPickerOptionViewModel {
    pub fn new(label: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            source_index: None,
            keywords: Vec::new(),
            label: label.into(),
            detail: detail.into(),
            enabled: true,
            timezone_id: None,
            longitude: None,
            latitude: None,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_keywords(mut self, keywords: impl IntoIterator<Item = String>) -> Self {
        self.keywords = keywords.into_iter().collect();
        self
    }

    pub fn timezone(
        mut self,
        timezone_id: impl Into<String>,
        longitude: f64,
        latitude: f64,
    ) -> Self {
        self.timezone_id = Some(timezone_id.into());
        self.longitude = Some(longitude);
        self.latitude = Some(latitude);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsPickerViewModel {
    pub editing: crate::components::TextEditState,
    pub kind: SettingsPickerKind,
    pub title: String,
    pub query: String,
    pub options: Vec<SettingsPickerOptionViewModel>,
    pub selected_index: usize,
    pub window_start: usize,
    pub searchable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsColorEditorViewModel {
    pub editing: crate::components::TextEditState,
    pub title: String,
    pub value: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsWeatherLocationEditorViewModel {
    pub editing: crate::components::TextEditState,
    pub value: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsTimeSyncServerEditorViewModel {
    pub editing: crate::components::TextEditState,
    pub system_server_label: Option<String>,
    pub value: String,
    pub error: Option<String>,
    pub validating: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsViewModel {
    pub focus: SettingsFocus,
    pub form_selected: usize,
    pub form_interaction: crate::components::FormInteraction,
    pub applications: Vec<(SettingsApplication, String)>,
    pub selected_application: SettingsApplication,
    pub selected_category: SettingsCategory,
    pub selected_field: SettingsField,
    pub cards: Vec<SettingsCardViewModel>,
    pub scroll_offset: u16,
    pub animation_editor: Option<SettingsAnimationEditorViewModel>,
    pub number_editor: Option<SettingsNumberEditorViewModel>,
    pub picker: Option<SettingsPickerViewModel>,
    pub color_editor: Option<SettingsColorEditorViewModel>,
    pub weather_location_editor: Option<SettingsWeatherLocationEditorViewModel>,
    pub default_apps: Option<DefaultAppsViewModel>,
    pub time_sync_server_editor: Option<SettingsTimeSyncServerEditorViewModel>,
    pub update: Option<SettingsUpdateViewModel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsCategoryLayout {
    pub category: SettingsCategory,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsFieldLayout {
    pub field: SettingsField,
    pub area: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsHitTarget {
    Application(SettingsApplication),
    OverlayApply,
    OverlayCancel,
    AdjustField(SettingsField, i8),
    SliderOption(SettingsField, usize),
    Category(SettingsCategory),
    Field(SettingsField),
    PickerOption(usize),
    PickerSearch(Rect),
    ColorEditor,
    WeatherLocationEditor,
    DefaultApps,
    TimeSyncServerEditor,
    NumberEditor,
    UpdateCommit(String),
    UpdateConfirm,
    UpdateCancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsLayout {
    pub applications: Option<SettingsApplicationsLayout>,
    pub workspace: SidebarWorkspaceLayout,
    pub category: Rect,
    pub main: Rect,
    pub detail: Rect,
    pub scrollbar: Option<Rect>,
    pub content_height: usize,
    pub max_scroll_offset: u16,
    pub scroll_offset: u16,
    pub category_scrollbar: Option<Rect>,
    pub category_window_start: usize,
    pub category_capacity: usize,
    pub animation_editor: Option<SettingsAnimationLayout>,
    pub number_editor: Option<SettingsNumberLayout>,
    pub picker: Option<SettingsPickerLayout>,
    pub sliders: Vec<SettingsSliderLayout>,
    pub overlay_apply: Option<Rect>,
    overlay_apply_disabled: bool,
    pub overlay_cancel: Option<Rect>,
    pub category_cards: Vec<SettingsCategoryLayout>,
    cards: Vec<CardRows>,
    pub fields: Vec<SettingsFieldLayout>,
    /// Absolute content row, including card spacing, even when scrolled out of view.
    pub selected_field_row: Option<u16>,
    pub selected_field_height: u16,
    pub color_editor: Option<Rect>,
    pub weather_location_editor: Option<Rect>,
    pub default_apps: Option<DefaultAppsLayout>,
    pub time_sync_server_editor: Option<Rect>,
    pub update_confirmation: Option<Rect>,
    pub update_confirm_button: Option<Rect>,
    pub update_cancel_button: Option<Rect>,
    pub update_content: Option<SettingsUpdateLayout>,
}

impl SettingsLayout {
    pub fn page_offset(&self, direction: crate::components::ListNavigation) -> u16 {
        crate::components::ListViewport::new(
            self.content_height,
            usize::from(self.detail.height),
            usize::from(self.scroll_offset),
        )
        .scroll(direction)
        .min(usize::from(self.max_scroll_offset)) as u16
    }

    pub fn reveal_selection(&self) -> u16 {
        let Some(row) = self.selected_field_row else {
            return self.scroll_offset;
        };
        let end = row.saturating_add(self.selected_field_height);
        if row < self.scroll_offset {
            row
        } else {
            self.scroll_offset
                .max(end.saturating_sub(self.detail.height))
        }
        .min(self.max_scroll_offset)
    }

    pub fn picker_button_at(&self, point: (u16, u16)) -> Option<crate::components::ButtonRegion> {
        let picker = self.picker.as_ref()?;
        for (id, area, disabled) in [
            (
                "settings.overlay.apply",
                self.overlay_apply,
                self.overlay_apply_disabled,
            ),
            ("settings.overlay.cancel", self.overlay_cancel, false),
        ] {
            if let Some(area) = area.filter(|area| contains(*area, point)) {
                return Some(crate::components::ButtonRegion {
                    id: id.into(),
                    area,
                    disabled,
                });
            }
        }
        picker.button_at(point)
    }
}

pub fn settings_layout(area: Rect, model: &SettingsViewModel) -> SettingsLayout {
    let labels = SettingsCategory::ALL.map(|category| category.label());
    let active = SettingsCategory::ALL
        .iter()
        .position(|category| *category == model.selected_category)
        .unwrap_or(0);
    let inner = inset(area, u16::from(area.width >= 96) * 2, 0);
    let mut workspace = SidebarWorkspaceLayout::scrollable(inner, &labels, active);
    let category_area = workspace.navigation_area;
    let mut detail_area = workspace.content;
    let applications = (model.selected_category == SettingsCategory::Applications)
        .then(|| SettingsApplicationsLayout::new(detail_area, &model.applications));
    if let Some(applications) = &applications {
        detail_area = applications.detail;
    }
    let (mut cards, mut content_height) = settings_cards(detail_area, model);
    let scrollbar = (content_height > usize::from(detail_area.height)
        && detail_area.width > 0
        && detail_area.height > 0)
        .then(|| {
            let track = Rect::new(
                detail_area.right().saturating_sub(1),
                detail_area.y,
                1,
                detail_area.height,
            );
            detail_area.width = detail_area.width.saturating_sub(2);
            (cards, content_height) = settings_cards(detail_area, model);
            track
        });
    let max_scroll_offset = if scrollbar.is_some() {
        u16::try_from(content_height.saturating_sub(usize::from(detail_area.height)))
            .unwrap_or(u16::MAX)
    } else {
        0
    };
    let scroll_offset = model.scroll_offset.min(max_scroll_offset);
    let category_start = workspace
        .navigation
        .iter()
        .position(|area| !area.is_empty())
        .unwrap_or(0);
    let category_capacity = workspace
        .navigation
        .iter()
        .filter(|area| !area.is_empty())
        .count();
    let category_scrollbar = (workspace.vertical && category_capacity < labels.len()).then(|| {
        Rect::new(
            category_area.right().saturating_sub(1),
            category_area.y,
            1,
            category_area.height,
        )
    });
    if category_scrollbar.is_some() {
        for row in &mut workspace.navigation {
            row.width = row.width.saturating_sub(2);
        }
    }
    let category_cards = SettingsCategory::ALL
        .into_iter()
        .zip(&workspace.navigation)
        .filter(|(_, area)| !area.is_empty())
        .map(|(category, area)| SettingsCategoryLayout {
            category,
            area: *area,
        })
        .collect();

    let mut fields = Vec::new();
    let mut sliders = Vec::new();
    let mut selected_field_row = None;
    let mut selected_field_height = 1;
    let mut y = i32::from(detail_area.y) - i32::from(scroll_offset);
    for (card, rows) in model.cards.iter().zip(&cards) {
        let mut row_y = y + i32::from(settings_card_heading(card));
        for item in &card.items {
            let item_height = rows.item_height(item);
            if item.field == model.selected_field {
                selected_field_row =
                    u16::try_from(row_y - i32::from(detail_area.y) + i32::from(scroll_offset)).ok();
                selected_field_height = item_height;
            }
            let slider = matches!(item.kind, SettingsControlKind::Slider { .. });
            if slider && let Some(layout) = SettingsSliderLayout::new(detail_area, row_y + 1, item)
            {
                sliders.push(layout);
            }
            if let Some((area, _)) = visible_scrolled_rect(
                detail_area.x,
                row_y,
                detail_area.width,
                if slider { 1 } else { item_height },
                detail_area,
            ) {
                fields.push(SettingsFieldLayout {
                    field: item.field,
                    area,
                });
            }
            row_y += i32::from(item_height);
        }
        y += i32::from(rows.height) + 1;
    }
    let update_content = model.update.as_ref().map(|update| {
        let row = (y - i32::from(detail_area.y) + i32::from(scroll_offset)) as u16;
        let content = SettingsUpdateLayout::new(detail_area, scroll_offset, row, update);
        if let Some(area) = content.action.filter(|area| !area.is_empty()) {
            fields.push(SettingsFieldLayout {
                field: SettingsField::StartUpdate,
                area,
            });
        }
        if model.selected_field == SettingsField::StartUpdate
            && let Some((row, height)) = content.action_rows
        {
            selected_field_row = Some(row);
            selected_field_height = height;
        }
        if model.selected_field == SettingsField::UpdateGitTree
            && let Some(graph) = &content.graph
        {
            selected_field_row = Some(row);
            selected_field_height = (graph.capacity as u16 + 1).min(detail_area.height);
        }
        content
    });

    let picker = model
        .picker
        .as_ref()
        .map(|picker| SettingsPickerLayout::new(area, picker));

    let confirmation = model
        .update
        .as_ref()
        .and_then(|update| update.confirmation.as_ref());
    let update_confirmation = confirmation.map(|confirmation| {
        let width = area.width.min(72);
        let lines = crate::management_wrapped_lines(
            &confirmation.body,
            DialogLayout::content_width(width).max(1),
        )
        .len();
        centered(
            area,
            width,
            (lines.saturating_add(8).min(usize::from(area.height))) as u16,
        )
    });
    let (update_confirm_button, update_cancel_button) = confirmation
        .zip(update_confirmation)
        .map(|(confirmation, dialog)| {
            let [confirm, cancel] = settings_dialog_buttons(
                dialog,
                &confirmation.confirm_label,
                &i18n::tr!("ui-settings-touch-cancel"),
            );
            (Some(confirm), Some(cancel))
        })
        .unwrap_or_default();

    let form_layout = model.form_dialog().map(|form| form.layout(area));
    let active_editor = form_layout
        .as_ref()
        .map(|layout| layout.form)
        .or_else(|| picker.as_ref().map(|layout| layout.dialog.area));
    let overlay_buttons = form_layout
        .as_ref()
        .map(|layout| [layout.submit, layout.cancel])
        .or_else(|| {
            active_editor.map(|dialog| {
                settings_dialog_buttons(
                    dialog,
                    &i18n::tr!("ui-settings-touch-apply"),
                    &i18n::tr!("ui-settings-touch-cancel"),
                )
            })
        });
    SettingsLayout {
        applications,
        animation_editor: model
            .animation_editor
            .as_ref()
            .map(|editor| editor.layout(area)),
        number_editor: model
            .number_editor
            .as_ref()
            .map(|editor| SettingsNumberLayout::new(area, editor)),
        workspace,
        category: category_area,
        main: area,
        detail: detail_area,
        scrollbar,
        content_height,
        max_scroll_offset,
        scroll_offset,
        category_scrollbar,
        category_window_start: category_start,
        category_capacity,
        picker,
        sliders,
        overlay_apply: overlay_buttons.map(|buttons| buttons[0]),
        overlay_apply_disabled: model.picker.as_ref().is_some_and(|picker| {
            !picker
                .options
                .get(picker.selected_index)
                .is_some_and(|choice| choice.enabled)
        }) || model
            .time_sync_server_editor
            .as_ref()
            .is_some_and(|editor| editor.validating)
            || model
                .default_apps
                .as_ref()
                .and_then(|apps| apps.form.as_ref())
                .is_some_and(|form| form.submit_disabled),
        overlay_cancel: overlay_buttons.map(|buttons| buttons[1]),
        category_cards,
        cards,
        fields,
        selected_field_row,
        selected_field_height,
        color_editor: model
            .color_editor
            .as_ref()
            .and(form_layout.as_ref().map(|layout| layout.form)),
        weather_location_editor: model
            .weather_location_editor
            .as_ref()
            .and(form_layout.as_ref().map(|layout| layout.form)),
        time_sync_server_editor: model
            .time_sync_server_editor
            .as_ref()
            .and(form_layout.as_ref().map(|layout| layout.form)),
        default_apps: model
            .default_apps
            .as_ref()
            .map(|apps| DefaultAppsLayout::new(detail_area, apps, form_layout)),
        update_confirmation,
        update_confirm_button,
        update_cancel_button,
        update_content,
    }
}

pub fn settings_hit_test(layout: &SettingsLayout, point: (u16, u16)) -> Option<SettingsHitTarget> {
    if let Some(editor) = &layout.number_editor {
        if layout
            .overlay_apply
            .is_some_and(|area| contains(area, point))
        {
            return Some(SettingsHitTarget::OverlayApply);
        }
        if layout
            .overlay_cancel
            .is_some_and(|area| contains(area, point))
        {
            return Some(SettingsHitTarget::OverlayCancel);
        }
        for (area, delta) in [(editor.decrease, -1), (editor.increase, 1)] {
            if contains(area, point) {
                return Some(SettingsHitTarget::AdjustField(editor.field, delta));
            }
        }
        return contains(editor.input, point).then_some(SettingsHitTarget::NumberEditor);
    }
    if let Some(editor) = &layout.animation_editor {
        return if contains(editor.submit, point) {
            Some(SettingsHitTarget::OverlayApply)
        } else if contains(editor.cancel, point) {
            Some(SettingsHitTarget::OverlayCancel)
        } else {
            None
        };
    }

    if let Some(dialog) = layout.update_confirmation {
        if layout
            .update_confirm_button
            .is_some_and(|area| contains(area, point))
        {
            return Some(SettingsHitTarget::UpdateConfirm);
        }
        if layout
            .update_cancel_button
            .is_some_and(|area| contains(area, point))
            || contains(update_confirmation_chrome(dialog).close, point)
        {
            return Some(SettingsHitTarget::UpdateCancel);
        }
        return None;
    }
    if layout
        .default_apps
        .as_ref()
        .and_then(|apps| apps.form.as_ref())
        .is_some_and(|form| form.choice_panel.is_some())
    {
        return None;
    }
    if !layout.overlay_apply_disabled
        && layout
            .overlay_apply
            .is_some_and(|area| contains(area, point))
    {
        return Some(SettingsHitTarget::OverlayApply);
    }
    if layout
        .overlay_cancel
        .is_some_and(|area| contains(area, point))
    {
        return Some(SettingsHitTarget::OverlayCancel);
    }
    if let Some(area) = layout.time_sync_server_editor
        && contains(area, point)
    {
        return Some(SettingsHitTarget::TimeSyncServerEditor);
    }
    if let Some(area) = layout.weather_location_editor
        && contains(area, point)
    {
        return Some(SettingsHitTarget::WeatherLocationEditor);
    }
    if let Some(area) = layout.color_editor
        && contains(area, point)
    {
        return Some(SettingsHitTarget::ColorEditor);
    }
    if let Some(picker) = &layout.picker {
        if let Some(edit) = picker.edit.filter(|area| contains(*area, point)) {
            return Some(SettingsHitTarget::PickerSearch(edit));
        }
        return picker
            .option_at(point)
            .map(|option| SettingsHitTarget::PickerOption(option.index));
    }
    if layout.color_editor.is_some()
        || layout.weather_location_editor.is_some()
        || layout
            .default_apps
            .as_ref()
            .is_some_and(|apps| apps.form.is_some())
        || layout.time_sync_server_editor.is_some()
    {
        return None;
    }
    if let Some(apps) = &layout.default_apps
        && contains(apps.area, point)
    {
        return Some(SettingsHitTarget::DefaultApps);
    }
    if let Some(applications) = &layout.applications
        && let Some((application, _)) = applications
            .options
            .iter()
            .find(|(_, area)| contains(*area, point))
    {
        return Some(SettingsHitTarget::Application(*application));
    }
    if let Some((slider, index)) = layout
        .sliders
        .iter()
        .find_map(|slider| slider.option_at(point).map(|index| (slider, index)))
    {
        return Some(SettingsHitTarget::SliderOption(slider.field, index));
    }
    if let Some(field) = layout
        .fields
        .iter()
        .find(|field| contains(field.area, point))
    {
        return Some(SettingsHitTarget::Field(field.field));
    }
    if let Some(sha) = layout
        .update_content
        .as_ref()
        .and_then(|content| content.graph.as_ref())
        .and_then(|graph| graph.commit_at(point))
    {
        return Some(SettingsHitTarget::UpdateCommit(sha));
    }
    layout
        .category_cards
        .iter()
        .find(|category| contains(category.area, point))
        .map(|category| SettingsHitTarget::Category(category.category))
}

pub fn render_settings_content(
    frame: &mut Frame<'_>,
    layout: &SettingsLayout,
    model: &SettingsViewModel,
    context: &RenderContext,
) {
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, layout.main, context);
    let buttons = SettingsCategory::ALL
        .into_iter()
        .map(|category| {
            let mut button = Button::new(
                format!("settings.category.{category:?}").to_ascii_lowercase(),
                category.label(),
            );
            button.set_focused(
                model.focus == SettingsFocus::Categories && category == model.selected_category,
            );
            button
        })
        .collect::<Vec<_>>();
    let active = SettingsCategory::ALL
        .iter()
        .position(|category| *category == model.selected_category)
        .unwrap_or(0);
    layout
        .workspace
        .render_navigation(frame, &buttons, active, context);
    if let Some(track) = layout.category_scrollbar {
        Scrollbar::new(
            SettingsCategory::ALL.len(),
            layout.category_capacity,
            layout.category_window_start,
        )
        .render_frame(frame, track, context);
    }

    if let (Some(layout), Some(apps)) = (&layout.default_apps, &model.default_apps) {
        layout.render(frame, apps, model.focus == SettingsFocus::Content, context);
        return;
    }
    if let Some(applications) = &layout.applications {
        applications.render(frame, model, context);
    }
    let detail_area = layout.detail;
    render_cards(frame, layout, model, context);
    if let (Some(content), Some(update)) = (&layout.update_content, &model.update) {
        content.render(frame, detail_area, update, model, context);
    }
    if let Some(scrollbar) = layout.scrollbar {
        Scrollbar::new(
            layout.content_height,
            usize::from(detail_area.height),
            usize::from(layout.scroll_offset),
        )
        .render_frame(frame, scrollbar, context);
    }
}

pub fn render_settings_overlay(
    frame: &mut Frame<'_>,
    layout: &SettingsLayout,
    model: &SettingsViewModel,
    context: &RenderContext,
) {
    render_settings_overlay_underlay(frame, layout, model, context);
    render_settings_overlay_top(frame, layout, model, context);
}

pub(crate) fn render_settings_overlay_underlay(
    frame: &mut Frame<'_>,
    layout: &SettingsLayout,
    model: &SettingsViewModel,
    context: &RenderContext,
) {
    if model.number_editor.is_some()
        && let (Some(editor), Some(_)) = (&model.animation_editor, &layout.animation_editor)
    {
        editor.render_frame(frame, layout.main, context);
    }
}

pub(crate) fn render_settings_overlay_top(
    frame: &mut Frame<'_>,
    layout: &SettingsLayout,
    model: &SettingsViewModel,
    context: &RenderContext,
) {
    if let (Some(choices), Some(measured)) = (&model.picker, &layout.picker) {
        picker::render_picker(frame, measured, choices, context);
    }
    if let Some(form) = model.form_dialog() {
        form.render_frame(frame, layout.main, context);
    }
    if let Some(confirmation) = model
        .update
        .as_ref()
        .and_then(|update| update.confirmation.as_ref())
    {
        render_update_confirmation(frame, layout, confirmation, context);
    }
    if let (Some(apply), Some(cancel)) = (layout.overlay_apply, layout.overlay_cancel)
        && model.form_dialog().is_none()
    {
        let theme = &DialogLayout::footer_theme(context);
        let mut apply_button = Button::new(
            "settings.overlay.apply",
            i18n::tr!("ui-settings-touch-apply"),
        )
        .with_emphasis(ButtonEmphasis::Primary);
        apply_button.set_focused(
            model
                .number_editor
                .as_ref()
                .is_some_and(|editor| editor.selected_index == 1),
        );
        apply_button.set_disabled(layout.overlay_apply_disabled);
        apply_button.render_inline_frame(frame, apply, theme);
        let mut cancel_button = Button::new(
            "settings.overlay.cancel",
            i18n::tr!("ui-settings-touch-cancel"),
        );
        cancel_button.set_focused(
            model
                .number_editor
                .as_ref()
                .is_some_and(|editor| editor.selected_index == 2),
        );
        cancel_button.render_inline_frame(frame, cancel, theme);
    }
}

fn render_cards(
    frame: &mut Frame<'_>,
    settings: &SettingsLayout,
    model: &SettingsViewModel,
    context: &RenderContext,
) {
    let theme = &context.compatibility_theme();
    let detail_area = settings.detail;
    let mut y = i32::from(detail_area.y) - i32::from(settings.scroll_offset);
    for (card_index, (card, layout)) in model.cards.iter().zip(&settings.cards).enumerate() {
        let height = layout.height;
        Surface::new().render_scrolled_frame(frame, detail_area, y, height, context);
        let heading = settings_card_heading(card);
        if heading > 0 {
            Surface::new()
                .titled(format!("  {}", card.title))
                .raised(true)
                .render_scrolled_frame(frame, detail_area, y, heading, context);
        }
        let rows_height = height.saturating_sub(heading);
        let Some((visible_rows, skipped_rows)) = visible_scrolled_rect(
            detail_area.x,
            y + i32::from(heading),
            detail_area.width,
            rows_height,
            detail_area,
        ) else {
            y += i32::from(height) + 1;
            continue;
        };
        let value_width = if layout.stacked {
            0
        } else {
            layout.value_width
        };
        let rows = card
            .items
            .iter()
            .flat_map(|item| {
                (0..layout.item_height(item)).map(|row| {
                    vec![
                        if row == 0 {
                            item.label.clone()
                        } else {
                            String::new()
                        },
                        String::new(),
                    ]
                })
            })
            .collect::<Vec<_>>();
        let first_visible = usize::from(skipped_rows);
        let visible_end = first_visible.saturating_add(usize::from(visible_rows.height));
        let selected = card
            .items
            .iter()
            .scan(0usize, |row, item| {
                let start = *row;
                *row += usize::from(layout.item_height(item));
                Some((item, start))
            })
            .find_map(|(item, row)| {
                (model.focus == SettingsFocus::Content && item.field == model.selected_field)
                    .then_some(row)
            })
            .filter(|index| *index >= first_visible && *index < visible_end);
        let tones = card
            .items
            .iter()
            .flat_map(|item| {
                std::iter::repeat_n(
                    if item.enabled {
                        ComponentTone::Default
                    } else {
                        ComponentTone::Muted
                    },
                    usize::from(layout.item_height(item)),
                )
            })
            .collect();
        let mut table = DataTable::new(
            format!("settings.card.{:?}.{card_index}", model.selected_category),
            Vec::<String>::new(),
            rows,
        )
        .with_column_widths(vec![
            visible_rows
                .width
                .saturating_sub(value_width)
                .saturating_sub(1),
            value_width,
        ])
        .with_viewport_start(first_visible)
        .show_header(false)
        .with_row_tones(tones)
        .bordered(false);
        table.row_ids = card
            .items
            .iter()
            .flat_map(|item| {
                (0..layout.item_height(item)).map(|row| {
                    if row == 0 {
                        format!("{:?}", item.field)
                    } else {
                        format!("{:?}.{row}", item.field)
                    }
                })
            })
            .collect();
        table.selected = selected;
        table.state.focused = selected.is_some();
        table.render_frame(frame, visible_rows, context);

        let mut next_row_y = y + i32::from(heading);
        for item in &card.items {
            let row_y = next_row_y;
            next_row_y += i32::from(layout.item_height(item));
            if matches!(item.kind, SettingsControlKind::Slider { .. })
                && let Some(slider) = SettingsSliderLayout::new(detail_area, row_y + 1, item)
            {
                slider.render(
                    frame,
                    item,
                    model.focus == SettingsFocus::Content && item.field == model.selected_field,
                    theme,
                );
            }
            let row_y = row_y + i32::from(layout.stacked);
            if row_y < i32::from(detail_area.y) || row_y >= i32::from(detail_area.bottom()) {
                continue;
            }
            let row = Rect::new(visible_rows.x, row_y as u16, visible_rows.width, 1);
            render_settings_control(
                frame,
                Rect::new(
                    row.right().saturating_sub(layout.value_width),
                    row.y,
                    layout.value_width,
                    row.height,
                ),
                item,
                model.focus == SettingsFocus::Content && item.field == model.selected_field,
                context,
            );
        }
        y += i32::from(height) + 1;
    }
}

fn settings_cards(detail: Rect, model: &SettingsViewModel) -> (Vec<CardRows>, usize) {
    let mut next_row = 0u16;
    let mut height = 0u16;
    let mut cards = Vec::with_capacity(model.cards.len());
    for card in &model.cards {
        let rows = CardRows::new(card, detail.width, model.selected_category);
        height = next_row.saturating_add(rows.height);
        next_row = height.saturating_add(1);
        cards.push(rows);
    }
    if let Some(update) = &model.update {
        height = height.max(SettingsUpdateLayout::new(detail, 0, next_row, update).end_row);
    }
    (cards, usize::from(height))
}

fn render_update_confirmation(
    frame: &mut Frame<'_>,
    layout: &SettingsLayout,
    confirmation: &SettingsUpdateConfirmationViewModel,
    context: &RenderContext,
) {
    let Some(dialog) = layout.update_confirmation else {
        return;
    };
    let theme = &DialogLayout::footer_theme(context);
    let chrome = update_confirmation_chrome(dialog);
    chrome.render_frame(frame, &confirmation.title, context);
    Button::new("settings.update.close", "×")
        .with_emphasis(ButtonEmphasis::Close)
        .with_bracketed_label(false)
        .with_centered_label(true)
        .with_capture_name(i18n::tr!("ui-settings-touch-cancel"))
        .render_inline_frame(frame, chrome.close, &DialogLayout::close_theme(context));
    frame.render_widget(
        Paragraph::new(confirmation.body.clone()).wrap(Wrap { trim: true }),
        chrome.body,
    );
    if let Some(area) = layout.update_confirm_button {
        let mut button = Button::new("settings.update.confirm", &confirmation.confirm_label)
            .with_bracketed_label(false)
            .with_centered_label(true)
            .with_emphasis(ButtonEmphasis::Primary);
        button.state.selected = confirmation.confirm_selected;
        button.render_inline_frame(frame, area, theme);
    }
    if let Some(area) = layout.update_cancel_button {
        let mut button = Button::new(
            "settings.update.cancel",
            i18n::tr!("ui-settings-touch-cancel"),
        )
        .with_bracketed_label(false)
        .with_centered_label(true);
        button.state.selected = !confirmation.confirm_selected;
        button.render_inline_frame(frame, area, theme);
    }
}

fn update_confirmation_chrome(dialog: Rect) -> DialogLayout {
    DialogLayout::with_min_body(dialog, 1, Some("×"), 3)
}

pub fn settings_text_input_area(dialog: Rect) -> Rect {
    Rect::new(
        dialog.x.saturating_add(1),
        dialog.y.saturating_add(2),
        dialog.width.saturating_sub(2),
        1,
    )
    .intersection(dialog)
}

fn settings_control_label(item: &SettingsItemViewModel) -> &str {
    match (item.kind, item.checked) {
        (SettingsControlKind::Toggle, Some(checked)) => {
            if checked {
                "[x]"
            } else {
                "[ ]"
            }
        }
        _ => &item.value,
    }
}

fn render_settings_control(
    frame: &mut Frame<'_>,
    area: Rect,
    item: &SettingsItemViewModel,
    selected: bool,
    context: &RenderContext,
) {
    if area.width == 0
        || area.height == 0
        || matches!(item.kind, SettingsControlKind::Slider { .. })
    {
        return;
    }

    let theme = &context.compatibility_theme();
    if item.kind == SettingsControlKind::ReadOnly {
        let style = Style::default().fg(if !item.enabled {
            theme.disabled_style().fg.unwrap_or(context.theme.muted)
        } else if selected {
            context.theme.text
        } else {
            context.theme.muted
        });
        frame.render_widget(
            Paragraph::new(item.value.clone())
                .alignment(HorizontalAlignment::Right)
                .style(style),
            area,
        );
        return;
    }
    let value = match item.kind {
        SettingsControlKind::Cycle | SettingsControlKind::Picker | SettingsControlKind::Palette
            if selected && item.enabled =>
        {
            format!("{} ↵", item.value)
        }
        _ => settings_control_label(item).to_owned(),
    };
    let mut button = Button::new(
        format!("settings.field.{:?}", item.field).to_ascii_lowercase(),
        value,
    )
    .with_bracketed_label(false)
    .with_capture_name(&item.label);
    if matches!(
        item.field,
        SettingsField::ResetAllSettings
            | SettingsField::ResetUserData
            | SettingsField::Browser(
                tundra_sdk::settings::BrowserField::DeleteData
                    | tundra_sdk::settings::BrowserField::ClearSites
                    | tundra_sdk::settings::BrowserField::Uninstall
            )
    ) {
        button = button.with_emphasis(ButtonEmphasis::Danger);
    }
    if item.kind == SettingsControlKind::Toggle {
        button = button
            .with_capture_role("checkbox")
            .with_capture_selected(item.checked.unwrap_or(false));
    }
    button.state.selected = selected;
    button.set_focused(selected);
    button.set_disabled(!item.enabled);
    button.render_inline_frame(frame, area, theme);
}

fn settings_control_width(item: &SettingsItemViewModel) -> u16 {
    let label_width =
        u16::try_from(terminal_width(settings_control_label(item))).unwrap_or(u16::MAX);
    let component_padding = match item.kind {
        SettingsControlKind::Toggle => 2,
        SettingsControlKind::Cycle
        | SettingsControlKind::Picker
        | SettingsControlKind::Palette
        | SettingsControlKind::Action => 2,
        SettingsControlKind::Stepper => 2,
        SettingsControlKind::ReadOnly => 0,
        SettingsControlKind::Slider { .. } => return 0,
    };
    label_width.saturating_add(component_padding)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CardRows {
    height: u16,
    value_width: u16,
    stacked: bool,
}

impl CardRows {
    fn new(card: &SettingsCardViewModel, width: u16, category: SettingsCategory) -> Self {
        let label = card
            .items
            .iter()
            .map(|item| terminal_width(&item.label))
            .max()
            .unwrap_or(0);
        let value = card
            .items
            .iter()
            .map(settings_control_width)
            .max()
            .unwrap_or(0);
        let label = u16::try_from(label).unwrap_or(u16::MAX);
        // The table leaves two columns after each label and one before the control.
        let remaining = width.saturating_sub(label.saturating_add(3));
        let stacked = category != SettingsCategory::Update
            && remaining > 0
            && value > remaining
            && value <= width;
        let value_width = if category == SettingsCategory::Update {
            value.min(width.saturating_sub(label.saturating_add(1)))
        } else if stacked {
            value
        } else {
            value.min(remaining.max(width / 2))
        };
        let mut rows = Self {
            height: settings_card_heading(card),
            value_width,
            stacked,
        };
        for item in &card.items {
            rows.height = rows.height.saturating_add(rows.item_height(item));
        }
        rows
    }

    fn item_height(&self, item: &SettingsItemViewModel) -> u16 {
        if matches!(item.kind, SettingsControlKind::Slider { .. }) {
            3
        } else {
            1 + u16::from(self.stacked)
        }
    }
}

fn settings_card_heading(card: &SettingsCardViewModel) -> u16 {
    u16::from(!card.title.is_empty())
}

fn settings_dialog_buttons(dialog: Rect, apply: &str, cancel: &str) -> [Rect; 2] {
    let footer = DialogLayout::new(dialog, 1, None).footer;
    let apply_width =
        ((terminal_width(apply) as u16).saturating_add(2)).min(footer.width.div_ceil(2));
    let cancel_width = ((terminal_width(cancel) as u16).saturating_add(2))
        .min(footer.width.saturating_sub(apply_width + 1));
    let apply = Rect::new(
        footer.right() - apply_width,
        footer.y,
        apply_width,
        footer.height,
    );
    let cancel = Rect::new(
        apply.x.saturating_sub(cancel_width + 1).max(footer.x),
        footer.y,
        cancel_width,
        footer.height,
    );
    [apply, cancel]
}

fn inset(area: Rect, horizontal: u16, vertical: u16) -> Rect {
    Rect::new(
        area.x.saturating_add(horizontal),
        area.y.saturating_add(vertical),
        area.width.saturating_sub(horizontal.saturating_mul(2)),
        area.height.saturating_sub(vertical.saturating_mul(2)),
    )
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    Rect::new(
        area.x.saturating_add(area.width.saturating_sub(width) / 2),
        area.y
            .saturating_add(area.height.saturating_sub(height) / 2),
        width,
        height,
    )
}

fn contains(area: Rect, point: (u16, u16)) -> bool {
    point.0 >= area.x && point.0 < area.right() && point.1 >= area.y && point.1 < area.bottom()
}

fn truncate(value: &str, width: usize) -> String {
    if terminal_width(value) <= width {
        return value.to_string();
    }
    if width == 0 {
        return String::new();
    }

    let content_width = width.saturating_sub(1);
    let mut truncated = truncate_to_terminal_width(value, content_width);
    truncated.push('…');
    truncated
}
