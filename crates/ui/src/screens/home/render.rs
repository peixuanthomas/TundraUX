use crate::components::truncate_to_terminal_width;
use ratatui::Frame;
use ratatui::layout::{HorizontalAlignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::HomeViewModel;
use crate::components::{
    Button, GridDensity, GridLayout, PageAction, PageActionBar, PageActionBarLayout, Scrollbar,
    Surface, grid_drag_label, render_grid_drop_indicator,
};
use crate::{RenderContext, TundraTheme};

const HOME_SUMMARY_HEIGHT: u16 = 1;
const HOME_ICON_HEIGHT: u16 = 4;
const HOME_TILE_MAX_HEIGHT: u16 = HOME_ICON_HEIGHT + 1;
const HOME_TILE_MIN_HEIGHT: u16 = 2;
const HOME_TILE_GAP: u16 = 1;
const HOME_CONTENT_MAX_WIDTH: u16 = 112;

const HOME_DENSITY: GridDensity = GridDensity::Fit {
    min_width: 24,
    max_columns: 4,
    min_height: HOME_TILE_MIN_HEIGHT,
    max_height: HOME_TILE_MAX_HEIGHT,
};

pub use crate::components::GridItemLayout as HomeItemLayout;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeLayout {
    pub workspace: Rect,
    pub summary: Rect,
    pub action_bar: PageActionBarLayout,
    grid: GridLayout,
}

impl std::ops::Deref for HomeLayout {
    type Target = GridLayout;

    fn deref(&self) -> &GridLayout {
        &self.grid
    }
}

impl HomeLayout {
    pub fn edit_area(&self) -> Option<Rect> {
        self.action_bar.actions.first().map(|action| action.area)
    }
}

pub fn home_layout(main: Rect, home: &HomeViewModel) -> HomeLayout {
    home_layout_for_entries(
        main,
        home.entries().len(),
        home.selected_entry_index(),
        home.viewport_offset(),
        Some(home_action_bar(home)),
    )
}

pub trait HomeIconRenderer {
    /// Returns true when a terminal image was rendered for `entry_label`.
    fn render_icon(&self, entry_label: &str, frame: &mut Frame<'_>, area: Rect) -> bool;
}

pub fn render_home_content(
    frame: &mut Frame<'_>,
    area: Rect,
    home: &HomeViewModel,
    context: &RenderContext,
    icons: Option<&dyn HomeIconRenderer>,
) {
    let layout = home_layout(area, home);
    render_home_content_with_layout(frame, area, home, context, icons, &layout);
}

pub fn render_home_content_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    home: &HomeViewModel,
    context: &RenderContext,
    icons: Option<&dyn HomeIconRenderer>,
    layout: &HomeLayout,
) {
    let theme = &context.compatibility_theme();
    Surface::new()
        .background(context.theme.canvas)
        .render_frame(frame, area, context);
    let workspace = layout.workspace;
    Surface::new()
        .background(context.theme.canvas)
        .titled(i18n::tr!("app-home-name"))
        .render_frame(
            frame,
            Rect::new(workspace.x, workspace.y, workspace.width, 1).intersection(workspace),
            context,
        );

    if layout.summary.is_empty() {
        return;
    }

    render_home_account_summary(frame, layout.summary, home, theme);

    let reorderable = home.editing && home.entries().len() > 1;
    for item in &layout.items {
        let index = item.index;
        let entry = &home.entries()[index];
        let tile = item.area;
        let current = index == home.selected_entry_index();
        let mut surface = Button::new(format!("home.entry.{index}"), entry.label.clone())
            .with_current(current)
            .with_surface_border(false);
        surface.set_focused(current && !home.edit_selected);
        surface.render_surface_frame(frame, tile, theme);
        let label_style = surface.surface_style(tile, theme);
        let content_width = usize::from(tile.width);
        let icon_area = item.icon_area;
        let style = label_style.remove_modifier(Modifier::UNDERLINED);
        let rendered_graphic = (entry.ico_path.is_some() || entry.custom_icon.is_none())
            && !icon_area.is_empty()
            && icons
                .is_some_and(|icons| icons.render_icon(entry.icon_identity(), frame, icon_area));
        if !rendered_graphic && let Some(icon) = &entry.custom_icon {
            crate::screens::launcher::render_custom_icon(frame, icon_area, icon, style);
        } else if !rendered_graphic
            && let Some(icon) = home.home_icon_for_label(entry.icon_identity())
        {
            for (row, line) in icon
                .lines()
                .iter()
                .take(usize::from(icon_area.height))
                .enumerate()
            {
                frame.render_widget(
                    Paragraph::new(centered_home_tile_line(
                        Span::raw(line.as_str()),
                        icon.width(),
                        content_width,
                    ))
                    .alignment(HorizontalAlignment::Left)
                    .style(style),
                    Rect::new(
                        icon_area.x,
                        icon_area
                            .y
                            .saturating_add(u16::try_from(row).unwrap_or(u16::MAX)),
                        icon_area.width,
                        1,
                    ),
                );
            }
        }

        let label_y = if icon_area.is_empty() {
            tile.y + (tile.height - 1) / 2
        } else {
            icon_area.bottom()
        };
        let label = if reorderable {
            grid_drag_label(&entry.label, tile.width, label_style)
        } else {
            centered_home_tile_text(&entry.label, content_width, label_style)
        };
        frame.render_widget(
            Paragraph::new(label),
            Rect::new(tile.x, label_y, tile.width, 1),
        );
    }

    if home.editing
        && let Some(target) = home.drop_target
        && let Some(item) = layout
            .items
            .iter()
            .find(|item| item.index == target.item_index)
    {
        render_grid_drop_indicator(frame, target.indicator(item.area), theme);
    }
    home_action_bar(home).render_layout(frame, &layout.action_bar, context);

    if let Some(area) = layout.scrollbar {
        Scrollbar::new(
            layout.scroll_content_len,
            layout.visible_capacity,
            layout.visible_start,
        )
        .render_frame(frame, area, context);
    }
}

fn render_home_account_summary(
    frame: &mut Frame<'_>,
    summary: Rect,
    home: &HomeViewModel,
    theme: &TundraTheme,
) {
    if summary.width == 0 || summary.height == 0 {
        return;
    }
    let fallback = i18n::tr!("app-home-unknown-user");
    let user = home.current_user.as_deref().unwrap_or(&fallback);
    frame.render_widget(
        Paragraph::new(Line::from(if home.editing {
            i18n::tr!("app-home-editing")
        } else {
            i18n::tr!("app-home-current-user", user = user)
        }))
        .alignment(HorizontalAlignment::Left)
        .style(theme.muted_style())
        .wrap(Wrap { trim: true }),
        summary,
    );
}

fn centered_home_tile_line(
    span: Span<'_>,
    measured_width: usize,
    content_width: usize,
) -> Line<'_> {
    let padding = " ".repeat(content_width.saturating_sub(measured_width) / 2);
    Line::from(vec![Span::raw(padding), span])
}

fn centered_home_tile_text(text: &str, content_width: usize, style: Style) -> Line<'static> {
    let span = Span::styled(truncate_to_terminal_width(text, content_width), style);
    let width = span.width();
    centered_home_tile_line(span, width, content_width)
}

pub fn home_entry_tile_areas(main: Rect, entry_count: usize) -> Vec<Rect> {
    home_layout_for_entries(main, entry_count, 0, 0, None)
        .grid
        .items
        .into_iter()
        .map(|item| item.area)
        .collect()
}

fn home_layout_for_entries(
    main: Rect,
    entry_count: usize,
    selected: usize,
    requested: usize,
    action_bar: Option<PageActionBar>,
) -> HomeLayout {
    let workspace = home_workspace_area(main, entry_count);
    HomeLayout {
        workspace,
        summary: home_summary_area(workspace),
        action_bar: action_bar
            .map(|bar| bar.layout(home_footer_area(workspace)))
            .unwrap_or_default(),
        grid: GridLayout::measure(
            home_entry_grid_area(workspace),
            HOME_DENSITY,
            entry_count,
            Some(selected),
            requested,
            |_, area| home_entry_icon_area(area),
        ),
    }
}

/// Returns the image allocation shared by Home's ASCII and graphical icons.
pub fn home_entry_icon_area(tile: Rect) -> Rect {
    Rect::new(
        tile.x,
        tile.y,
        tile.width,
        if tile.height > HOME_ICON_HEIGHT {
            HOME_ICON_HEIGHT
        } else {
            0
        },
    )
}

pub fn home_entry_index_at(
    main: Rect,
    entry_count: usize,
    coordinates: (u16, u16),
) -> Option<usize> {
    home_layout_for_entries(main, entry_count, 0, 0, None).entry_at(coordinates)
}

fn home_workspace_area(main: Rect, entry_count: usize) -> Rect {
    let inset = if main.width >= 72 { 2 } else { 0 };
    let width = main
        .width
        .saturating_sub(inset * 2)
        .min(HOME_CONTENT_MAX_WIDTH);
    let columns = HOME_DENSITY.columns(width, entry_count);
    let rows = u16::try_from(entry_count.div_ceil(columns)).unwrap_or(u16::MAX);
    let tile_height = rows
        .saturating_mul(HOME_TILE_MAX_HEIGHT + HOME_TILE_GAP)
        .saturating_sub(HOME_TILE_GAP);
    let top = if main.height >= 28 {
        main.height
            .saturating_sub(2 + HOME_SUMMARY_HEIGHT)
            .saturating_sub(tile_height)
            / 2
    } else {
        0
    };
    Rect::new(
        main.x + (main.width - width) / 2,
        main.y + top,
        width,
        main.height.saturating_sub(top),
    )
}

fn home_content_area(main: Rect) -> Rect {
    Rect::new(
        main.x,
        main.y.saturating_add(u16::from(main.height > 0)),
        main.width,
        main.height.saturating_sub(2),
    )
}

fn home_summary_area(main: Rect) -> Rect {
    let content = home_content_area(main);
    Rect::new(
        content.x,
        content.y,
        content.width,
        HOME_SUMMARY_HEIGHT.min(content.height),
    )
}

fn home_entry_grid_area(main: Rect) -> Rect {
    let content = home_content_area(main);
    let y = content
        .y
        .saturating_add(HOME_SUMMARY_HEIGHT.min(content.height));
    Rect::new(
        content.x,
        y,
        content.width,
        content.bottom().saturating_sub(y),
    )
}

fn home_action_bar(home: &HomeViewModel) -> PageActionBar {
    let actions = if home.entries().is_empty() {
        Vec::new()
    } else {
        vec![
            PageAction::new(
                "edit",
                if home.editing {
                    i18n::tr!("app-home-edit-done")
                } else {
                    i18n::tr!("app-home-edit")
                },
            )
            .primary()
            .latched(home.editing),
        ]
    };
    PageActionBar::new("home")
        .with_actions(actions)
        .with_selected(home.edit_selected.then(|| "edit".into()))
}

fn home_footer_area(main: Rect) -> Rect {
    Rect::new(
        main.x,
        main.bottom().saturating_sub(1),
        main.width,
        u16::from(main.height > 0),
    )
}

pub fn home_edit_area(main: Rect, home: &HomeViewModel) -> Option<Rect> {
    home_layout(main, home).edit_area()
}
