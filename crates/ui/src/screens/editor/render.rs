use super::document::*;
use super::*;
use crate::RenderContext;
use crate::components::{
    BigText, Button, ButtonEmphasis, DialogLayout, List, ListItem, Scrollbar, ScrollbarOrientation,
    Surface, terminal_width,
};
use ratatui::layout::HorizontalAlignment;

/// Render only the editor's main area. Shell chrome remains the caller's responsibility.
pub fn render_editor(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    theme: &TundraTheme,
) -> EditorLayout {
    let context = RenderContext::from_theme(theme, Default::default(), Default::default());
    render_editor_contextual(frame, area, model, &context)
}

pub fn render_editor_contextual(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    context: &RenderContext,
) -> EditorLayout {
    let layout = editor_layout(area, model);
    render_editor_with_layout(frame, area, model, context, &layout);
    layout
}

pub fn render_editor_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    context: &RenderContext,
    layout: &EditorLayout,
) {
    render_editor_images_with_layout(
        frame,
        area,
        model,
        context,
        &mut crate::TerminalImageCache::default(),
        None,
        layout,
    );
}

pub fn render_editor_contextual_with_terminal_images(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    context: &RenderContext,
    images: &mut crate::TerminalImageCache,
    picker: Option<&crate::EditorImagePicker>,
) -> EditorLayout {
    let layout = editor_layout(area, model);
    render_editor_images_with_layout(frame, area, model, context, images, picker, &layout);
    layout
}

pub fn render_editor_images_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    context: &RenderContext,
    images: &mut crate::TerminalImageCache,
    picker: Option<&crate::EditorImagePicker>,
    layout: &EditorLayout,
) {
    render_editor_with_terminal_focus(frame, area, model, context, images, picker, true, layout);
}

pub(crate) fn render_editor_with_terminal_focus(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &EditorViewModel,
    context: &RenderContext,
    images: &mut crate::TerminalImageCache,
    picker: Option<&crate::EditorImagePicker>,
    terminal_focused: bool,
    layout: &EditorLayout,
) {
    let theme = &context.compatibility_theme();
    frame.render_widget(Clear, area);
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, context);
    if super::video::render(frame, layout, model, context, images, picker)
        || super::pdf::render(frame, layout, model, context, images, picker)
    {
        return;
    }
    if let Some(terminal) = &model.vim_terminal {
        let mut vim_toggle = Button::new("editor.vim-toggle", i18n::tr!("ui-editor-vim-enabled"))
            .with_bracketed_label(false)
            .with_rainbow_label(context.motion.now);
        vim_toggle.state.selected = true;
        vim_toggle.render_inline_frame(frame, layout.vim_toggle, theme);
        crate::screens::command_line::render_native_terminal_snapshot_with_images(
            frame,
            layout.canvas,
            terminal,
            theme,
            terminal_focused,
            images,
            picker,
        );
        return;
    }
    render_menu_bar(frame, layout, model, context);
    render_toolbar(frame, layout, model, theme, context);
    render_search_bar(frame, layout, model, theme);
    render_canvas(frame, layout, model, theme, context);
    super::picture::render(frame, layout, model, context, images, picker);
    render_status_bar(frame, layout, model, context);
}

fn render_search_bar(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    theme: &TundraTheme,
) {
    use EditorSearchControl::*;
    let Some(search) = &model.search_bar else {
        return;
    };
    for (control, area) in &layout.search_items {
        let focused = search.focus == Some(*control);
        match control {
            Query | Replacement => {
                let mut input = if *control == Query {
                    search.query.clone()
                } else {
                    search.replacement.clone()
                };
                input.set_focused(focused);
                input = input.with_capture_name(editor_search_label(*control));
                input.render_borderless_frame_with_prefix(
                    frame,
                    *area,
                    theme,
                    &format!(" {}: ", editor_search_label(*control)),
                );
            }
            _ => {
                let checked = match control {
                    MatchCase => Some(search.options.case_sensitive),
                    WholeWord => Some(search.options.whole_word),
                    Regex => Some(search.options.regex),
                    _ => None,
                };
                let label = format!(
                    "{}{}",
                    checked.map_or(String::new(), |checked| if checked {
                        "[x] "
                    } else {
                        "[ ] "
                    }
                    .into()),
                    editor_search_label(*control)
                );
                render_editor_button(
                    frame,
                    *area,
                    format!("editor.search.{control:?}"),
                    label,
                    focused,
                    model.read_only && matches!(control, Replace | ReplaceAll),
                    theme,
                );
            }
        }
    }
}

pub fn render_editor_overlay(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    context: &RenderContext,
) {
    if let (Some(form), Some(jump)) = (
        model.pdf.as_ref().and_then(|pdf| pdf.jump.as_ref()),
        &layout.pdf_jump,
    ) {
        form.render_in(frame, jump, context);
        return;
    }
    if let (Some(install), Some(geometry)) = (&model.vim_install, layout.vim_install) {
        super::vim_install::render(frame, geometry, install, context);
        return;
    }
    render_menu_popup(frame, layout, model, context);
    render_quick_menu(frame, layout, context);
    if let (Some(settings_layout), Some(settings)) = (&layout.settings, &model.settings) {
        settings
            .dialog()
            .render_in(frame, &settings_layout.form, context);
    }
    if let (Some(form), Some(config)) = (&model.config_form, &layout.config_form) {
        crate::render_management_overlay_with_layout(frame, layout.area, form, context, config);
    }
}

fn render_menu_bar(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    context: &RenderContext,
) {
    if layout.menu_bar.is_empty() {
        return;
    }
    Surface::new().render_frame(frame, layout.menu_bar, context);
    let menu_theme = &DialogLayout::body_theme(context);
    for item in &layout.menus {
        let active = model.open_menu == Some(item.menu)
            || (model.focus == EditorFocus::MenuBar && model.selected_menu == item.menu);
        render_editor_button(
            frame,
            item.area,
            format!("editor.menu.{:?}", item.menu),
            menu_bar_label(item.menu),
            active,
            false,
            menu_theme,
        );
    }
    for item in &layout.modes {
        Button::new(
            format!("editor.mode.{:?}", item.mode),
            format!(" {} ", mode_label(item.mode)),
        )
        .with_current(item.mode == model.mode)
        .render_inline_frame(frame, item.area, menu_theme);
    }
    let mut start = layout
        .menus
        .last()
        .map_or(layout.menu_bar.x, |item| item.area.right());
    if let Some(reading) = model.markdown_reading
        && !layout.markdown_reading_toggle.is_empty()
    {
        let mut button = Button::new(
            "editor.markdown-reading-toggle",
            markdown_reading_label(reading),
        )
        .with_current(reading);
        button.set_focused(model.focus == EditorFocus::MarkdownReadingToggle);
        button.render_inline_frame(frame, layout.markdown_reading_toggle, menu_theme);
        start = layout.markdown_reading_toggle.right();
    }
    let mut title = model
        .status_message
        .clone()
        .unwrap_or_else(|| model.file_name.clone());
    if model.read_only {
        title = i18n::tr!("ui-editor-read-only-title", title = model.file_name.clone());
        if model
            .read_window
            .is_some_and(|window| window.start_byte > 0)
        {
            title = i18n::tr!("ui-editor-tail-title", title = title);
        }
    }
    if model.dirty {
        title.push_str(" *");
    }
    frame.render_widget(
        Paragraph::new(terminal_safe_text(&title).into_owned())
            .alignment(HorizontalAlignment::Right)
            .style(menu_theme.muted_style()),
        Rect::new(
            start,
            layout.menu_bar.y,
            layout.vim_toggle.x.saturating_sub(start),
            layout.menu_bar.height,
        ),
    );
    if model.vim_available {
        let mut vim_toggle = Button::new("editor.vim-toggle", vim_mode_label(model.vim_mode))
            .with_bracketed_label(false);
        vim_toggle.state.selected = model.vim_mode.is_some();
        if model.vim_mode.is_some() {
            vim_toggle = vim_toggle.with_rainbow_label(context.motion.now);
        }
        vim_toggle.render_inline_frame(frame, layout.vim_toggle, menu_theme);
    }
}

fn render_menu_popup(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    context: &RenderContext,
) {
    let Some(area) = layout.menu_popup else {
        return;
    };
    frame.render_widget(Clear, area);
    Surface::new()
        .raised(true)
        .render_frame(frame, area, context);
    let Some(first) = layout.menu_items.first() else {
        return;
    };
    let list_area = Rect::new(
        first.area.x,
        first.area.y,
        first.area.width,
        u16::try_from(layout.menu_items.len()).unwrap_or(u16::MAX),
    );
    let items = layout
        .menu_items
        .iter()
        .map(|item| {
            ListItem::new(
                format!("editor.menu.action.{:?}", item.action),
                menu_action_label(item.action),
            )
            .disabled(!item.enabled)
        })
        .collect();
    let mut list = List::new("editor.menu.actions", items).with_background(context.theme.raised);
    let first = model
        .selected_menu_action
        .saturating_add(1)
        .saturating_sub(layout.menu_items.len());
    list.set_selected(Some(model.selected_menu_action.saturating_sub(first)));
    list.set_focused(model.focus == EditorFocus::MenuBar);
    list.render_borderless_with_context(list_area, frame.buffer_mut(), context);
    if let Some(track) = layout.menu_scrollbar
        && let Some(menu) = model.open_menu
    {
        Scrollbar::new(
            editor_menu_actions(menu).len(),
            layout.menu_items.len(),
            first,
        )
        .render_frame(frame, track, context);
    }
}

fn render_quick_menu(frame: &mut Frame<'_>, layout: &EditorLayout, context: &RenderContext) {
    let Some(area) = layout.quick_menu_popup else {
        return;
    };
    frame.render_widget(Clear, area);
    Surface::new()
        .raised(true)
        .render_frame(frame, area, context);

    for item in &layout.quick_menu_items {
        let mut item_theme = context.compatibility_theme();
        if matches!(item.action, EditorQuickAction::Heading(_)) {
            item_theme.foreground = item_theme.accent_color;
        }
        let mut button = Button::new(
            format!("editor.quick.{:?}", item.action),
            quick_action_label(item.action),
        )
        .with_background(context.theme.raised);
        button.state.selected = matches!(item.action, EditorQuickAction::Heading(_));
        button.set_disabled(!item.enabled);
        button.render_borderless_frame(frame, item.area, &item_theme);
    }
}

fn render_toolbar(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    theme: &TundraTheme,
    context: &RenderContext,
) {
    if layout.toolbar.is_empty() {
        return;
    }
    Surface::new()
        .raised(true)
        .render_frame(frame, layout.toolbar, context);
    for item in &layout.toolbar_items {
        let active = model.toolbar.is_active(item.action);
        let selected = model.selected_toolbar_action == Some(item.action)
            && model.focus == EditorFocus::Toolbar;
        let mut button = Button::new(
            format!("editor.toolbar.{:?}", item.action),
            toolbar_label(item.action),
        )
        .with_current(active);
        if matches!(item.action, EditorToolbarAction::Save) {
            button = button.with_emphasis(ButtonEmphasis::Primary);
        }
        button.set_focused(selected);
        button.set_disabled(!item.enabled);
        button.render_inline_frame(frame, item.area, theme);
    }
}

fn render_editor_button(
    frame: &mut Frame<'_>,
    area: Rect,
    id: impl Into<crate::components::ComponentId>,
    label: impl Into<String>,
    selected: bool,
    disabled: bool,
    theme: &TundraTheme,
) {
    let mut button = Button::new(id, label).with_bracketed_label(false);
    button.state.selected = selected;
    button.set_disabled(disabled);
    button.render_inline_frame(frame, area, theme);
}

fn render_canvas(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    theme: &TundraTheme,
    context: &RenderContext,
) {
    if layout.canvas_panel.is_empty() {
        return;
    }
    let canvas_theme = TundraTheme {
        background: context.theme.editor_canvas,
        ..theme.clone()
    };
    let canvas_context = RenderContext {
        theme: crate::ThemeTokens {
            surface: context.theme.editor_canvas,
            ..context.theme
        },
        ..context.clone()
    };
    if layout.canvas_framed {
        let mut title = model.file_name.clone();
        if model.dirty {
            title.push_str(" *");
        }
        if model.read_only {
            title = i18n::tr!("ui-editor-read-only-title", title = title);
        }
        if model
            .read_window
            .is_some_and(|window| window.start_byte > 0)
        {
            title = i18n::tr!("ui-editor-tail-title", title = title);
        }
        let title = terminal_safe_text(&title).into_owned();
        Surface::new().titled(title).bordered(true).render_frame(
            frame,
            layout.canvas_panel,
            &canvas_context,
        );
    } else {
        frame.render_widget(
            Paragraph::new("").style(canvas_theme.body_style()),
            layout.canvas_panel,
        );
    }
    if layout.canvas.is_empty() {
        return;
    }
    if layout.read_only_layout_pending {
        let canvas = layout.canvas;
        let area = Rect::new(canvas.x, canvas.y + canvas.height / 2, canvas.width, 1);
        frame.render_widget(
            Paragraph::new(i18n::tr!("shell-loading-document"))
                .style(canvas_theme.body_style())
                .alignment(HorizontalAlignment::Center),
            area,
        );
        return;
    }
    crate::automation::control(
        "editor.document",
        "textbox",
        &model.file_name,
        layout.canvas,
        crate::components::ComponentState {
            focused: model.focus == EditorFocus::Canvas,
            selected: model.selection.is_some()
                || model.rich_selection.is_some()
                || model.selection_offsets.is_some(),
            ..Default::default()
        },
        if model.markdown_reading == Some(true) {
            &["click", "drag", "key", "scroll"]
        } else if model.read_only {
            &["click", "key", "scroll"]
        } else {
            &["click", "drag", "text", "key", "scroll"]
        },
    );

    for line_layout in &layout.line_areas {
        if layout.gutter.width >= 2 {
            use document_engine::line_changes::LineChange;
            use ratatui::style::Color;
            let wrapped = model
                .wrap_layout
                .as_ref()
                .and_then(|layout| layout.row(line_layout.document_line));
            let logical_line = wrapped
                .as_ref()
                .map_or(line_layout.document_line, |row| row.logical_line);
            let marker = model
                .line_markers
                .get(logical_line)
                .copied()
                .unwrap_or_default();
            let color = match marker.change {
                LineChange::Unchanged => theme.muted,
                LineChange::Added => Color::Green,
                LineChange::Modified => Color::Yellow,
            };
            let script_width = if model.script_breakpoints.is_some() {
                2
            } else {
                0
            };
            let number_width = usize::from(layout.gutter.width.saturating_sub(2 + script_width));
            let number = if wrapped.as_ref().is_some_and(|row| row.continuation) {
                format!("{:>number_width$}", "↪")
            } else {
                format!("{:>number_width$}", logical_line + 1)
            };
            let deletion = match (marker.deleted_before > 0, marker.deleted_after > 0) {
                (true, true) => "↕",
                (true, false) => "▔",
                (false, true) => "▁",
                _ => " ",
            };
            let mut spans = Vec::new();
            if let Some(breakpoints) = &model.script_breakpoints {
                let first_row = wrapped.as_ref().is_none_or(|row| !row.continuation);
                let breakpoint = breakpoints
                    .iter()
                    .find(|point| point.line == logical_line + 1);
                let symbol = if !first_row {
                    " "
                } else {
                    match breakpoint {
                        Some(point) if !point.enabled => ".",
                        Some(point) if point.rejected => "!",
                        Some(point) if point.verified => "B",
                        Some(_) => "?",
                        None => " ",
                    }
                };
                spans.push(Span::styled(
                    symbol,
                    Style::default().fg(match breakpoint {
                        Some(point) if !point.enabled => context.theme.muted,
                        Some(point) if point.rejected => context.theme.danger,
                        Some(point) if !point.verified => context.theme.warning,
                        _ => context.theme.accent,
                    }),
                ));
                spans.push(Span::styled(
                    if first_row && model.script_execution_line == Some(logical_line + 1) {
                        ">"
                    } else {
                        " "
                    },
                    Style::default()
                        .fg(context.theme.accent)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            spans.extend([
                Span::styled(number, Style::default().fg(color)),
                Span::styled(
                    deletion,
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                ),
                Span::raw(" "),
            ]);
            frame.render_widget(
                Paragraph::new(Line::from(spans)).style(canvas_theme.body_style()),
                Rect::new(layout.gutter.x, line_layout.area.y, layout.gutter.width, 1),
            );
        }
        let relative_line = line_layout
            .document_line
            .saturating_sub(layout.prepared_start);
        let Some(display_line) = layout.prepared_lines.get(relative_line) else {
            continue;
        };
        let reading = model.canvas_read_only();
        match display_line.role {
            DisplayLineRole::HeadingTop(level) => {
                let has_visible_bottom = layout
                    .prepared_lines
                    .get(relative_line.saturating_add(1))
                    .is_some_and(|line| {
                        line.block_index == display_line.block_index
                            && matches!(line.role, DisplayLineRole::HeadingBottom(bottom_level) if bottom_level == level)
                    });
                if has_visible_bottom
                    && line_layout.area.bottom() < layout.canvas.bottom()
                    && !(reading && model.rich_selection.is_some_and(|range| !range.is_empty()))
                {
                    let text = display_line
                        .runs
                        .iter()
                        .map(|run| terminal_safe_text(run.text.resolve(model.source.as_deref())))
                        .collect::<String>();
                    frame.render_widget(
                        BigText::new(&text, level, theme.foreground),
                        Rect::new(
                            line_layout.area.x,
                            line_layout.area.y,
                            line_layout.area.width,
                            2,
                        ),
                    );
                    continue;
                }
                if !reading {
                    continue;
                }
            }
            DisplayLineRole::HeadingBottom(_) if !reading || relative_line > 0 => continue,
            DisplayLineRole::HeadingBottom(_) => {}
            DisplayLineRole::Picture { .. } => continue,
            DisplayLineRole::Normal => {}
        }
        let line = styled_line(
            display_line,
            line_layout.document_line,
            layout,
            model,
            &canvas_theme,
            usize::from(layout.canvas.width),
        );
        frame.render_widget(
            Paragraph::new(line)
                .alignment(HorizontalAlignment::Left)
                .style(canvas_theme.body_style()),
            line_layout.area,
        );
    }

    if let Some(scrollbar) = layout.vertical_scrollbar {
        Scrollbar::new(
            layout.document_line_count,
            layout.visible_capacity,
            layout.visible_start,
        )
        .render_frame(frame, scrollbar.track, &canvas_context);
    }

    if let Some(scrollbar) = layout.horizontal_scrollbar {
        Scrollbar::new(
            layout.horizontal_content_width,
            usize::from(layout.canvas.width),
            layout.horizontal_scroll,
        )
        .orientation(ScrollbarOrientation::HorizontalBottom)
        .render_frame(frame, scrollbar.track, &canvas_context);
    }

    if model.focus == EditorFocus::Canvas
        && model.markdown_reading != Some(true)
        && let Some(cursor) = effective_cursor(layout, model)
        && cursor.line >= layout.visible_start
        && cursor.line < layout.visible_start.saturating_add(layout.visible_capacity)
    {
        let horizontal_scroll = layout
            .prepared_lines
            .get(cursor.line.saturating_sub(layout.prepared_start))
            .filter(|line| (model.mode == EditorMode::Source && !model.soft_wrap) || line.no_wrap)
            .map_or(0, |_| layout.horizontal_scroll);
        if cursor.column >= horizontal_scroll
            && cursor.column.saturating_sub(horizontal_scroll) < usize::from(layout.canvas.width)
        {
            let cursor_column = cursor.column - horizontal_scroll;
            frame.set_cursor_position((
                layout.canvas.x.saturating_add(to_u16(cursor_column)),
                layout
                    .canvas
                    .y
                    .saturating_add(to_u16(cursor.line.saturating_sub(layout.visible_start))),
            ));
        }
    }
}

fn render_status_bar(
    frame: &mut Frame<'_>,
    layout: &EditorLayout,
    model: &EditorViewModel,
    context: &RenderContext,
) {
    if layout.status_bar.is_empty() {
        return;
    }
    let style = Style::default()
        .fg(context.theme.muted)
        .bg(context.theme.surface);
    frame.render_widget(Paragraph::new("").style(style), layout.status_bar);
    let status_theme = DialogLayout::body_theme(context);
    for (index, item) in layout.status_items.iter().enumerate() {
        let label = model
            .status_actions
            .iter()
            .find(|(action, _)| *action == item.action)
            .map_or("", |(_, label)| label.as_str());
        render_editor_button(
            frame,
            item.area,
            format!("editor.status.{:?}", item.action),
            format!(" {} ", terminal_safe_text(label)),
            model.focus == EditorFocus::StatusBar && model.selected_menu_action == index,
            !item.enabled,
            &status_theme,
        );
    }
    let start = layout
        .status_items
        .last()
        .map_or(layout.status_bar.x, |item| item.area.right());
    let right_edge = if layout.reload_button.is_empty() {
        layout.status_bar.right()
    } else {
        layout.reload_button.x.saturating_sub(1)
    };
    let remaining = right_edge.saturating_sub(start);
    let has_action = |action| layout.status_items.iter().any(|item| item.action == action);
    let mut status = Vec::new();
    if model.markdown_reading != Some(true)
        && (model.cursor.is_none() || !has_action(EditorMenuAction::GoToLine))
    {
        let cursor = if model.soft_wrap {
            model.cursor
        } else {
            effective_cursor(layout, model)
        }
        .unwrap_or_default();
        status.push(format!("{}:{}", cursor.line + 1, cursor.column + 1));
    }
    if !has_action(EditorMenuAction::GoToFile) {
        status.push(terminal_safe_text(&model.file_name).into_owned());
    }
    if model.dirty {
        status.push("*".into());
    }
    if model.reload_available {
        let button = Button::new("editor.reload", i18n::tr!("ui-editor-reload"))
            .with_emphasis(crate::components::ButtonEmphasis::Primary);
        button.render_borderless_frame(frame, layout.reload_button, &status_theme);
    }
    if let Some(window) = model.read_window {
        status.push(i18n::tr!(
            "ui-editor-byte-window",
            start = window.start_byte.saturating_add(1).min(window.total_bytes),
            end = window.total_bytes,
            total = window.total_bytes
        ));
    }
    frame.render_widget(
        Paragraph::new(fit_text(&status.join("  "), usize::from(remaining)))
            .alignment(HorizontalAlignment::Right)
            .style(style),
        Rect::new(start, layout.status_bar.y, remaining, 1),
    );
}

fn styled_line(
    line: &DisplayLine,
    document_line: usize,
    layout: &EditorLayout,
    model: &EditorViewModel,
    theme: &TundraTheme,
    width: usize,
) -> Line<'static> {
    let scroll = if (model.mode == EditorMode::Source && !model.soft_wrap) || line.no_wrap {
        layout.horizontal_scroll
    } else {
        0
    };
    let mut output = Vec::new();
    let mut column = line.column_start;
    let mut visible_width = 0usize;
    if model.mode == EditorMode::Rich && column > scroll {
        visible_width = (column - scroll).min(width);
        output.push(Span::raw(" ".repeat(visible_width)));
    }
    for run in &line.runs {
        let base_style = span_style(&run.style, theme);
        let run_text = run.text.resolve(model.source.as_deref());
        if let Some(run_width) = run.fixed_width() {
            let start = column;
            column = column.saturating_add(run_width);
            let left = start.max(scroll);
            let right = column.min(scroll.saturating_add(width));
            if left >= right {
                continue;
            }
            let selected =
                preview_run_is_selected(run, layout, model, document_line, start, run_width);
            let style = selection_style(base_style, selected, theme);
            let visible = right - left;
            let fallback = match &run.text {
                DisplayText::Graphic(_) if !run_text.is_empty() => {
                    let first_line = run_text.lines().next().unwrap_or_default();
                    let safe = terminal_safe_text(first_line);
                    let leading =
                        crate::components::truncate_to_terminal_width(&safe, left - start);
                    fit_text(&safe[leading.len()..], visible)
                }
                _ => String::new(),
            };
            let padding = visible.saturating_sub(terminal_width(&fallback));
            output.push(Span::styled(
                format!("{fallback}{}", " ".repeat(padding)),
                style,
            ));
            visible_width = visible_width.saturating_add(visible);
            if visible_width >= width {
                break;
            }
            continue;
        }
        let run_span = Span::raw(run_text);
        let mut relative_byte = 0usize;
        let mut relative_grapheme = 0usize;
        for grapheme in run_span.styled_graphemes(Style::default()) {
            let grapheme_start = relative_byte;
            relative_byte = relative_byte.saturating_add(grapheme.symbol.len());
            let grapheme_source = display_source_for_segment(
                run.source,
                run_text.len(),
                grapheme_start,
                relative_byte,
            );
            let grapheme_rich =
                display_rich_for_grapheme(run.rich, relative_grapheme, relative_grapheme + 1);
            relative_grapheme = relative_grapheme.saturating_add(1);
            let safe = terminal_safe_text(grapheme.symbol).into_owned();
            let cell_width = terminal_width(&safe).max(1);
            let start = column;
            column = column.saturating_add(cell_width);
            if column <= scroll {
                continue;
            }
            if start < scroll && model.markdown_reading == Some(true) {
                let clipped = (column - scroll).min(width.saturating_sub(visible_width));
                output.push(Span::raw(" ".repeat(clipped)));
                visible_width = visible_width.saturating_add(clipped);
                continue;
            }
            if visible_width.saturating_add(cell_width) > width {
                break;
            }
            let position = EditorTextPosition::new(document_line, start);
            let base_style = syntax_style(base_style, grapheme_source, model, theme);
            let selected = match model.mode {
                EditorMode::Rich => model.rich_selection.map_or_else(
                    || {
                        if layout.rich_line_maps.is_empty() {
                            model
                                .selection_offsets
                                .is_some_and(|selection| source_run_is_selected(run, selection))
                        } else {
                            model
                                .selection
                                .is_some_and(|selection| selection.contains(position))
                        }
                    },
                    |selection| {
                        rich_mapping_is_selected(grapheme_rich, layout, selection, position)
                    },
                ),
                EditorMode::Source => model.selection_offsets.map_or_else(
                    || {
                        model
                            .selection
                            .is_some_and(|selection| selection.contains(position))
                    },
                    |selection| source_mapping_is_selected(grapheme_source, selection),
                ),
            };
            let style = selection_style(base_style, selected, theme);
            output.push(Span::styled(safe, style));
            visible_width = visible_width.saturating_add(cell_width);
        }
        if visible_width >= width {
            break;
        }
    }
    Line::from(output)
}

pub(super) fn preview_run_is_selected(
    run: &DisplayRun,
    layout: &EditorLayout,
    model: &EditorViewModel,
    line: usize,
    column: usize,
    width: usize,
) -> bool {
    let line = match &run.text {
        DisplayText::Graphic(graphic) => line.saturating_sub(usize::from(graphic.row)),
        _ => line,
    };
    let intersects = |selection: EditorSelection| {
        let (first, last) = selection.normalized();
        first < last
            && first < EditorTextPosition::new(line, column.saturating_add(width))
            && EditorTextPosition::new(line, column) < last
    };
    if let Some(selection) = model.rich_selection {
        let DisplayRich::Range(range) = run.rich else {
            return false;
        };
        if selection.is_empty() {
            return false;
        }
        if let Some(overlap) = selection_overlap_in_one_container(range, selection) {
            return overlap;
        }
        if let (Some(anchor), Some(active)) = (
            layout.visual_position_for_rich(selection.start),
            layout.visual_position_for_rich(selection.end),
        ) {
            return intersects(EditorSelection::new(anchor, active));
        }
        return false;
    }
    model.selection.is_some_and(intersects)
        || model
            .selection_offsets
            .is_some_and(|selection| source_run_is_selected(run, selection))
}

fn selection_style(base: Style, selected: bool, theme: &TundraTheme) -> Style {
    if selected {
        base.patch(theme.tokens().filled_style(theme.accent_color))
            .add_modifier(Modifier::BOLD)
    } else {
        base
    }
}

fn syntax_role(kind: document_engine::syntax::HighlightKind) -> crate::theme::TextRole {
    use crate::theme::TextRole as Role;
    use document_engine::syntax::HighlightKind::*;
    match kind {
        Other | Variable => Role::Body,
        Comment => Role::MutedItalic,
        String | MarkupInserted => Role::Success,
        ConstantLanguage | ConstantNumeric | MarkupChanged => Role::Warning,
        KeywordControl | KeywordOther | StorageType | MarkupHeading => Role::Emphasis,
        KeywordPreprocessor | StorageAnnotation | MetaHeader => Role::StrongAccent,
        Method | MarkupList => Role::Accent,
        MarkupDeleted => Role::Error,
        MarkupBold => Role::Bold,
        MarkupItalic => Role::Italic,
        MarkupStrikethrough => Role::Strikethrough,
        MarkupLink => Role::Link,
    }
}

fn syntax_style(
    style: Style,
    source: DisplaySource,
    model: &EditorViewModel,
    theme: &TundraTheme,
) -> Style {
    if model.mode != EditorMode::Source {
        return style;
    }
    let DisplaySource::Range(range) = source else {
        return style;
    };
    let index = model
        .syntax_highlights
        .partition_point(|token| token.range.end <= range.start);
    let mut style = model
        .syntax_highlights
        .get(index)
        .filter(|token| token.range.start <= range.start)
        .map_or(style, |token| {
            style.patch(theme.text_style(syntax_role(token.kind)))
        });
    let index = model
        .search_matches
        .partition_point(|matched| matched.end <= range.start);
    if model
        .search_matches
        .get(index)
        .is_some_and(|matched| matched.start < range.end && matched.end > range.start)
    {
        style = style
            .bg(theme.tokens().accent_soft)
            .add_modifier(Modifier::UNDERLINED);
    }
    style
}

fn effective_cursor(layout: &EditorLayout, model: &EditorViewModel) -> Option<EditorTextPosition> {
    match model.mode {
        EditorMode::Rich => model
            .rich_cursor
            .and_then(|position| layout.visual_position_for_rich(position))
            // Transitional compatibility for old Rich view models. A model
            // that supplies logical ranges never consults source offsets.
            .or_else(|| {
                layout
                    .rich_line_maps
                    .is_empty()
                    .then_some(model.cursor_offset)
                    .flatten()
                    .and_then(|offset| layout.visual_position_for_source(offset))
            })
            .or(model.cursor),
        EditorMode::Source if model.soft_wrap => model
            .cursor_offset
            .and_then(|offset| {
                model.wrap_layout.as_ref().map(|layout| {
                    let (line, column) = layout.position(offset);
                    EditorTextPosition::new(line, column)
                })
            })
            .or(model.cursor),
        EditorMode::Source => model
            .cursor_offset
            .and_then(|offset| layout.visual_position_for_source(offset))
            .or(model.cursor),
    }
}

fn rich_mapping_is_selected(
    mapping: DisplayRich,
    layout: &EditorLayout,
    selection: RichRange,
    visual: EditorTextPosition,
) -> bool {
    let DisplayRich::Range(range) = mapping else {
        return false;
    };
    if selection.is_empty() {
        return false;
    }
    if let Some(overlap) = selection_overlap_in_one_container(range, selection) {
        return overlap;
    }
    let Some(anchor) = layout.visual_position_for_rich(selection.start) else {
        return false;
    };
    let Some(active) = layout.visual_position_for_rich(selection.end) else {
        return false;
    };
    let (start, end) = if anchor <= active {
        (anchor, active)
    } else {
        (active, anchor)
    };
    start <= visual && visual < end
}

fn selection_overlap_in_one_container(range: RichRange, selection: RichRange) -> Option<bool> {
    let id = range.start.container_id;
    if ![range.end, selection.start, selection.end]
        .iter()
        .all(|point| point.container_id == id)
    {
        return None;
    }
    let first = selection
        .start
        .grapheme_offset
        .min(selection.end.grapheme_offset);
    let last = selection
        .start
        .grapheme_offset
        .max(selection.end.grapheme_offset);
    Some(first < range.end.grapheme_offset && range.start.grapheme_offset < last)
}

fn source_run_is_selected(run: &DisplayRun, selection: EditorSourceSelection) -> bool {
    source_mapping_is_selected(run.source, selection)
}

fn source_mapping_is_selected(mapping: DisplaySource, selection: EditorSourceSelection) -> bool {
    let selected = selection.normalized();
    if selected.is_empty() {
        return false;
    }
    match mapping {
        DisplaySource::Range(range) => range.start < selected.end && selected.start < range.end,
        DisplaySource::Unmapped | DisplaySource::Virtual(_) => false,
    }
}

fn span_style(span: &EditorRenderSpan, theme: &TundraTheme) -> Style {
    let foreground = match span.color {
        EditorSpanColor::Normal => theme.foreground,
        EditorSpanColor::Accent => theme.accent_color,
        EditorSpanColor::Muted => theme.muted,
        EditorSpanColor::Warning => theme.accent_color,
        EditorSpanColor::Error => theme.error,
    };
    let mut style = Style::default().fg(foreground).bg(theme.background);
    if span.bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    if span.italic {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if span.strikethrough {
        style = style.add_modifier(Modifier::CROSSED_OUT);
    }
    if span.underlined || span.link {
        style = style.add_modifier(Modifier::UNDERLINED);
    }
    if span.inline_code {
        style = style.fg(theme.border_color);
    }
    style
}
