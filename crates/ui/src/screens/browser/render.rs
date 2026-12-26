use super::*;
use crate::components::{
    Button, ButtonEmphasis, ComponentState, Scrollbar, Surface, truncate_to_terminal_width,
};
use crate::{EditorImagePicker, RenderContext, TerminalImageCache};
use ratatui::{
    Frame as TerminalFrame,
    layout::HorizontalAlignment,
    style::Modifier,
    widgets::{Paragraph, Wrap},
};
use tundra_sdk::install::Phase;

pub fn render_browser(
    frame: &mut TerminalFrame<'_>,
    area: Rect,
    v: &BrowserView,
    ctx: &RenderContext,
) {
    render_browser_with_layout(frame, area, v, ctx, &layout(area, v));
}

pub fn render_browser_with_layout(
    frame: &mut TerminalFrame<'_>,
    area: Rect,
    v: &BrowserView,
    ctx: &RenderContext,
    l: &BrowserLayout,
) {
    let theme = ctx.compatibility_theme();
    Surface::new()
        .background(ctx.theme.canvas)
        .render_frame(frame, area, ctx);
    if area.is_empty() {
        return;
    }
    if !v.web() {
        let line = Rect::new(area.x, area.y, area.width, 1);
        let title = match v.panel {
            Panel::Menu => i18n::tr!("web-more"),
            Panel::Engine => v.label(Label::Engine),
            Panel::Bookmark(_) => v.label(Label::Star),
            Panel::Bookmarks => v.label(Label::Bookmarks),
            Panel::History => v.label(Label::History),
            Panel::Downloads => v.label(Label::Downloads),
            Panel::Upload => v.label(Label::Upload),
            Panel::Save(_) => v.label(Label::Download),
            Panel::Select(_) => i18n::tr!("web-choose-option"),
            Panel::Dialog => i18n::tr!("web-dialog"),
            _ => i18n::tr!("web-confirm"),
        };
        let heading = Paragraph::new(title).style(theme.title_style());
        if matches!(v.panel, Panel::Menu | Panel::Engine) {
            let first = l.controls[0].1;
            let top = if v.panel == Panel::Menu {
                first.y.saturating_sub(2)
            } else {
                // Keep the engine details in place when the install button disappears.
                l.rect(Control::Settings).unwrap().y.saturating_sub(9)
            }
            .max(area.y);
            frame.render_widget(heading.centered(), Rect::new(first.x, top, first.width, 1));
            if v.panel == Panel::Engine {
                panel(
                    frame,
                    Rect::new(area.x, top + 1, area.width, first.y.saturating_sub(top + 1)),
                    l,
                    v,
                    ctx,
                );
            }
        } else {
            frame.render_widget(heading, line);
            panel(frame, area, l, v, ctx);
        }
    } else if v.page_only && v.page.tab == 0 {
        frame.render_widget(
            Paragraph::new(i18n::tr!("web-loading")).style(theme.muted_style()),
            l.body,
        );
    } else if v.new_tab() && v.data.bookmarks.is_empty() {
        let hint = crate::components::wrapped_lines(&v.label(Label::Ready), l.body.width);
        let welcome = crate::screens::shell::centered_rect(
            l.body,
            l.body.width,
            (hint.len() as u16 + 2).min(l.body.height),
        );
        frame.render_widget(
            Paragraph::new(format!("{}\n\n{}", v.provider(), hint.join("\n")))
                .centered()
                .style(theme.muted_style()),
            welcome,
        );
    } else if !v.new_tab() && v.lines.is_empty() && !v.graphics() && !v.page.loading {
        frame.render_widget(
            Paragraph::new(v.label(Label::NoText))
                .style(theme.muted_style())
                .wrap(Wrap { trim: true }),
            l.body,
        );
    }
    for (control, rect, label) in &l.controls {
        let c = *control;
        let rect = *rect;
        let state = ComponentState::default()
            .focused(v.focus == c)
            .hovered(v.hover == Some(c))
            .active(v.pressed == Some(c));
        match c {
            Control::Field | Control::Url | Control::Address => {
                let mut input = match c {
                    Control::Field => v.field.clone(),
                    Control::Url => v.url.clone(),
                    _ => v.address.clone(),
                };
                input.set_focused(v.focus == c);
                input.render_borderless_frame(frame, rect, &theme);
            }
            Control::Scroll => {
                Scrollbar::new(l.content_len, v.visible_rows(l.body.height), v.offset())
                    .render_frame(frame, rect, ctx)
            }
            Control::Canvas => crate::automation::control(
                "web.canvas",
                "document",
                &v.page.title,
                rect,
                state,
                &["click", "drag", "scroll"],
            ),
            Control::Row(row) if v.web() => {
                let mut rect = rect;
                if v.reading {
                    let text = &v.lines[row].text;
                    if text.is_empty() {
                        continue;
                    }
                    let offset = v.text_offset(row, l.body.width);
                    rect.x += offset;
                    rect.width = (text.width() as u16).min(rect.width.saturating_sub(offset));
                }
                web_row(frame, rect, v, row, ctx, state);
            }
            Control::Row(row) => {
                let Some(&index) = l.indices.get(row) else {
                    continue;
                };
                let text = match v.panel {
                    Panel::Downloads => transfer_summary(&v.transfers[index]),
                    Panel::Bookmarks | Panel::History => {
                        let entry = if v.panel == Panel::Bookmarks {
                            &v.data.bookmarks[index]
                        } else {
                            &v.data.history[index]
                        };
                        format!("{}  {}", entry.title, entry.url)
                    }
                    Panel::Select(id) => v
                        .page
                        .items
                        .iter()
                        .find_map(|item| match &item.kind {
                            Kind::Select(options) if item.id == id => {
                                options.get(index).map(|opt| opt.0.clone())
                            }
                            _ => None,
                        })
                        .unwrap_or_default(),
                    _ => continue,
                };
                let mut button = Button::new(
                    format!("web.row.{row}"),
                    truncate_to_terminal_width(&text, rect.width.saturating_sub(2) as usize),
                )
                .with_current(row == v.selected)
                .with_label_alignment(HorizontalAlignment::Left)
                .with_capture_role("listitem")
                .with_background(ctx.theme.surface);
                button.state = state;
                button.render_borderless_frame(frame, rect, &theme);
            }
            _ => {
                let id = if c == Control::CloseTab(v.page.tab) {
                    "web.closetab".into()
                } else {
                    format!(
                        "web.{}",
                        format!("{c:?}")
                            .to_ascii_lowercase()
                            .replace(['(', ')'], "")
                    )
                };
                let mut button = Button::new(id, label.clone()).with_centered_label(true);
                button.state = state;
                let name = match c {
                    Control::Back => Some(i18n::tr!("web-back")),
                    Control::Forward => Some(i18n::tr!("web-forward")),
                    Control::New => Some(i18n::tr!("web-new")),
                    Control::CloseTab(_) => Some(i18n::tr!("web-close-tab")),
                    Control::Shortcut(i) => Some(v.data.bookmarks[i].title.clone()),
                    Control::ZoomIn => Some(i18n::tr!("web-zoom-in")),
                    Control::ZoomOut => Some(i18n::tr!("web-zoom-out")),
                    _ => None,
                };
                if let Some(name) = name {
                    button = button.with_capture_name(name);
                }
                if c == Control::Reading {
                    button = button.with_current(v.reading);
                    button.state = state.disabled(v.new_tab());
                } else if let Control::CloseTab(id) = c {
                    button = button.with_current(id == v.page.tab);
                } else if let Control::Tab(id) = c {
                    button = button
                        .with_current(id == v.page.tab)
                        .with_capture_role("tab");
                } else if c == Control::Apply && v.panel == Panel::ConfirmHistory
                    || matches!(c, Control::Remove | Control::ClearHistory)
                {
                    button = button.with_emphasis(ButtonEmphasis::Danger);
                } else if matches!(
                    c,
                    Control::Apply | Control::Go | Control::Open | Control::Install
                ) || (c == Control::Settings && !v.offer_install)
                {
                    button = button.with_emphasis(ButtonEmphasis::Primary);
                }
                button.render_borderless_frame(frame, rect, &theme);
            }
        }
    }
    crate::components::fill_button_gaps(
        frame.buffer_mut(),
        l.controls
            .iter()
            .filter(|(c, _, _)| {
                !matches!(
                    c,
                    Control::Canvas | Control::Row(_) | Control::Shortcut(_) | Control::Scroll
                )
            })
            .map(|(_, rect, _)| *rect),
    );
    if l.status.is_empty() {
        return;
    }
    let message = if v.web() && v.page.loading {
        i18n::tr!("web-loading")
    } else if v.web() && v.editing.is_some() {
        v.label(Label::FieldHint)
    } else if let Some(Control::Shortcut(i)) = v.hover.or(Some(v.focus)).filter(|_| v.new_tab())
        && let Some(bookmark) = v.data.bookmarks.get(i)
    {
        bookmark.url.clone()
    } else if let Some(Control::Row(row)) = v.hover.filter(|_| v.web() && !v.reading)
        && let Some(line) = v.lines.get(row)
        && let item = &v.page.items[line.index]
        && item.kind == Kind::Link
        && !item.url.is_empty()
    {
        item.url.clone()
    } else if v.web() {
        v.page.title.clone()
    } else {
        String::new()
    };
    frame.render_widget(
        Paragraph::new(truncate_to_terminal_width(
            &message,
            l.status.width as usize,
        ))
        .style(theme.muted_style()),
        l.status,
    );
}

impl EngineView {
    pub fn progress_label(&self) -> String {
        if let Some(p) = self.progress {
            return match p.phase {
                Phase::Checking => i18n::tr!("web-checking"),
                Phase::Downloading => format!(
                    "{}  {} / {}",
                    i18n::tr!("web-downloading"),
                    bytes(p.downloaded),
                    bytes(p.total)
                ),
                Phase::Verifying => i18n::tr!("web-verifying"),
                Phase::Extracting => i18n::tr!("web-extracting"),
            };
        } else if self.busy {
            return i18n::tr!("web-busy");
        }
        String::new()
    }
}

fn panel(
    frame: &mut TerminalFrame<'_>,
    area: Rect,
    l: &BrowserLayout,
    v: &BrowserView,
    ctx: &RenderContext,
) {
    let theme = ctx.compatibility_theme();
    let mut text = Vec::new();
    match v.panel {
        Panel::Engine => {
            text.push(v.label(Label::Source));
            if v.engine.damaged {
                text.push(if v.engine.recovery.can_reinstall {
                    i18n::tr!("browser-engine-repair")
                } else {
                    i18n::tr!("browser-engine-replace")
                });
            } else if let Some(version) = &v.engine.installed {
                text.push(format!("{}  {version}", i18n::tr!("web-installed")));
            } else {
                text.push(v.label(Label::EngineIntro));
            }
            if let Some(release) = &v.engine.available {
                text.push(format!(
                    "{}  {}  ·  {}",
                    i18n::tr!("web-available"),
                    release.version,
                    bytes(release.size)
                ));
            }
            text.push(format!(
                "{}  {}",
                i18n::tr!("web-location"),
                v.engine.directory.display()
            ));
            text.push(v.engine.progress_label());
        }
        Panel::ConfirmHistory => text.push(v.label(Label::ClearHistoryPrompt)),
        Panel::Dialog => {
            if let Some(d) = &v.dialog {
                text.extend([d.origin.clone(), d.message.clone()]);
            }
        }
        Panel::Bookmark(_) => {
            text.extend([i18n::tr!("web-title"), String::new(), i18n::tr!("web-url")])
        }
        Panel::Upload => {
            if let Some(upload) = &v.upload {
                text.extend([upload.origin.clone(), upload.accept.clone()]);
            }
        }
        Panel::Save(i) => {
            if let Some(t) = v.transfers.get(i) {
                text.extend([
                    format!(
                        "{}   {}",
                        t.info.name,
                        t.info.total.map_or("—".into(), bytes)
                    ),
                    t.info.url.clone(),
                    v.label(Label::DownloadConfirm),
                ]);
            }
        }
        Panel::Bookmarks | Panel::History | Panel::Downloads | Panel::Select(_)
            if l.content_len == 0 =>
        {
            frame.render_widget(
                Paragraph::new(i18n::tr!("web-empty")).style(theme.muted_style()),
                l.body,
            );
        }
        _ => {}
    }
    if v.panel == Panel::Engine {
        frame.render_widget(
            Paragraph::new(text.join("\n"))
                .style(theme.body_style())
                .centered()
                .wrap(Wrap { trim: false }),
            area,
        );
        return;
    }
    let y = area.y.saturating_add(1);
    let height = l.body.bottom().saturating_sub(y);
    let rect = Rect::new(area.x, y, area.width, height);
    frame.render_widget(
        Paragraph::new(text.join("\n"))
            .style(theme.body_style())
            .wrap(Wrap { trim: false }),
        rect,
    );
}

fn web_row(
    frame: &mut TerminalFrame<'_>,
    rect: Rect,
    v: &BrowserView,
    row: usize,
    ctx: &RenderContext,
    state: ComponentState,
) {
    let line = &v.lines[row];
    let item = &v.page.items[line.index];
    let theme = ctx.compatibility_theme();
    let mut style = match item.kind {
        Kind::Heading => theme.title_style().add_modifier(Modifier::BOLD),
        Kind::Image => theme.muted_style(),
        _ if v.reading => theme.body_style(),
        _ if item.disabled => theme.disabled_style(),
        Kind::Link => theme
            .body_style()
            .fg(ctx.theme.accent)
            .add_modifier(Modifier::UNDERLINED),
        _ if item.interactive() => theme.raised_style(),
        _ => theme.body_style(),
    };
    let id = format!("web.item.{}.{}", item.id, row);
    if matches!(item.kind, Kind::Input | Kind::Password | Kind::Textarea) {
        let name = if item.text.is_empty() {
            if item.kind == Kind::Password {
                i18n::tr!("web-password")
            } else {
                i18n::tr!("web-input")
            }
        } else {
            item.text.clone()
        };
        let mut input = input(&id, name.clone())
            .with_placeholder("")
            .with_sensitive(item.kind == Kind::Password);
        input.set_value(item.value.replace(['\r', '\n'], " "));
        input.state = state.disabled(item.disabled);
        if v.editing == Some(item.id)
            && let Some(caret) = v.page.caret
        {
            input.set_cursor(caret.min(input.value().chars().count()));
        }
        let prefix = format!(
            "{}  ",
            truncate_to_terminal_width(&name, rect.width as usize / 3)
        );
        input.render_borderless_frame_with_prefix(frame, rect, &theme, &prefix);
        return;
    }
    if matches!(item.kind, Kind::Button | Kind::File) {
        let mut button =
            Button::new(id, line.text.clone()).with_label_alignment(HorizontalAlignment::Left);
        button.state = state.disabled(item.disabled);
        button.render_borderless_frame(frame, rect, &theme);
        return;
    }
    if state.focused {
        style = style.add_modifier(Modifier::REVERSED);
    } else if state.hovered && !v.reading && item.interactive() {
        style = style.bg(theme.button_hover_color());
    }
    frame.render_widget(Paragraph::new(line.text.as_str()).style(style), rect);
    if let Some((a, b)) = v.selection_columns(row) {
        let selection =
            Rect::new(rect.x.saturating_add(a), rect.y, b.saturating_sub(a), 1).intersection(rect);
        frame
            .buffer_mut()
            .set_style(selection, ctx.theme.filled_style(ctx.theme.accent));
    }
    if !v.reading && item.interactive() {
        let role = match item.kind {
            Kind::Link => "link",
            Kind::Checkbox(_) => "checkbox",
            Kind::Radio(_) => "radio",
            Kind::Select(_) => "combobox",
            _ => "button",
        };
        crate::automation::control(
            &id,
            role,
            &line.text,
            rect,
            state.selected(matches!(
                item.kind,
                Kind::Checkbox(true) | Kind::Radio(true)
            )),
            &["click"],
        );
    }
}

pub fn render_browser_images(
    frame: &mut TerminalFrame<'_>,
    area: Rect,
    v: &BrowserView,
    ctx: &RenderContext,
    images: &mut TerminalImageCache,
    picker: Option<&EditorImagePicker>,
) {
    render_browser_images_with_layout(frame, area, v, ctx, images, picker, &layout(area, v));
}

pub fn render_browser_images_with_layout(
    frame: &mut TerminalFrame<'_>,
    area: Rect,
    v: &BrowserView,
    ctx: &RenderContext,
    images: &mut TerminalImageCache,
    picker: Option<&EditorImagePicker>,
    l: &BrowserLayout,
) {
    render_browser_with_layout(frame, area, v, ctx, l);
    let body = l.body;
    if v.web() && v.reading && v.image_support {
        images.render_fragments(frame, body, &v.reading_pictures(body), None, picker);
    } else if v.web()
        && !v.new_tab()
        && v.graphics()
        && let Some(pic) = &v.frame
        && pic.tab == v.page.tab
        && !body.is_empty()
    {
        if let Some(jpeg) = &pic.jpeg {
            images.capture_media(frame, body, jpeg, ctx);
            return;
        }
        let image = crate::TerminalImageFragment {
            image_id: pic.id,
            width: pic.width,
            height: pic.height,
            rgba: pic.rgba.clone(),
            source: [0, 0, pic.width, pic.height],
            padding: [0; 4],
            cell_size: v.cell,
            area: Rect::new(0, 0, body.width, body.height),
            z_index: 0,
        };
        images.render_media_frame(frame, body, &image, v.page.document, ctx, picker);
    } else {
        images.clear();
    }
}
