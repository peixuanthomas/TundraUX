use super::*;
use crate::components::{
    Button, ButtonEmphasis, DialogLayout, Scrollbar, SidebarWorkspaceLayout, Surface,
};
use crate::{RenderContext, render_editor_overlay};
use ratatui::{
    Frame,
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};

pub fn render_script_contextual(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &ScriptViewModel,
    context: &RenderContext,
) -> ScriptLayout {
    let layout = script_layout(area, model);
    render_script_with_layout(frame, area, model, context, &layout);
    layout
}

pub fn render_script_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &ScriptViewModel,
    context: &RenderContext,
    layout: &ScriptLayout,
) {
    render_script_images_with_layout(
        frame,
        area,
        model,
        context,
        &mut crate::TerminalImageCache::default(),
        &mut crate::TerminalImageCache::default(),
        None,
        layout,
    );
}

pub fn render_script_contextual_with_terminal_images(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &ScriptViewModel,
    context: &RenderContext,
    editor_images: &mut crate::TerminalImageCache,
    output_images: &mut crate::TerminalImageCache,
    picker: Option<&crate::EditorImagePicker>,
) -> ScriptLayout {
    let layout = script_layout(area, model);
    render_script_images_with_layout(
        frame,
        area,
        model,
        context,
        editor_images,
        output_images,
        picker,
        &layout,
    );
    layout
}

pub fn render_script_images_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &ScriptViewModel,
    context: &RenderContext,
    editor_images: &mut crate::TerminalImageCache,
    output_images: &mut crate::TerminalImageCache,
    picker: Option<&crate::EditorImagePicker>,
    layout: &ScriptLayout,
) {
    let theme = context.compatibility_theme();
    let pane_theme = DialogLayout::footer_theme(context);
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, context);
    crate::screens::editor::render_editor_with_terminal_focus(
        frame,
        layout.editor_area,
        &model.decorated_editor(),
        context,
        editor_images,
        picker,
        model.focus == ScriptPane::Source,
        &layout.editor,
    );
    for (pane, rect) in &layout.panes {
        Surface::new()
            .raised(true)
            .titled(format!("  {}", pane.title()))
            .focused(model.focus == *pane)
            .render_frame(frame, *rect, context);
    }
    if !layout.output_area.is_empty() {
        if let Some(output) = &model.output {
            let focused =
                model.focus == ScriptPane::Output && model.output_clipboard.menu.is_none();
            crate::screens::command_line::render_native_terminal_surface_with_images(
                frame,
                layout.output_area,
                output,
                &theme,
                crate::screens::command_line::TerminalSurface {
                    id: "script-output",
                    focused,
                    accepts_controls: focused && model.state.status.is_active(),
                },
                output_images,
                picker.filter(|_| model.output_clipboard.menu.is_none()),
            );
            if model.output_clipboard.menu.is_some() {
                let _ = output_images.take_workspace_images();
            }
            model
                .output_clipboard
                .render(frame, layout.output_area, output, context);
        } else {
            output_images.clear();
            frame.render_widget(
                Paragraph::new(i18n::tr!("script-no-output")).style(pane_theme.muted_style()),
                layout.output_area,
            );
        }
    } else {
        output_images.clear();
    }
    let variables = model.variable_rows();
    for (pane, index, rect) in &layout.rows {
        let selected = match pane {
            ScriptPane::Variables => model.selected_variable == *index,
            ScriptPane::Stack => model.selected_stack == *index,
            ScriptPane::Breakpoints => model.selected_breakpoint == *index,
            _ => false,
        };
        let text = match pane {
            ScriptPane::Variables => variables.get(*index).map(|row| {
                let symbol = if row.variable.children.is_empty() {
                    " "
                } else if model.expanded_variables.contains(&row.key) {
                    "v"
                } else {
                    ">"
                };
                format!(
                    "{}{} {} = {}",
                    "  ".repeat(row.depth),
                    symbol,
                    row.variable.name,
                    row.variable.value
                )
            }),
            ScriptPane::Stack => model.state.stack.get(*index).map(|row| {
                format!(
                    "{} {}:{} {}",
                    row.index,
                    row.name,
                    row.line,
                    row.path
                        .file_name()
                        .unwrap_or(row.path.as_os_str())
                        .to_string_lossy()
                )
            }),
            ScriptPane::Breakpoints => model.state.breakpoints.get(*index).map(|row| {
                format!(
                    "{} {} {} {}",
                    if row.enabled { "[x]" } else { "[ ]" },
                    row.line,
                    if !row.enabled {
                        String::new()
                    } else if row.rejected {
                        i18n::tr!("script-breakpoint-rejected")
                    } else if row.verified {
                        i18n::tr!("script-breakpoint-verified")
                    } else {
                        i18n::tr!("script-breakpoint-unverified")
                    },
                    row.path
                        .file_name()
                        .unwrap_or(row.path.as_os_str())
                        .to_string_lossy()
                )
            }),
            ScriptPane::Expression => layout.expression_lines.get(*index).cloned(),
            _ => None,
        };
        if let Some(text) = text {
            let text = crate::terminal_safe_text(&text).into_owned();
            if *pane == ScriptPane::Expression {
                frame.render_widget(Paragraph::new(text), *rect);
            } else {
                let mut button = Button::new(format!("script.row.{pane:?}.{index}"), text)
                    .with_bracketed_label(false)
                    .with_centered_label(false);
                button.state.focused = selected && model.focus == *pane;
                SidebarWorkspaceLayout::render_workspace_row(
                    frame, &button, *rect, selected, 0, context,
                );
            }
        }
    }
    for (pane, rect) in &layout.tabs {
        Button::new(format!("script.tab.{pane:?}"), pane.title())
            .with_current(model.detail == *pane)
            .render_inline_frame(frame, *rect, &theme);
    }
    for (pane, scrollbar) in &layout.scrollbars {
        let (offset, count, capacity) = match pane {
            ScriptPane::Variables => (
                model.scrolls[pane.index()],
                variables.len(),
                scrollbar.track.height,
            ),
            ScriptPane::Stack => (
                model.scrolls[pane.index()],
                model.state.stack.len(),
                scrollbar.track.height,
            ),
            ScriptPane::Expression => (
                model.scrolls[pane.index()],
                layout.expression_lines.len(),
                scrollbar.track.height,
            ),
            ScriptPane::Breakpoints => (
                model.scrolls[pane.index()],
                model.state.breakpoints.len(),
                scrollbar.track.height,
            ),
            ScriptPane::Output => model.output.as_ref().map_or((0, 0, 0), |output| {
                (
                    output
                        .scrollback_rows
                        .saturating_sub(output.scrollback_offset),
                    output.scrollback_rows + usize::from(output.rows.min(scrollbar.track.height)),
                    output.rows.min(scrollbar.track.height),
                )
            }),
            ScriptPane::Source => (0, 0, 0),
        };
        Scrollbar::new(count, usize::from(capacity), offset).render_frame(
            frame,
            scrollbar.track,
            context,
        );
    }
    primary_action_bar(model.state.status, model.editor.dirty)
        .with_selected(
            model
                .selected_action
                .map(|action| format!("action.{action:?}").into()),
        )
        .render_layout(frame, &layout.action_bar, context);
    for (action, rect) in &layout.actions {
        if rect.is_empty() || primary_actions(model.state.status).contains(action) {
            continue;
        }
        let mut button = Button::new(
            format!("script.action.{action:?}"),
            action.label(model.editor.dirty),
        );
        button.state.disabled = !model.action_enabled(*action);
        button.state.focused = model.selected_action == Some(*action);
        button.emphasis = match action {
            ScriptAction::Stop => ButtonEmphasis::Danger,
            ScriptAction::Run | ScriptAction::Debug | ScriptAction::Continue => {
                ButtonEmphasis::Primary
            }
            _ => ButtonEmphasis::Normal,
        };
        button.render_inline_frame(frame, *rect, &pane_theme);
    }
    crate::components::fill_button_gaps(
        frame.buffer_mut(),
        layout.actions.iter().map(|(_, rect)| *rect),
    );
    if !layout.expression_input.is_empty() {
        let mut input = model
            .expression
            .clone()
            .with_capture_name(i18n::tr!("script-expression"))
            .with_placeholder(i18n::tr!("script-expression-placeholder"));
        input.set_focused(model.focus == ScriptPane::Expression && model.selected_action.is_none());
        input.state.disabled = model.state.status != ScriptStatus::Paused;
        input.render_borderless_frame_with_prefix(
            frame,
            layout.expression_input,
            &DialogLayout::body_theme(context),
            "> ",
        );
    }
    let mut status = model.state.status.label().render_current();
    if let Some(location) = &model.state.location {
        status.push_str(&format!("  {}:{}", location.path.display(), location.line));
    }
    if let Some(code) = model.state.exit_code {
        status.push_str(&format!("  {}", i18n::tr!("script-exit-code", code = code)));
    }
    status = crate::terminal_safe_text(&status).into_owned();
    frame.render_widget(
        Paragraph::new(Line::from(status)).style(
            Style::default()
                .fg(context.theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        layout.status,
    );
}

pub fn render_script_overlay(
    frame: &mut Frame<'_>,
    layout: &ScriptLayout,
    model: &ScriptViewModel,
    context: &RenderContext,
) {
    render_editor_overlay(frame, &layout.editor, &model.editor, context);
}
