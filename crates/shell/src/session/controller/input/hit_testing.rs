use crate::session::overlays::{ShellOverlayCategory, ShellOverlayDescriptor};
use crate::session::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::session) enum DragDirection {
    Up,
    Down,
    Left,
    Right,
}

impl DragDirection {
    pub(in crate::session) const fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }
}
pub(in crate::session) fn build_shell_hit_map(
    state: &ShellSession,
    frame_layout: &ui::TemplateLayout,
    content: ui::ContentArea<'_>,
    notification_model: Option<&ui::NotificationViewModel>,
    overlay_descriptor: Option<&ShellOverlayDescriptor>,
) -> ShellHitMap {
    use ui::ContentArea;
    let content_screen = state.content_screen();
    let terminal_area = frame_layout.bounds;
    let terminal_size = (terminal_area.width, terminal_area.height);
    let modal_area = frame_layout.modal_area();
    let (width, height) = (modal_area.width, modal_area.height);
    let mut regions = Vec::new();
    let main = frame_layout.main;
    let page_component = match content_screen {
        ShellScreen::Home
        | ShellScreen::Explorer
        | ShellScreen::Launcher
        | ShellScreen::Diagnostics
        | ShellScreen::SystemStatus
            if frame_layout.is_compact() =>
        {
            ShellComponent::CompactHome
        }
        ShellScreen::Clock => ShellComponent::Clock,
        screen => crate::session::navigation::screen_focus(screen),
    };
    if content_screen != ShellScreen::FirstRunSetup {
        let layer = if page_component == ShellComponent::CompactHome {
            ShellHitLayer::ShellChrome
        } else {
            ShellHitLayer::AppContent
        };
        regions.push(ShellHitRegion::new(page_component, main, layer));
    }
    match content {
        ContentArea::Wizard(model) => {
            regions.extend(setup_hit_regions(frame_layout.wizard(model), model))
        }
        ContentArea::Grid(model) if !frame_layout.is_compact() => {
            if let Some(area) = frame_layout.grid(model).edit_area() {
                regions.push(ShellHitRegion::new(
                    ShellComponent::HomeEdit,
                    area,
                    ShellHitLayer::AppContent,
                ));
            }
        }
        ContentArea::Clock(model) => {
            let layout = frame_layout.clock(model);
            if layout.panel.width > 0 && layout.panel.height > 0 {
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockEntryList,
                    area: layout.panel,
                    layer: ShellHitLayer::AppContent,
                });
            }
            if layout.new_button.width > 0 && layout.new_button.height > 0 {
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockNewButton,
                    area: layout.new_button,
                    layer: ShellHitLayer::AppContent,
                });
            }
            regions.extend(layout.entry_rows.iter().map(|row| ShellHitRegion {
                component: ShellComponent::ClockEntryList,
                area: row.area,
                layer: ShellHitLayer::AppContent,
            }));
            if let Some(dialog) = &layout.create_dialog {
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockCreateDialog,
                    area: dialog.dialog,
                    layer: ShellHitLayer::AppOverlay,
                });
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockCreateInput,
                    area: dialog.input,
                    layer: ShellHitLayer::AppOverlay,
                });
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockCreateAlarmButton,
                    area: dialog.create_alarm,
                    layer: ShellHitLayer::AppOverlay,
                });
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockCreateCountdownButton,
                    area: dialog.create_countdown,
                    layer: ShellHitLayer::AppOverlay,
                });
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockCreateCancelButton,
                    area: dialog.cancel,
                    layer: ShellHitLayer::AppOverlay,
                });
            }
        }
        _ => {}
    }
    if !frame_layout.is_compact() {
        if let Some(area) = frame_layout.status_message {
            regions.push(ShellHitRegion {
                component: ShellComponent::StatusBar,
                area,
                layer: ShellHitLayer::ShellChrome,
            });
        }
        if clock_button_active_for_screen(content_screen)
            && let Some(button) = frame_layout.time_button
        {
            if button.width > 0 && button.height > 0 {
                regions.push(ShellHitRegion {
                    component: ShellComponent::ClockButton,
                    area: button,
                    layer: ShellHitLayer::ShellChrome,
                });
            }
        }
    }

    if let Some(area) = frame_layout
        .back_button
        .filter(|_| frame_layout.back_action.is_some())
    {
        regions.push(ShellHitRegion {
            component: ShellComponent::BackButton,
            area,
            layer: ShellHitLayer::ShellChrome,
        });
    }
    if let Some(area) = frame_layout.help_button {
        regions.push(ShellHitRegion {
            component: ShellComponent::HelpButton,
            area,
            layer: ShellHitLayer::ShellChrome,
        });
    }

    if !frame_layout.title.is_empty() {
        regions.push(ShellHitRegion {
            component: ShellComponent::TopBar,
            area: frame_layout.title,
            layer: ShellHitLayer::ShellChrome,
        });
    }

    let overlay_interaction_ready = state.overlay_interaction_ready;
    let generic_context_popup_visible = overlay_descriptor.is_some_and(|overlay| {
        overlay.category == ShellOverlayCategory::ContextPopup
            && overlay.component() == Some(ShellComponent::ContextMenu)
    });
    if !overlay_interaction_ready {
        let clock_create_active = overlay_descriptor.and_then(ShellOverlayDescriptor::component)
            == Some(ShellComponent::ClockCreateInput);
        regions.retain(|region| {
            region.layer != ShellHitLayer::AppOverlay
                || (clock_create_active
                    && matches!(
                        region.component,
                        ShellComponent::ClockCreateDialog
                            | ShellComponent::ClockCreateInput
                            | ShellComponent::ClockCreateAlarmButton
                            | ShellComponent::ClockCreateCountdownButton
                            | ShellComponent::ClockCreateCancelButton
                    ))
        });
    }

    if overlay_interaction_ready
        && generic_context_popup_visible
        && let Some(popup) = state.pages.common.active_popup
    {
        regions.push(ShellHitRegion {
            component: ShellComponent::ContextMenu,
            area: match content {
                ContentArea::Directory(model) => frame_layout
                    .directory(model)
                    .overlay
                    .as_ref()
                    .map(|o| o.area),
                _ => None,
            }
            .unwrap_or_else(|| popup_rect(terminal_size, popup.anchor)),
            layer: ShellHitLayer::AppOverlay,
        });
    }

    if state.active_screen() == ShellScreen::ExitConfirm && overlay_interaction_ready {
        regions.push(ShellHitRegion {
            component: ShellComponent::ExitDialog,
            area: centered_rect(modal_area, width.min(46), height.min(7)),
            layer: ShellHitLayer::ShellModal,
        });
    }

    if state.time_sync_dialog_visible && overlay_interaction_ready {
        regions.push(ShellHitRegion {
            component: ShellComponent::TimeSyncDialog,
            area: centered_rect(modal_area, width.min(34), height.min(5)),
            layer: ShellHitLayer::ShellModal,
        });
    }

    if overlay_interaction_ready
        && let (Some(component), Some(model)) = (
            state
                .notification_active_modal_component()
                .or(state.help_open.then_some(ShellComponent::HelpDialog)),
            notification_model,
        )
        && let Some(area) = ui::notification_layout(modal_area, model).area()
    {
        regions.push(ShellHitRegion {
            component,
            area,
            layer: ShellHitLayer::ShellModal,
        });
    }

    let active_component = overlay_descriptor.and_then(ShellOverlayDescriptor::component);
    if active_component == Some(ShellComponent::FirstRunGuide) {
        regions.retain(|region| {
            matches!(
                region.component,
                ShellComponent::TopBar
                    | ShellComponent::BackButton
                    | ShellComponent::StatusBar
                    | ShellComponent::ClockButton
            )
        });
        regions.push(ShellHitRegion::new(
            ShellComponent::FirstRunGuide,
            ui::first_run_guide_close(frame_layout.main).area,
            ShellHitLayer::ShellModal,
        ));
    }
    regions.retain(|region| {
        !matches!(
            region.layer,
            ShellHitLayer::AppOverlay | ShellHitLayer::ShellModal
        ) || Some(region.component) == active_component
            || (active_component == Some(ShellComponent::ClockCreateInput)
                && matches!(
                    region.component,
                    ShellComponent::ClockCreateDialog
                        | ShellComponent::ClockCreateAlarmButton
                        | ShellComponent::ClockCreateCountdownButton
                        | ShellComponent::ClockCreateCancelButton
                ))
    });

    if let Some(descriptor) = overlay_descriptor
        && descriptor.category != ShellOverlayCategory::ShellModal
        && let Some(component) = descriptor.component()
        && !generic_context_popup_visible
        && page_component != ShellComponent::CompactHome
    {
        let surface = frame_layout.overlay_area(content, descriptor.kind);
        let layer = ShellHitLayer::AppOverlay;
        if let Some(surface) = surface.filter(|surface| !surface.is_empty())
            && !regions.iter().any(|region| {
                region.area == surface
                    && region.layer == layer
                    && (region.component == component
                        || (component == ShellComponent::ClockCreateInput
                            && region.component == ShellComponent::ClockCreateDialog))
            })
        {
            regions.push(ShellHitRegion {
                component,
                area: surface,
                layer,
            });
        }
    }

    ShellHitMap::new(terminal_size, state.hit_map_generation, regions)
}

pub(in crate::session) const SETUP_FIELDS: [ui::SetupField; 12] = {
    use ui::SetupField::*;
    [
        ReviewLanguageTime,
        ReviewThemeFrame,
        Language,
        Timezone,
        ColorMode,
        Theme,
        Border,
        Icons,
        Motion,
        Defaults,
        Back,
        Next,
    ]
};

fn setup_hit_regions(layout: &ui::SetupLayout, model: &ui::SetupViewModel) -> Vec<ShellHitRegion> {
    let mut regions = Vec::new();
    for field in SETUP_FIELDS {
        let start = setup_list_start(layout, field);
        for (index, &area) in layout.options(field).iter().enumerate() {
            if !area.is_empty() && model.option_enabled(field, start + index) {
                regions.push(ShellHitRegion {
                    component: setup_component_for_field(field),
                    area,
                    layer: ShellHitLayer::AppContent,
                });
            }
        }
    }
    regions
}

pub(in crate::session) fn setup_option_at(
    layout: &ui::SetupLayout,
    field: ui::SetupField,
    point: CellPosition,
) -> Option<(usize, Rect)> {
    let (index, &area) = layout
        .options(field)
        .iter()
        .enumerate()
        .find(|(_, area)| rect_contains(**area, point))?;
    Some((index + setup_list_start(layout, field), area))
}

pub(in crate::session) fn setup_list_start(
    layout: &ui::SetupLayout,
    field: ui::SetupField,
) -> usize {
    match field {
        ui::SetupField::Timezone => layout.timezone_start,
        ui::SetupField::Theme => layout.theme_start,
        _ => 0,
    }
}

pub(in crate::session) fn setup_field_for_component(
    component: ShellComponent,
) -> Option<ui::SetupField> {
    SETUP_FIELDS
        .into_iter()
        .find(|field| setup_component_for_field(*field) == component)
}

pub(in crate::session) fn setup_component_for_field(field: ui::SetupField) -> ShellComponent {
    match field {
        ui::SetupField::ReviewLanguageTime => ShellComponent::SetupReviewLanguageTime,
        ui::SetupField::ReviewThemeFrame => ShellComponent::SetupReviewThemeFrame,
        ui::SetupField::Language => ShellComponent::SetupLanguage,
        ui::SetupField::Timezone => ShellComponent::SetupTimezone,
        ui::SetupField::ColorMode => ShellComponent::SetupColorMode,
        ui::SetupField::Theme => ShellComponent::SetupTheme,
        ui::SetupField::Border => ShellComponent::SetupBorder,
        ui::SetupField::Icons => ShellComponent::SetupIcons,
        ui::SetupField::Motion => ShellComponent::SetupMotion,
        ui::SetupField::Defaults => ShellComponent::SetupDefaults,
        ui::SetupField::Back => ShellComponent::SetupBack,
        ui::SetupField::Next => ShellComponent::SetupNext,
    }
}

pub(in crate::session) fn setup_language_code_at(
    options: &[app::SetupLanguageOption],
    index: usize,
) -> Option<String> {
    options
        .get(index)
        .or_else(|| options.first())
        .map(|option| option.code.clone())
}

pub(in crate::session) fn setup_timezone_id_at(
    options: &[app::SetupTimezoneOption],
    index: usize,
) -> Option<String> {
    options
        .get(index)
        .or_else(|| options.first())
        .map(|option| option.id.clone())
}

pub(in crate::session) fn popup_rect(terminal_size: CellPosition, anchor: CellPosition) -> Rect {
    let width = terminal_size.0.min(24);
    let height = terminal_size.1.min(5);
    let x = anchor.0.min(terminal_size.0.saturating_sub(width));
    let y = anchor.1.min(terminal_size.1.saturating_sub(height));

    Rect::new(x, y, width, height)
}

pub(in crate::session) fn target_route(target: Option<ShellComponent>) -> RoutedTarget {
    target.map_or(RoutedTarget::None, RoutedTarget::Component)
}

pub(in crate::session) fn rect_contains(rect: Rect, coordinates: CellPosition) -> bool {
    let (x, y) = coordinates;
    x >= rect.x
        && x < rect.x.saturating_add(rect.width)
        && y >= rect.y
        && y < rect.y.saturating_add(rect.height)
}

pub(in crate::session) fn drag_direction_between(
    previous: CellPosition,
    current: CellPosition,
) -> Option<DragDirection> {
    let delta_x = current.0 as i32 - previous.0 as i32;
    let delta_y = current.1 as i32 - previous.1 as i32;

    if delta_x == 0 && delta_y == 0 {
        return None;
    }

    if delta_x.abs() >= delta_y.abs() {
        if delta_x > 0 {
            Some(DragDirection::Right)
        } else {
            Some(DragDirection::Left)
        }
    } else if delta_y > 0 {
        Some(DragDirection::Down)
    } else {
        Some(DragDirection::Up)
    }
}
