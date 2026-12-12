use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::layout::content_rows;
use super::{
    SetupColorMode, SetupField, SetupIconSupport, SetupLayout, SetupStep, SetupViewModel,
    setup_layout,
};
use crate::components::{Button, ButtonEmphasis, Scrollbar, Surface};
use crate::{ColorCapability, RenderContext, TundraTheme};

const SAMPLE_APP_IDS: [&str; 2] = ["builtin.explorer", "builtin.settings"];

pub fn setup_render_context(model: &SetupViewModel, context: &RenderContext) -> RenderContext {
    let mut capabilities = context.capabilities;
    capabilities.color = if model.color_mode == SetupColorMode::Full && model.full_color_available {
        ColorCapability::TrueColor
    } else {
        ColorCapability::Ansi
    };
    let theme = model
        .preview_theme
        .clone()
        .unwrap_or_else(|| TundraTheme::from_color_scheme(model.scheme()))
        .with_border_shape(model.border_shape);
    let mut preview = RenderContext::from_theme(&theme, context.motion, capabilities);
    preview.buttons = context.buttons.clone();
    preview.transitions = context.transitions;
    preview
}

pub fn render_setup_content(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let layout = setup_layout(area, model);
    let context = setup_render_context(model, context);
    let theme = context.compatibility_theme();
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, &context);
    render_progress(frame, &layout, model, &context);
    if model.account_open {
        return;
    }
    let heading = match model.step {
        SetupStep::LanguageTime => i18n::tr!("ui-auth-choose-language-time"),
        SetupStep::ThemeFrame => i18n::tr!("ui-auth-choose-theme-frame"),
        SetupStep::IconsMotion => i18n::tr!("ui-auth-choose-icons-motion"),
    };
    render_text(
        frame,
        layout.project(layout.heading),
        heading,
        theme.title_style(),
    );
    let preview = padded(layout.preview, 2);
    Surface::new()
        .background(context.theme.surface)
        .render_frame(frame, layout.project(layout.preview), &context);
    match model.step {
        SetupStep::LanguageTime => {
            render_language_time(frame, &layout, model, &theme, &context);
            render_clock_preview(frame, &layout, preview, model, &context);
        }
        SetupStep::ThemeFrame => {
            render_theme_frame(frame, &layout, model, &theme, &context);
            render_window_preview(frame, &layout, preview, model, &context);
        }
        SetupStep::IconsMotion => {
            render_icons_motion(frame, &layout, model, &theme);
            render_interaction_preview(frame, &layout, preview, model, &context);
        }
    }
    if let Some(track) = layout.viewport.scrollbar {
        Scrollbar::new(
            usize::from(layout.viewport.content.height),
            usize::from(layout.viewport.area.height),
            usize::from(layout.viewport.offset),
        )
        .render_frame(frame, track, &context);
    }

    if let Some(error) = &model.error {
        render_text(
            frame,
            layout.error,
            i18n::tr!("ui-auth-error", error = error),
            theme.error_style(),
        );
    } else if model.saving {
        render_text(
            frame,
            layout.error,
            i18n::tr!("ui-auth-saving"),
            theme.muted_style(),
        );
    } else if let Some(note) = &model.launch_note {
        render_text(frame, layout.error, note.clone(), theme.body_style());
    }
    for (field, label) in [
        (SetupField::Defaults, model.defaults_label()),
        (SetupField::Back, i18n::tr!("ui-auth-touch-back")),
        (SetupField::Next, model.next_label()),
    ] {
        render_option(frame, &theme, model, field, 0, layout.field(field), label);
    }
}

fn render_progress(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let rail = layout.rail;
    Surface::new()
        .background(context.theme.raised)
        .render_frame(frame, layout.project(rail), context);
    let inner = padded(rail, 1);
    let header = context
        .theme
        .filled_style(context.theme.raised)
        .add_modifier(Modifier::BOLD);
    render_text(
        frame,
        layout.project(content_rows(inner, 1, 1)),
        i18n::tr!("ui-auth-first-run-setup"),
        header,
    );
    for step in SetupStep::ALL {
        let index = step.index();
        let current = !model.account_open && step == model.step;
        let complete = model.account_open || model.step_completed(step);
        let background = if current {
            context.theme.selected_row_background()
        } else {
            context.theme.raised
        };
        let foreground = if current || complete {
            context.theme.accent
        } else {
            context.theme.muted
        };
        let mark = if complete && !current {
            "✓".to_owned()
        } else {
            format!("{:02}", index + 1)
        };
        let name = step.name();
        let label = format!(" {mark:2} {name}");
        if let Some(field) = step
            .review_field()
            .filter(|_| complete && !current && !model.account_open)
        {
            let mut theme = context.compatibility_theme();
            theme.foreground = foreground;
            theme.background = background;
            let mut button = Button::new(model.button_id(field, 0), label)
                .with_bracketed_label(false)
                .with_label_alignment(HorizontalAlignment::Left)
                .with_background(background);
            button.set_disabled(!model.field_enabled(field));
            button.set_focused(model.focused_field == field);
            let area = layout.field(field);
            if !area.is_empty() {
                button.render_inline_frame(frame, area, &theme);
            }
        } else {
            render_text(
                frame,
                layout.project(layout.rail_step_row(index)),
                label,
                Style::new().fg(foreground).bg(background),
            );
        }
    }
    if model.create_account {
        let style = if model.account_open {
            Style::new()
                .fg(context.theme.accent)
                .bg(context.theme.selected_row_background())
        } else {
            Style::new()
                .fg(context.theme.muted)
                .bg(context.theme.raised)
        };
        render_text(
            frame,
            layout.project(layout.rail_step_row(SetupStep::ALL.len())),
            format!(" 04 {}", i18n::tr!("ui-auth-account")),
            style,
        );
    }
}

fn render_language_time(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    model: &SetupViewModel,
    theme: &TundraTheme,
    context: &RenderContext,
) {
    render_text(
        frame,
        layout.label(SetupField::Language),
        i18n::tr!("ui-auth-display-language"),
        theme.muted_style(),
    );
    if model.languages.is_empty() {
        render_text(
            frame,
            layout.field(SetupField::Language),
            i18n::tr!("ui-auth-no-languages-available"),
            theme.muted_style(),
        );
    }
    for (index, (&area, language)) in layout
        .options(SetupField::Language)
        .iter()
        .zip(&model.languages)
        .enumerate()
    {
        render_option(
            frame,
            theme,
            model,
            SetupField::Language,
            index,
            area,
            language.label.clone(),
        );
    }
    let label = if model.create_account {
        i18n::tr!("ui-auth-device-timezone")
    } else if model.system_timezone {
        i18n::tr!("ui-auth-timezone")
    } else {
        i18n::tr!("ui-auth-display-timezone")
    };
    render_text(
        frame,
        layout.label(SetupField::Timezone),
        label,
        theme.muted_style(),
    );
    if model.system_timezone || model.timezones.is_empty() {
        let zone = if model.system_timezone {
            i18n::tr!("ui-auth-system-timezone")
        } else {
            i18n::tr!("ui-auth-no-timezones-available")
        };
        render_text(
            frame,
            content_rows(layout.field(SetupField::Timezone), 0, 1),
            zone,
            theme.body_style(),
        );
    }
    for (index, &area) in layout.options(SetupField::Timezone).iter().enumerate() {
        let index = layout.timezone_start + index;
        let timezone = &model.timezones[index];
        let label = if timezone.label == timezone.id {
            timezone.id.clone()
        } else {
            i18n::tr!(
                "ui-auth-timezone-item",
                name = timezone.localized_name(),
                id = timezone.id.as_str()
            )
        };
        render_option(
            frame,
            theme,
            model,
            SetupField::Timezone,
            index,
            area,
            label,
        );
    }
    if let Some(track) = layout.timezone_scrollbar {
        Scrollbar::new(
            model.timezones.len(),
            layout.timezone_visible_rows,
            layout.timezone_start,
        )
        .render_frame(frame, track, context);
    }
}

fn render_theme_frame(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    model: &SetupViewModel,
    theme: &TundraTheme,
    context: &RenderContext,
) {
    render_choices(
        frame,
        layout,
        model,
        theme,
        SetupField::ColorMode,
        i18n::tr!("settings-color-mode"),
        [
            i18n::tr!("settings-color-full"),
            i18n::tr!("settings-color-classic"),
        ],
    );
    let field = SetupField::Theme;
    render_text(
        frame,
        layout.label(field),
        i18n::tr!("ui-auth-full-color-theme"),
        theme.muted_style(),
    );
    let schemes = ascii_assets::color_schemes();
    for (index, &area) in layout.options(field).iter().enumerate() {
        let index = layout.theme_start + index;
        let label = i18n::tr!(format!("color-scheme-{}", schemes[index].id));
        render_option(frame, theme, model, field, index, area, label);
    }
    if let Some(track) = layout.theme_scrollbar {
        Scrollbar::new(schemes.len(), layout.theme_visible_rows, layout.theme_start)
            .render_frame(frame, track, context);
    }
    render_choices(
        frame,
        layout,
        model,
        theme,
        SetupField::Border,
        i18n::tr!("ui-auth-frame-shape"),
        [i18n::tr!("ui-auth-rounded"), i18n::tr!("ui-auth-square")],
    );
}

fn render_icons_motion(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    model: &SetupViewModel,
    theme: &TundraTheme,
) {
    render_choices(
        frame,
        layout,
        model,
        theme,
        SetupField::Icons,
        i18n::tr!("ui-auth-app-icons"),
        [
            i18n::tr!("settings-image-icons"),
            i18n::tr!("settings-ascii-icons"),
        ],
    );
    let reason = match model.icon_support {
        SetupIconSupport::Available
            if model.image_icons && theme.color_capability == ColorCapability::Ansi =>
        {
            Some(i18n::tr!("ui-auth-classic-image-preview"))
        }
        SetupIconSupport::Available => None,
        SetupIconSupport::Unsupported => Some(i18n::tr!("ui-auth-images-unsupported")),
        SetupIconSupport::Unresponsive => Some(i18n::tr!("ui-auth-images-unresponsive")),
    };
    if let Some(reason) = reason {
        render_text(frame, layout.icon_reason, reason, theme.muted_style());
    }
    render_choices(
        frame,
        layout,
        model,
        theme,
        SetupField::Motion,
        i18n::tr!("ui-auth-page-transitions"),
        [
            i18n::tr!("ui-auth-full-motion"),
            i18n::tr!("ui-auth-reduced-motion"),
        ],
    );
}

fn render_choices(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    model: &SetupViewModel,
    theme: &TundraTheme,
    field: SetupField,
    title: String,
    choices: [String; 2],
) {
    render_text(frame, layout.label(field), title, theme.muted_style());
    for (index, (&area, label)) in layout.options(field).iter().zip(choices).enumerate() {
        render_option(frame, theme, model, field, index, area, label);
    }
}

fn render_option(
    frame: &mut Frame<'_>,
    theme: &TundraTheme,
    model: &SetupViewModel,
    field: SetupField,
    index: usize,
    area: Rect,
    label: String,
) {
    if area.is_empty() {
        return;
    }
    let selected = model.option_selected(field, index);
    let heading = if matches!(field, SetupField::Timezone | SetupField::Theme) {
        HorizontalAlignment::Left
    } else {
        HorizontalAlignment::Center
    };
    let mut button = Button::new(model.button_id(field, index), label)
        .with_capture_selected(selected)
        .with_current(selected)
        .with_label_alignment(heading);
    let disabled = !model.option_enabled(field, index);
    button.set_disabled(disabled);
    let action = matches!(
        field,
        SetupField::Defaults | SetupField::Back | SetupField::Next
    );
    button.set_focused(!disabled && model.focused_field == field && (selected || action));
    if field == SetupField::Next {
        button = button.with_emphasis(ButtonEmphasis::Primary);
    }
    button.render_inline_frame(frame, area, theme);
}

fn render_clock_preview(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    preview: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let style = preview_style(context);
    render_text(
        frame,
        layout.project(content_rows(preview, 0, 1)),
        i18n::tr!("ui-auth-clock-preview"),
        style,
    );
    let time = if model.local_time.is_empty() {
        i18n::tr!("ui-auth-time-unavailable")
    } else {
        model.local_time.clone()
    };
    let time_style = style.fg(context.theme.accent).add_modifier(Modifier::BOLD);
    render_text(
        frame,
        layout.project(content_rows(preview, 2, 1)),
        time,
        time_style,
    );
    let zone = if model.system_timezone {
        i18n::tr!("ui-auth-system-timezone")
    } else {
        model.selected_timezone().map_or_else(
            || i18n::tr!("ui-auth-no-timezone-selected"),
            |zone| zone.localized_name().render_current(),
        )
    };
    render_text(
        frame,
        layout.project(content_rows(preview, 4, 1)),
        zone,
        style,
    );
}

fn render_window_preview(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    preview: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let style = preview_style(context);
    render_text(
        frame,
        layout.project(content_rows(preview, 0, 1)),
        i18n::tr!("ui-auth-window-preview"),
        style,
    );
    let window = content_rows(preview, 2, 4);
    if let Some(window) = layout
        .viewport
        .project(window)
        .filter(|rect| rect.width > 2 && rect.height > 2)
    {
        let sample = Surface::new()
            .bordered(true)
            .border_shape(model.border_shape)
            .background(context.theme.canvas)
            .titled(i18n::tr!("ui-auth-window-preview-title"));
        sample.render_frame(frame, window, context);
        let inner = padded(sample.inner(window), 1);
        let theme = context.compatibility_theme();
        render_text(
            frame,
            content_rows(inner, 0, 1),
            i18n::tr!("ui-auth-window-preview-content"),
            theme.body_style(),
        );
        let open = i18n::tr!("ui-auth-window-preview-active");
        let width = (crate::components::terminal_width(&open) as u16 + 2).min(inner.width);
        let action = Rect::new(
            inner.x,
            inner.y + 1,
            width,
            inner.height.saturating_sub(1).min(1),
        );
        render_text(
            frame,
            action,
            format!(" {open}"),
            context.theme.filled_style(context.theme.accent),
        );
    }
    let swatches = layout.project(content_rows(preview, 7, 1));
    if !swatches.is_empty() {
        let colors = [
            context.theme.canvas,
            context.theme.text,
            context.theme.border,
            context.theme.accent,
        ];
        frame.render_widget(
            Paragraph::new(Line::from(
                colors
                    .into_iter()
                    .map(|color| Span::styled("    ", Style::new().bg(color)))
                    .collect::<Vec<_>>(),
            ))
            .style(style),
            swatches,
        );
    }
    let terminal_colors = context.capabilities.terminal_colors;
    let color_text = context.theme.filled_style(context.theme.surface);
    for (row, label, color) in [
        (8, i18n::tr!("settings-border-color"), context.theme.border),
        (9, i18n::tr!("settings-accent-color"), context.theme.accent),
    ] {
        render_text(
            frame,
            layout.project(content_rows(preview, row, 1)),
            format!("{label} {}", terminal_colors.color_code(color, true)),
            color_text,
        );
    }
}

pub fn setup_icon_preview_areas(area: Rect, model: &SetupViewModel) -> [(&'static str, Rect); 2] {
    let layout = setup_layout(area, model);
    icon_preview_tiles(padded(layout.preview, 2)).map(|(id, tile)| {
        let art = layout
            .viewport
            .project(content_rows(tile, 1, 4))
            .unwrap_or_default();
        (id, art)
    })
}

fn icon_preview_tiles(preview: Rect) -> [(&'static str, Rect); 2] {
    let width = preview.width / 2;
    let [first, second] = SAMPLE_APP_IDS;
    [
        (
            first,
            Rect::new(preview.x, preview.y, width, preview.height),
        ),
        (
            second,
            Rect::new(preview.x + width, preview.y, width, preview.height),
        ),
    ]
}

fn render_interaction_preview(
    frame: &mut Frame<'_>,
    layout: &SetupLayout,
    preview: Rect,
    model: &SetupViewModel,
    context: &RenderContext,
) {
    let style = preview_style(context);
    render_text(
        frame,
        layout.project(content_rows(preview, 0, 1)),
        i18n::tr!("ui-auth-app-preview"),
        style,
    );
    for (id, tile) in icon_preview_tiles(preview) {
        if let Some(art) = layout.viewport.project(content_rows(tile, 1, 4))
            && let Some(icon) = model
                .icon_assets
                .as_ref()
                .and_then(|assets| assets.app_icon(id))
        {
            frame.render_widget(
                Paragraph::new(
                    icon.lines()
                        .iter()
                        .map(|text| Line::from(text.as_str()))
                        .collect::<Vec<_>>(),
                )
                .alignment(HorizontalAlignment::Center)
                .style(style),
                art,
            );
        }
        if let Some(app) = app::BUILT_IN_APPLICATIONS.iter().find(|app| app.id == id) {
            frame.render_widget(
                Paragraph::new(app.localized_name().render_current())
                    .alignment(HorizontalAlignment::Center)
                    .style(style),
                layout.project(content_rows(tile, 5, 1)),
            );
        }
    }
    render_text(
        frame,
        layout.project(content_rows(preview, 7, 1)),
        i18n::tr!("ui-auth-motion-preview"),
        style,
    );
    let area = layout.project(content_rows(preview, 8, 1));
    let initial = Span::styled("    ", Style::new().bg(context.theme.border));
    let final_state = Span::styled("    ", Style::new().bg(context.theme.accent));
    let mut states = vec![initial, Span::raw(" → ")];
    if !model.reduced_motion {
        states.extend([
            Span::styled("    ", Style::new().bg(context.theme.accent_soft)),
            Span::raw(" → "),
        ]);
    }
    states.push(final_state);
    frame.render_widget(Paragraph::new(Line::from(states)).style(style), area);
    let description = if model.reduced_motion {
        i18n::tr!("ui-auth-motion-immediate")
    } else {
        i18n::tr!("ui-auth-motion-transition")
    };
    render_text(
        frame,
        layout.project(content_rows(preview, 9, 2)),
        description,
        style,
    );
}

fn render_text(frame: &mut Frame<'_>, area: Rect, text: String, style: Style) {
    if !area.is_empty() {
        frame.render_widget(
            Paragraph::new(text).style(style).wrap(Wrap { trim: false }),
            area,
        );
    }
}

fn padded(area: Rect, space: u16) -> Rect {
    let margin = space.min(area.width / 2);
    Rect::new(
        area.x + margin,
        area.y,
        area.width - margin * 2,
        area.height,
    )
}

fn preview_style(context: &RenderContext) -> Style {
    Style::new()
        .fg(context.theme.muted)
        .bg(context.theme.surface)
}
