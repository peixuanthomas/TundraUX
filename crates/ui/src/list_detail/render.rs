use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Clear, Paragraph};
use tundra_sdk::ListDetail;

use super::commands::Commands;
use super::layout::{SEARCH_PREFIX, Target, ViewLayout};
use super::{Focus, ListDetailController, Overlay};
use crate::automation;
use crate::components::{
    BusyIndicator, Button, ButtonFrame, ComponentState, DataTable, Surface,
    truncate_to_terminal_width,
};
use crate::table_sort::table_header_text;
use crate::{RenderContext, dim_modal_backdrop};

impl ListDetailController {
    pub fn render(
        &mut self,
        page: &ListDetail<'_>,
        frame: &mut Frame<'_>,
        area: Rect,
        context: &RenderContext,
    ) {
        self.sync(page);
        self.set_area(area);
        let commands = Commands::new(page);
        self.refresh_overlay(page, &commands);
        let view = self.layout(page, &commands, area);
        let context = self.frame_context(page.id, &view, context);

        if self.modal() {
            automation::with_blocked_controls(|| {
                self.render_page(page, frame, area, &context, &commands, &view)
            });
            dim_modal_backdrop(frame.buffer_mut(), area, &context);
        } else {
            self.render_page(page, frame, area, &context, &commands, &view);
        }

        let overlay_area = self.overlay_area(area);
        match self.overlay.as_ref() {
            Some(Overlay::Help(form)) => form.render_frame(frame, area, &context),
            Some(Overlay::Menu(menu)) => {
                menu.render_frame(frame, overlay_area, &context.compatibility_theme())
            }
            Some(Overlay::Choice(picker)) => {
                picker.render_with_context(overlay_area, frame.buffer_mut(), &context)
            }
            None => {}
        }
    }

    fn frame_context(
        &self,
        page: &str,
        view: &ViewLayout,
        context: &RenderContext,
    ) -> RenderContext {
        let mut context = context.clone();
        let mut buttons = context
            .buttons
            .take()
            .unwrap_or_else(|| ButtonFrame::new(None, None, &context.compatibility_theme()));
        buttons.keyboard_focus_visible &= self.keyboard_focus_visible();
        buttons.hover_position = None;
        buttons.set_surface_hover_position(None);
        buttons.hovered = None;
        buttons.pressed = None;
        if self.window_focused && !self.modal() {
            if let Some(hovered) = self.hovered.as_ref().filter(|hit| view.hits.contains(hit)) {
                buttons.hover_position = self.pointer;
                buttons.hovered = Some(hovered.region(page));
            }
            if let Some(press) = self
                .pressed
                .as_ref()
                .filter(|press| view.hits.contains(&press.hit))
            {
                buttons.pressed = Some(press.hit.region(page));
            }
        }
        context.buttons = Some(buttons);
        context
    }

    fn render_page(
        &self,
        page: &ListDetail<'_>,
        frame: &mut Frame<'_>,
        area: Rect,
        context: &RenderContext,
        commands: &Commands,
        view: &ViewLayout,
    ) {
        let theme = context.compatibility_theme();
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new("").style(Style::default().bg(context.theme.canvas)),
            area,
        );
        let focused = self.window_focused && !self.modal();

        if !self.full_details() {
            let navigation = commands.categories.iter().map(|command| {
                let mut button = command.button(page.id);
                button.state.focused = focused && self.focus == Focus::Categories
                    && matches!(&command.id, super::commands::CommandId::Category(id) if id == page.active);
                button
            }).collect::<Vec<_>>();
            view.sidebar
                .render_navigation(frame, &navigation, view.active_category, context);

            let placeholder = i18n::tr!("sdk-ui-search");
            let mut search = self
                .search
                .clone()
                .with_placeholder(&placeholder)
                .with_capture_name(&placeholder)
                .with_background(context.theme.raised);
            search.set_focused(focused && self.focus == Focus::Search);
            search.state.hovered = self
                .hovered
                .as_ref()
                .is_some_and(|hit| hit.target == Target::Search);
            search.render_borderless_frame_with_prefix(frame, view.search, &theme, SEARCH_PREFIX);
            if let Some(command) = &commands.refresh {
                let mut button = command
                    .button(page.id)
                    .with_background(context.theme.control_background());
                button.state.focused = focused && self.focus == Focus::Command(command.id.clone());
                button.render_borderless_frame(frame, view.refresh, &theme);
            }
            self.render_table(page, frame, context, view, focused);
        }

        self.render_details(page, frame, context, view, focused);
        view.bar.render_layout(frame, &view.footer, context);
        if let (Some(status), Some(&area)) = (view.bar.status.first(), view.footer.status.first())
            && !status.text.is_empty()
        {
            if page.loading {
                let label = BusyIndicator::from_motion(context.motion).label(
                    &status.text,
                    area.width,
                    context,
                );
                frame.render_widget(
                    Paragraph::new(label).style(Style::default().bg(context.theme.raised)),
                    area,
                );
            }
            automation::control(
                &format!("{}.status", page.id),
                if page.loading {
                    "progressbar"
                } else {
                    "status"
                },
                &status.text,
                area,
                ComponentState::default(),
                &[],
            );
        }
    }

    fn render_table(
        &self,
        page: &ListDetail<'_>,
        frame: &mut Frame<'_>,
        context: &RenderContext,
        view: &ViewLayout,
        focused: bool,
    ) {
        let theme = context.compatibility_theme();
        let rows = (view.rows.bar.offset..self.order.len())
            .take(view.rows.bar.viewport_len)
            .filter_map(|index| self.record(page, index))
            .collect::<Vec<_>>();
        let batch = page.selection.batch.as_ref();
        let marker = page.multi && (self.mode || batch.is_some());
        let columns = page.columns.len().max(1);
        let mut table = DataTable::new(
            format!("{}.list", page.id),
            std::iter::empty::<String>(),
            rows.iter().map(|row| {
                let checked = batch.is_some_and(|batch| batch.contains(&row.id));
                marker
                    .then_some(if checked { "[x]" } else { "[ ]" })
                    .into_iter()
                    .chain(
                        (0..columns).map(|column| row.cells.get(column).map_or("", String::as_str)),
                    )
            }),
        )
        .show_header(false)
        .with_column_widths(view.widths.clone());
        table.selected = self
            .current_position()
            .and_then(|index| index.checked_sub(view.rows.bar.offset));
        table.state.focused = focused && self.focus == Focus::List;
        table.selected_rows = rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                batch
                    .is_some_and(|batch| batch.contains(&row.id))
                    .then_some(index)
            })
            .collect();
        table.row_ids = rows.iter().map(|row| row.id.clone()).collect();
        table.render_frame(frame, view.rows.viewport, context);
        if let Some(bar) = view.rows.scrollbar {
            let _scope =
                automation::scope(&format!("{}.list-scroll", page.id), "region", "", bar.track);
            bar.render(frame, context);
        }

        if !view.headers.is_empty() {
            frame.render_widget(
                Paragraph::new("").style(theme.raised_style()),
                Rect::new(view.list.x, view.list.y, view.list.width, 1),
            );
        }
        for &(index, area) in &view.headers {
            let label = self.sort.map_or_else(
                || page.columns[index].clone(),
                |sort| sort.label(index, &page.columns[index]),
            );
            let gap = 2 * u16::from(index + 1 < page.columns.len());
            Button::new(
                format!("{}.sort.{index}", page.id),
                table_header_text(&label, area.width.saturating_sub(gap)),
            )
            .with_capture_name(label)
            .with_capture_role("columnheader")
            .with_bracketed_label(false)
            .with_background(context.theme.raised)
            .with_label_alignment(HorizontalAlignment::Left)
            .render_borderless_frame(frame, area, &theme);
        }
        if page.rows.is_empty() && !page.loading {
            let message = page
                .empty
                .as_ref()
                .map(|text| text.render_current())
                .unwrap_or_else(|| i18n::tr!("sdk-ui-empty"));
            frame.render_widget(
                Paragraph::new(message).style(Style::default().fg(context.theme.muted)),
                view.rows.viewport,
            );
        }
    }

    fn render_details(
        &self,
        page: &ListDetail<'_>,
        frame: &mut Frame<'_>,
        context: &RenderContext,
        view: &ViewLayout,
        focused: bool,
    ) {
        if view.detail.is_empty() || view.detail_title.is_empty() && view.detail_lines.is_empty() {
            return;
        }
        let theme = context.compatibility_theme();
        Surface::new().render_frame(frame, view.detail, context);
        let heading = Rect::new(
            view.detail.x + 1,
            view.detail.y,
            view.detail.width.saturating_sub(2),
            1,
        );
        automation::control(
            &format!("{}.details.heading", page.id),
            "heading",
            &view.detail_title,
            heading,
            ComponentState::default(),
            &[],
        );
        let title = truncate_to_terminal_width(&view.detail_title, usize::from(heading.width));
        let style = if focused && self.focus == Focus::Details && theme.keyboard_focus_visible() {
            Style::default()
                .fg(context.theme.accent)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::default()
                .fg(context.theme.text)
                .add_modifier(Modifier::BOLD)
        };
        frame.render_widget(Paragraph::new(title).style(style), heading);

        let scroll = view.detail_scroll;
        let _scope = automation::scope(
            &format!("{}.details", page.id),
            "region",
            &view.detail_title,
            view.detail,
        );
        if !view.detail_lines.is_empty() {
            automation::control(
                "text",
                "document",
                "",
                scroll.viewport,
                ComponentState::default().focused(focused && self.focus == Focus::Details),
                if scroll.max() > 0 {
                    &["click", "scroll"]
                } else {
                    &["click"]
                },
            );
        }
        let visible = view
            .detail_lines
            .iter()
            .skip(scroll.bar.offset)
            .take(scroll.bar.viewport_len)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        frame.render_widget(
            Paragraph::new(visible).style(Style::default().fg(context.theme.text)),
            scroll.viewport,
        );
        if let Some(bar) = scroll.scrollbar {
            bar.render(frame, context);
        }
    }
}
