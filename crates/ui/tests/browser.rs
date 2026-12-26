use browser_runtime::{Dialog, Download, DownloadState, Frame, Item, Kind, Page, Tab, Upload};
use ratatui::{Terminal, backend::TestBackend, layout::Rect, style::Modifier};
use std::{path::Path, sync::Arc};
use tundra_sdk::install::{Phase, Progress, Release};
use tundra_sdk::web::{Bookmark, Label};
use ui::{
    ColorCapability, EditorGraphicsProtocol, MouseButton, MouseInput, RenderCapabilities,
    RenderContext, TerminalGraphicsProbe, TerminalImageCache, TundraTheme,
    automation::{FrameCapture, Node, Snapshot},
    browser::{
        BrowserView, Control, Panel, Transfer, layout, render_browser, render_browser_images,
    },
};
use unicode_width::UnicodeWidthStr;

fn matrix(test: impl FnMut(Rect, &RenderContext)) {
    matrix_at(&[(108, 20), (120, 36), (180, 50)], test);
}

fn matrix_at(sizes: &[(u16, u16)], mut test: impl FnMut(Rect, &RenderContext)) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for language in ["zh-CN", "en-US"] {
        let _language = i18n::enter_snapshot(Arc::new(
            i18n::LanguageSnapshot::load(&assets, language, 1)
                .unwrap()
                .snapshot,
        ));
        for color in [ColorCapability::TrueColor, ColorCapability::Ansi] {
            let context = RenderContext::from_theme(
                &TundraTheme::default_dark(),
                Default::default(),
                RenderCapabilities {
                    color,
                    ..Default::default()
                },
            );
            for &(width, height) in sizes {
                test(Rect::new(1, 2, width - 2, height - 4), &context);
            }
        }
    }
}

fn node<'a>(snapshot: &'a Snapshot, id: &str) -> &'a Node {
    snapshot
        .nodes
        .iter()
        .find(|n| n.id.strip_prefix("screen/web.") == Some(id))
        .unwrap_or_else(|| panic!("missing web.{id} in {:?}", snapshot.lines))
}

fn render(area: Rect, view: &BrowserView, context: &RenderContext) -> Snapshot {
    let screen = Rect::new(0, 0, area.right() + 1, area.bottom() + 2);
    let mut terminal = Terminal::new(TestBackend::new(screen.width, screen.height)).unwrap();
    let capture = FrameCapture::begin(screen, "browser");
    terminal
        .draw(|f| render_browser(f, area, view, context))
        .unwrap();
    let snapshot = capture.finish(terminal.backend().buffer());
    let page = layout(area, view);
    assert!(snapshot.lines.iter().all(|line| !line.contains("[web-")));
    assert_eq!(page.hit((area.x - 1, area.y)), None);
    for (index, (control, rect, label)) in page.controls.iter().enumerate() {
        assert!(!rect.is_empty());
        assert_eq!(*rect, rect.intersection(area));
        assert_eq!(page.rect(*control), Some(*rect));
        for (other, bounds, _) in &page.controls[..index] {
            assert!(
                rect.intersection(*bounds).is_empty(),
                "{control:?} overlaps {other:?}"
            );
        }
        for touch in [
            MouseInput::down(rect.x, rect.y, MouseButton::Left),
            MouseInput::drag(
                rect.x + rect.width / 2,
                rect.y + rect.height / 2,
                MouseButton::Left,
            ),
            MouseInput::up(rect.right() - 1, rect.bottom() - 1, MouseButton::Left),
        ] {
            assert_eq!(page.hit(touch.coordinates()), Some(*control), "{touch:?}");
        }
        if *control == Control::Scroll {
            continue;
        }
        if let Control::Row(row) = control
            && view.web()
        {
            let item = &view.page.items[view.lines[*row].index];
            if view.reading || !item.interactive() {
                assert!(!snapshot.nodes.iter().any(|n| n.actionable
                    && n.rect.y == rect.y
                    && n.id.starts_with("screen/web.item.")));
                continue;
            }
        }
        let n = snapshot
            .nodes
            .iter()
            .find(|n| n.id.starts_with("screen/web.") && n.rect.x == rect.x && n.rect.y == rect.y)
            .unwrap_or_else(|| panic!("missing {control:?} in {:?}", snapshot.lines));
        assert_eq!((n.rect.width, n.rect.height), (rect.width, rect.height));
        if *control == Control::Reading && view.new_tab() {
            assert!(!n.enabled && !n.actionable);
            continue;
        }
        assert!(n.enabled && n.actionable, "{control:?}");
        assert_eq!(n.focused, view.focus == *control, "{control:?}");
        if *control == Control::Address && n.focused && view.address.value().is_empty() {
            let cursor = &terminal.backend().buffer()[(rect.x, rect.y)];
            assert_eq!(cursor.symbol(), "_");
            assert!(cursor.modifier.contains(Modifier::SLOW_BLINK));
        }
        assert!(
            n.text.contains(label),
            "{control:?} {label:?} clipped to {:?}",
            n.text
        );
        match *control {
            Control::Tab(id) => assert_eq!(n.selected, id == view.page.tab),
            Control::Row(i) if !view.web() => assert_eq!(n.selected, i == view.selected),
            _ => {}
        }
    }
    snapshot
}

fn labels() -> tundra_sdk::web::Labels {
    Arc::new(std::collections::HashMap::from([
        (Label::Star, "收藏".into()),
        (Label::Starred, "编辑收藏".into()),
        (Label::Bookmarks, "Saved".into()),
        (Label::Downloads, "文档 Downloads".into()),
        (Label::History, "Recent".into()),
        (Label::Settings, "Settings".into()),
        (Label::Engine, "内核 Engine".into()),
        (Label::Ready, "请添加条目 · Café".into()),
        (Label::NoText, "No text".into()),
        (Label::ModeImage, "Original".into()),
        (Label::ModeText, "Text".into()),
        (Label::Reading, "阅读模式".into()),
        (Label::ExitReading, "Exit reading".into()),
        (Label::Remove, "Remove".into()),
        (Label::ClearHistory, "Clear".into()),
        (Label::ClearHistoryPrompt, "Clear all?".into()),
        (Label::EngineIntro, "Choose a source".into()),
        (Label::Source, "安装源 Source".into()),
        (Label::Install, "安装 Install".into()),
        (Label::Upload, "Upload".into()),
        (Label::Download, "Save a file".into()),
        (Label::ShowFolder, "Folder".into()),
        (Label::DownloadConfirm, "选择目录 Destination".into()),
        (Label::CopyAddress, "Copy URL".into()),
        (Label::SystemBrowser, "Open externally".into()),
        (Label::FieldHint, "Type here".into()),
    ]))
}

fn page(area: Rect) -> BrowserView {
    let items = [
        (Kind::Heading, "冬日 Café", ""),
        (Kind::Link, "下一页", ""),
        (Kind::Input, "姓名", "林海"),
        (Kind::Password, "口令", "********"),
        (Kind::Button, "提交", ""),
        (
            Kind::Select(vec![
                ("北京".into(), "bj".into()),
                ("上海".into(), "sh".into()),
            ]),
            "城市",
            "sh",
        ),
        (Kind::Checkbox(true), "已同意", ""),
        (Kind::Radio(false), "备选", ""),
        (Kind::File, "附件", ""),
        (Kind::Image, "日落", ""),
        (Kind::Button, "不可用", ""),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (kind, text, value))| Item {
        id: i as u64 + 1,
        kind,
        text: text.into(),
        value: value.into(),
        url: if i == 1 {
            "https://example.test/next".into()
        } else {
            String::new()
        },
        disabled: i == 10,
    })
    .collect();
    let mut view = BrowserView {
        labels: labels(),
        panel: Panel::Web,
        focus: Control::Row(3),
        editing: Some(4),
        page: Arc::new(Page {
            tab: 7,
            title: "北海 e\u{301}".into(),
            url: "https://example.test/".into(),
            items,
            focused: Some(4),
            caret: Some(3),
            ..Default::default()
        }),
        tabs: (1..14)
            .map(|id| Tab {
                id,
                title: format!("{id} 北海 e\u{301} 冬日风光图集"),
                url: "https://example.test/".into(),
            })
            .collect(),
        first_tab: 4,
        ..Default::default()
    };
    view.address.set_value(view.page.url.clone());
    view.reflow(area.width - 1);
    view
}

#[test]
fn page_only_uses_the_entire_pane_for_text_and_graphics() {
    matrix(|area, context| {
        let mut view = page(area);
        view.page_only = true;
        view.focus = Control::Canvas;
        view.editing = None;
        for images in [false, true] {
            view.image_support = images;
            assert_eq!(view.graphics(), images);
            let bounds = layout(area, &view);
            assert_eq!(bounds.body, area);
            assert!(bounds.status.is_empty());
            assert!(
                bounds.controls.iter().all(|(c, _, _)| matches!(
                    c,
                    Control::Row(_) | Control::Scroll | Control::Canvas
                ))
            );
            let snapshot = render(area, &view, context);
            if images {
                assert_eq!(bounds.rect(Control::Canvas), Some(area));
            } else {
                assert!(snapshot.lines.iter().any(|s| s.contains("冬日 Café")));
                assert_eq!(bounds.hit((area.x, area.y)), Some(Control::Row(0)));
            }
        }
    });
}

#[test]
fn the_host_selects_reading_pictures_from_current_capabilities() {
    use browser_runtime::ViewMode;
    let mut view = page(Rect::new(0, 0, 120, 36));
    view.image_support = true;
    view.graphics_override = Some(true);
    assert_eq!(view.view_mode(), ViewMode::Graphics);
    view.reading = true;
    assert_eq!(view.view_mode(), ViewMode::Reading { images: true });
    view.image_support = false;
    assert_eq!(view.view_mode(), ViewMode::Reading { images: false });
    view.reading = false;
    assert_eq!(view.view_mode(), ViewMode::Text);
    view.image_support = true;
    view.page = Default::default();
    assert_eq!(view.view_mode(), ViewMode::Text);
}

#[test]
fn reading_centers_every_line_and_keeps_only_readable_content() {
    matrix(|area, ctx| {
        let mut v = page(area);
        let normal = render(area, &v, ctx);
        assert!(node(&normal, "reading").actionable);
        assert!(
            !normal
                .nodes
                .iter()
                .any(|n| matches!(n.id.as_str(), "screen/web.copy" | "screen/web.paste"))
        );
        let title = "山e\u{301}海".repeat(19);
        Arc::make_mut(&mut v.page).items[0].text = format!("  {title}\n\nshort  ");
        v.set_reading(true, area);
        assert_eq!(v.resume_focus(), Control::Canvas);
        assert_eq!(v.lines.len(), 9);
        let snap = render(area, &v, ctx);
        let body = layout(area, &v).body;
        for (row, line) in v.lines.iter().enumerate() {
            let visible = &snap.lines[body.y as usize + row];
            if row % 2 == 1 {
                assert!(visible.trim().is_empty());
            } else {
                assert_eq!(visible.trim(), line.text);
                let x = body.x as usize + (body.width as usize - line.text.width()) / 2;
                assert_eq!(visible.find(line.text.as_str()), Some(x));
            }
        }
        assert_eq!(v.lines[4].text, "short");
        assert_eq!(v.lines[6].text, "下一页");
        assert!(v.lines[8].text.contains("日落"));
        assert!(node(&snap, "reading").text.contains("Exit reading"));
        assert!(
            !snap
                .nodes
                .iter()
                .any(|n| n.id.starts_with("screen/web.item."))
        );
        assert!(v.find_text("提交", false).is_none());
        assert_eq!(v.find_text(&title, false), Some(0));
        assert_eq!(v.selected_text().as_deref(), Some(title.as_str()));
        v.set_reading(false, area);
        assert!(render(area, &v, ctx).nodes.iter().any(|n| {
            n.id.starts_with("screen/web.item.") && n.text.contains("提交") && n.actionable
        }));
    });
}

#[test]
fn reading_centers_loaded_pictures_and_crops_after_scrolling() {
    matrix(|area, ctx| {
        let mut v = page(area);
        let page = Arc::make_mut(&mut v.page);
        page.items = vec![
            page.items[0].clone(),
            page.items[9].clone(),
            page.items[1].clone(),
        ];
        page.items[1].url = "https://example.test/lake.png".into();
        page.images.insert(
            page.items[1].url.clone(),
            Frame {
                id: 42,
                tab: page.tab,
                width: 320,
                height: 256,
                rgba: [20, 80, 130, 180].repeat(320 * 256).into(),
                jpeg: None,
            },
        );
        v.image_support = true;
        v.set_reading(true, area);
        let body = layout(area, &v).body;
        let mut terminal =
            Terminal::new(TestBackend::new(area.right() + 1, area.bottom() + 2)).unwrap();
        let mut cache = TerminalImageCache::default();
        for scroll in [0, 6] {
            v.scroll = scroll;
            cache.capture_workspace(area);
            terminal
                .draw(|f| render_browser_images(f, area, &v, ctx, &mut cache, None))
                .unwrap();
            let images = cache.take_workspace_images();
            assert_eq!(images.len(), 1);
            let img = &images[0];
            assert_eq!(img.area.x, (body.width - 40) / 2);
            assert_eq!(img.area.width, 40);
            assert_eq!(img.area.y, if scroll == 0 { 4 } else { 2 });
            assert_eq!(img.source[1], if scroll == 0 { 0 } else { 64 });
            assert!(img.area.y + img.area.height <= body.bottom() - area.y);
            assert_eq!(img.source[3], u32::from(img.area.height) * 16);
        }
    });
}

#[test]
fn text_mode_preserves_form_focus_and_masks_passwords_in_all_automation_output() {
    matrix(|area, ctx| {
        let mut view = page(area);
        assert_eq!(view.resume_focus(), Control::Row(3));
        assert_eq!(view.lines[5].text, "城市  上海 ▾");
        let snap = render(area, &view, ctx);
        assert_eq!(node(&snap, "item.2.1").role, "link");
        assert!(node(&snap, "item.3.2").text.contains("林海"));
        assert_eq!(node(&snap, "item.6.5").role, "combobox");
        assert!(node(&snap, "item.7.6").selected);
        assert!(!node(&snap, "item.8.7").selected);
        assert!(node(&snap, "tab7").selected);
        assert!(snap.lines.join("\n").contains("日落"));
        // Inject an unmasked sentinel to check UI masking independently of the CDP decoder.
        let secret = "NEVER_EXPORT";
        Arc::make_mut(&mut view.page).items[3].value = secret.into();
        view.wrap_width = 0;
        view.reflow(area.width - 1);
        view.selection = Some(((4, 4), (2, 0)));
        assert!(!view.selected_text().unwrap().contains(secret));
        let snap = render(area, &view, ctx);
        let password = node(&snap, "item.4.3");
        assert!(password.sensitive && password.focused);
        assert_eq!(password.text, "••••");
        let exported = format!("{snap:?}");
        assert!(!exported.contains("NEV") && !exported.contains("EXPORT"));
        view.panel_to(Panel::Find, Control::Field);
        view.field.set_value("北海");
        let snap = render(area, &view, ctx);
        assert!(node(&snap, "field").focused);
        assert!(node(&snap, "field").text.contains("北海"));
    });
}

#[test]
fn portrait_panes_wrap_the_full_new_tab_and_empty_page_messages() {
    matrix_at(&[(48, 20), (48, 48)], |area, ctx| {
        let mut v = page(area);
        v.lines = Arc::default();
        v.focus = Control::Address;
        Arc::make_mut(&mut v.page).items.clear();
        for label in [Label::NoText, Label::Ready] {
            if label == Label::Ready {
                Arc::make_mut(&mut v.page).url = "about:blank".into();
            }
            let hint = format!("{} End", "宽字符 e\u{301} ".repeat(6));
            Arc::make_mut(&mut v.labels).insert(label, hint.into());
            let snapshot = render(area, &v, ctx);
            let body = layout(area, &v).body;
            assert!(
                snapshot.lines[body.y as usize..body.bottom() as usize]
                    .iter()
                    .any(|line| line.contains("End"))
            );
        }
    });
}

#[test]
fn portrait_panes_keep_navigation_find_and_footer_controls_reachable() {
    matrix_at(&[(48, 20), (48, 48)], |area, ctx| {
        let mut v = page(area);
        Arc::make_mut(&mut v.labels).insert(Label::ModeImage, "Original view".into());
        v.focus = Control::Address;
        v.address.set_value("草稿 e\u{301}");
        for loading in [false, true] {
            if loading {
                Arc::make_mut(&mut v.page).loading = true;
                Arc::make_mut(&mut v.data).bookmarks.push(Bookmark {
                    title: v.page.title.clone(),
                    url: v.page.url.clone(),
                });
                v.panel_to(Panel::Find, Control::Field);
            }
            let l = layout(area, &v);
            assert!(l.rect(Control::Address).unwrap().width >= 12);
            assert!(!l.body.is_empty() && !l.status.is_empty());
            for c in [
                Control::Back,
                Control::Forward,
                if loading {
                    Control::Refresh
                } else {
                    Control::Go
                },
                Control::Star,
                Control::Downloads,
                Control::More,
            ] {
                assert!(l.rect(c).unwrap().bottom() <= l.body.y);
            }
            if loading {
                for c in [Control::Field, Control::Apply, Control::Close] {
                    assert!(l.rect(c).unwrap().bottom() <= l.body.y);
                }
            }
            for c in [
                Control::Reading,
                Control::Find,
                Control::ZoomOut,
                Control::ZoomIn,
                Control::Mode,
            ] {
                let rect = l.rect(c).unwrap();
                assert!(rect.y >= l.body.bottom() && rect.intersection(l.status).is_empty());
            }
            let snap = render(area, &v, ctx);
            assert!(node(&snap, "address").text.contains("草稿 e\u{301}"));
        }
    });
}

#[test]
fn tab_pairs_and_new_tab_shortcuts_share_their_pointer_and_capture_bounds() {
    matrix(|area, ctx| {
        let mut v = page(area);
        let l = layout(area, &v);
        let mut right = area.x;
        for tab in &v.tabs {
            if let Some(rect) = l.rect(Control::Tab(tab.id)) {
                let close = l.rect(Control::CloseTab(tab.id)).unwrap();
                assert_eq!((rect.y, close.y, close.x), (area.y, area.y, rect.right()));
                right = close.right();
            }
        }
        assert_eq!(l.rect(Control::New).unwrap().x, right + 1);
        let mut x = area.x;
        for control in [
            Control::Back,
            Control::Forward,
            Control::Address,
            Control::Go,
            Control::Star,
            Control::Downloads,
            Control::More,
        ] {
            let rect = l.rect(control).unwrap();
            assert!(rect.x >= x);
            assert_eq!(rect.y, area.y + 1);
            x = rect.right();
        }
        let snap = render(area, &v, ctx);
        assert!(node(&snap, "closetab").actionable);
        assert!(node(&snap, "closetab5").actionable);
        v.page = Arc::new(Page {
            tab: 7,
            url: "about:blank".into(),
            ..Default::default()
        });
        v.lines = Arc::default();
        v.focus = Control::Address;
        v.address.set_value("");
        v.editing = None;
        v.image_support = true;
        v.graphics_override = Some(true);
        let empty = render(area, &v, ctx);
        assert!(empty.lines.join("\n").contains(&v.label(Label::Ready)));
        Arc::make_mut(&mut v.data).bookmarks = (0..53)
            .map(|i| Bookmark {
                title: format!("{i} 北海 Café 冬日景色"),
                url: format!("https://example.test/{i}"),
            })
            .collect();
        let l = layout(area, &v);
        assert!(l.rect(Control::Canvas).is_none());
        assert!(l.rect(Control::Scroll).is_some());
        let first = l.rect(Control::Shortcut(0)).unwrap();
        assert_eq!(first.height, 3);
        assert_eq!(first.y, l.rect(Control::Shortcut(3)).unwrap().y);
        assert_eq!(first.y + 4, l.rect(Control::Shortcut(4)).unwrap().y);
        assert!(
            node(&render(area, &v, ctx), "shortcut0")
                .text
                .contains("北海")
        );
        v.set_offset(usize::MAX, l.body.height);
        let last = layout(area, &v).rect(Control::Shortcut(52)).unwrap();
        assert!((last.x + last.width / 2).abs_diff(area.x + area.width / 2) <= 1);
        render(area, &v, ctx);
        Arc::make_mut(&mut v.page).url = "https://example.test/".into();
        assert!(layout(area, &v).rect(Control::Shortcut(52)).is_none());
    });
}

#[test]
fn selection_includes_whole_graphemes_and_uses_wrapped_row_offsets() {
    matrix(|area, ctx| {
        let mut view = page(area);
        let text = "界e\u{301}山".repeat(2000);
        let items = &mut Arc::make_mut(&mut view.page).items;
        items.truncate(1);
        items[0].text = text.clone();
        view.wrap_width = 0;
        view.reflow(area.width - 1);
        assert!(
            view.lines
                .iter()
                .all(|line| line.text.width() < area.width as usize)
        );
        let last = view.lines.len() - 1;
        view.selection = Some(((last, u16::MAX), (0, 0)));
        assert_eq!(view.selected_text().as_deref(), Some(text.as_str()));
        view.selection = Some(((0, 1), (0, 2)));
        assert_eq!(view.selected_text().as_deref(), Some("界e\u{301}"));
        let height = layout(area, &view).body.height;
        view.set_offset(usize::MAX, height);
        let l = layout(area, &view);
        assert_eq!(
            l.hit((l.body.x, l.body.bottom() - 1)),
            Some(Control::Row(last))
        );
        assert_eq!(l.hit((l.body.right() - 1, l.body.y)), Some(Control::Scroll));
        render(area, &view, ctx);
    });
}

#[test]
fn startup_offers_direct_install_and_keeps_settings_available() {
    matrix(|area, ctx| {
        let mut view = BrowserView {
            labels: labels(),
            ..Default::default()
        };
        view.engine.directory = "内核/Brave".into();
        view.offer_install = true;
        view.focus = Control::Install;
        let first = render(area, &view, ctx);
        assert!(node(&first, "install").focused);
        assert!(
            node(&first, "install")
                .text
                .contains(&view.label(Label::Install))
        );
        assert!(!node(&first, "settings").focused);
        view.engine.available = Some(Release {
            version: "1.2.3".into(),
            size: 20 << 20,
        });
        let snap = render(area, &view, ctx);
        let text = snap.lines.join("\n");
        for part in [
            "内核/Brave",
            "1.2.3",
            "20.0 MiB",
            &view.label(Label::Source),
        ] {
            assert!(text.contains(part));
        }
        assert_eq!(node(&snap, "install").rect, node(&first, "install").rect);
        assert_eq!(node(&snap, "settings").rect, node(&first, "settings").rect);
        view.offer_install = false;
        view.focus = Control::Settings;
        view.engine.progress = Some(Progress {
            phase: Phase::Downloading,
            downloaded: 2 << 20,
            total: 20 << 20,
        });
        let snap = render(area, &view, ctx);
        assert!(snap.lines.join("\n").contains("2.0 MiB / 20.0 MiB"));
        let title = view.label(Label::Engine);
        let row = first
            .lines
            .iter()
            .position(|line| line.contains(&title))
            .unwrap();
        assert_eq!(snap.lines[row], first.lines[row]);
        assert!(layout(area, &view).rect(Control::Install).is_none());
        assert_eq!(node(&snap, "settings").rect, node(&first, "settings").rect);
        view.engine.progress = None;
        view.engine.damaged = true;
        view.engine.recovery.can_reinstall = true;
        assert!(
            render(area, &view, ctx)
                .lines
                .join("\n")
                .contains(&i18n::tr!("browser-engine-repair"))
        );
        view.engine.recovery = Default::default();
        assert!(
            render(area, &view, ctx)
                .lines
                .join("\n")
                .contains(&i18n::tr!("browser-engine-replace"))
        );

        view.panel_to(Panel::Menu, Control::Settings);
        let snap = render(area, &view, ctx);
        assert!(node(&snap, "settings").focused);
        for id in [
            "bookmarks",
            "history",
            "downloads",
            "copyaddress",
            "refresh",
        ] {
            assert_eq!(node(&snap, id).rect.x, node(&snap, "settings").rect.x);
        }
        for id in ["searchengine", "clearsites", "deletedata", "engine"] {
            assert!(
                !snap
                    .nodes
                    .iter()
                    .any(|n| n.id.ends_with(&format!("web.{id}")))
            );
        }
        view.panel_to(Panel::ConfirmHistory, Control::Cancel);
        let snap = render(area, &view, ctx);
        assert!(view.modal() && node(&snap, "cancel").focused);
        assert!(node(&snap, "apply").actionable);
    });
}

#[test]
fn filtered_library_and_form_controls_follow_the_visibly_selected_row() {
    matrix(|area, ctx| {
        let mut view = page(area);
        let data = Arc::make_mut(&mut view.data);
        data.bookmarks = ["首页", "书签甲", "书签乙"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| Bookmark {
                title: title.into(),
                url: format!("https://example.test/{i}"),
            })
            .collect();
        data.history = data.bookmarks.clone();
        for panel in [Panel::Bookmarks, Panel::History] {
            view.panel_to(panel, Control::Row(1));
            view.field.set_value("书签");
            view.selected = 1;
            let snap = render(area, &view, ctx);
            assert_eq!(view.selected_item(), Some(2));
            assert!(node(&snap, "row.1").text.contains("书签乙"));
            assert!(node(&snap, "open").actionable);
            if panel == Panel::Bookmarks {
                assert!(node(&snap, "edit").actionable && node(&snap, "remove").actionable);
            } else {
                assert!(node(&snap, "clearhistory").actionable);
            }
        }
        view.panel_to(Panel::Bookmark(Some(2)), Control::Field);
        view.field.set_value("书签乙");
        view.url.set_value("https://example.test/2");
        let snap = render(area, &view, ctx);
        assert!(node(&snap, "field").text.contains("书签乙"));
        assert!(node(&snap, "url").text.contains("https://example.test/2"));
        assert!(node(&snap, "apply").actionable);
        view.field.set_value("");
        view.panel_to(Panel::Select(6), Control::Row(1));
        view.selected = 1;
        let snap = render(area, &view, ctx);
        assert!(node(&snap, "row.1").text.contains("上海"));
        view.focus = Control::Field;
        view.field.set_value("海");
        view.selected = 0;
        let snap = render(area, &view, ctx);
        assert_eq!(view.selected_item(), Some(1));
        assert!(node(&snap, "row.0").text.contains("上海"));
        assert!(node(&snap, "field").focused);
        view.field.set_value("深圳");
        let snap = render(area, &view, ctx);
        assert!(view.selected_item().is_none());
        assert!(!snap.nodes.iter().any(|n| n.id.ends_with("web.apply")));
        view.field.set_value("");
        view.dialog = Some(Dialog {
            id: 2,
            tab: 7,
            origin: "https://dialog.example.org".into(),
            kind: "prompt".into(),
            message: "输入名字".into(),
            default: String::new(),
        });
        view.panel_to(Panel::Dialog, Control::Field);
        view.field.set_value("王明");
        let snap = render(area, &view, ctx);
        assert!(snap.lines.join("\n").contains("输入名字"));
        assert!(snap.lines.join("\n").contains("https://dialog.example.org"));
        assert!(node(&snap, "field").text.contains("王明"));
        view.upload = Some(Upload {
            origin: "https://uploads.example.org".into(),
            id: 3,
            multiple: true,
            accept: ".png,.jpg".into(),
        });
        view.panel_to(Panel::Upload, Control::Cancel);
        let snap = render(area, &view, ctx);
        let text = snap.lines.join("\n");
        assert!(
            text.contains(".png,.jpg")
                && text.contains("https://uploads.example.org")
                && !text.contains(&view.page.url)
        );
        assert!(node(&snap, "cancel").focused && node(&snap, "apply").actionable);
    });
}

#[test]
fn download_list_keeps_its_heading_and_actions_match_the_selected_transfer() {
    matrix(|area, ctx| {
        let mut view = page(area);
        view.panel_to(Panel::Downloads, Control::Close);
        let heading = view.label(Label::Downloads);
        let empty = render(area, &view, ctx);
        assert!(empty.lines[area.y as usize].contains(&heading));
        assert!(empty.lines.join("\n").contains(&i18n::tr!("web-empty")));
        let file: std::path::PathBuf = "Downloads/音乐.wav".into();
        let mut transfer = Transfer {
            info: Download {
                id: "a".into(),
                url: "https://example.test/song".into(),
                name: "音乐.wav".into(),
                received: 1024,
                total: Some(4096),
                state: DownloadState::InProgress,
            },
            target: None,
            saved: None,
            failure: None,
            speed: 512,
            saving: false,
        };
        view.transfers.push(transfer.clone());
        view.panel_to(Panel::Save(0), Control::Apply);
        let text = render(area, &view, ctx).lines.join("\n");
        for part in [
            "音乐.wav",
            "4.0 KiB",
            "https://example.test/song",
            &view.label(Label::DownloadConfirm),
        ] {
            assert!(text.contains(part));
        }
        view.panel_to(Panel::Downloads, Control::Row(0));
        let waiting = render(area, &view, ctx);
        assert!(waiting.lines[area.y as usize].contains(&heading));
        assert_eq!(node(&waiting, "open").name, i18n::tr!("web-save-as"));
        transfer.info.id = "b".into();
        transfer.target = Some(file.clone());
        view.transfers.push(transfer);
        let active = render(area, &view, ctx);
        assert_eq!(view.selected_item(), Some(1));
        assert!(
            node(&active, "row.0")
                .text
                .contains("1.0 KiB / 4.0 KiB  512 B/s")
        );
        assert!(node(&active, "canceldownload").actionable);
        assert!(layout(area, &view).rect(Control::Open).is_none());
        for (state, label) in [
            (DownloadState::Cancelled, i18n::tr!("web-cancelled")),
            (DownloadState::Failed, i18n::tr!("web-download-failed")),
        ] {
            view.transfers[1].info.state = state;
            let ended = render(area, &view, ctx);
            assert!(node(&ended, "row.0").text.contains(&label));
            let bounds = layout(area, &view);
            assert!(bounds.rect(Control::Open).is_none());
            assert!(bounds.rect(Control::CancelDownload).is_none());
        }
        view.transfers[1].info.state = DownloadState::Finished(file.clone());
        view.transfers[1].saved = Some(file);
        let saved = render(area, &view, ctx);
        assert!(node(&saved, "folder").actionable && node(&saved, "open").actionable);
        assert!(layout(area, &view).rect(Control::CancelDownload).is_none());
    });
}

#[test]
fn graphics_mode_is_clipped_to_the_page_and_does_not_replay_other_tabs() {
    matrix(|area, ctx| {
        let mut view = page(area);
        view.image_support = true;
        view.graphics_override = Some(true);
        view.focus = Control::Canvas;
        let snap = render(area, &view, ctx);
        let canvas = node(&snap, "canvas");
        assert!(canvas.focused);
        for action in ["click", "drag", "scroll"] {
            assert!(canvas.actions.iter().any(|a| a == action));
        }
        let l = layout(area, &view);
        assert_eq!(l.rect(Control::Canvas), Some(l.body));
        assert_eq!(l.body.bottom(), l.status.y);
        assert!(l.rect(Control::Row(0)).is_none());
        let [cw, ch] = view.cell;
        let width = u32::from(l.body.width) * u32::from(cw);
        let height = u32::from(l.body.height) * u32::from(ch);
        view.frame = Some(Frame {
            id: 42,
            tab: view.page.tab,
            width,
            height,
            rgba: [20, 80, 130, 255].repeat((width * height) as usize).into(),
            jpeg: None,
        });
        let mut terminal =
            Terminal::new(TestBackend::new(area.right() + 1, area.bottom() + 2)).unwrap();
        let mut cache = TerminalImageCache::default();
        let mut capture = |model: &BrowserView| {
            cache.capture_workspace(area);
            terminal
                .draw(|f| render_browser_images(f, area, model, ctx, &mut cache, None))
                .unwrap();
            cache.take_workspace_images()
        };
        let images = capture(&view);
        assert_eq!(images.len(), 1);
        let image = &images[0];
        assert_eq!(image.source, [0, 0, width, height]);
        assert_eq!(image.cell_size, view.cell);
        assert_eq!(image.preview_id, Some(view.page.document));
        view.frame.as_mut().unwrap().id += 1;
        let next = capture(&view);
        assert_eq!(next[0].preview_id, image.preview_id);
        assert_ne!(next[0].image_id, image.image_id);
        assert_eq!(image.visible, [image.area]);
        assert_eq!(
            (
                image.area.x,
                image.area.y,
                image.area.width,
                image.area.height
            ),
            (0, 2, l.body.width, l.body.height)
        );
        view.frame.as_mut().unwrap().tab = 3;
        assert!(capture(&view).is_empty());
        view.frame.as_mut().unwrap().tab = view.page.tab;
        view.panel_to(Panel::Menu, Control::Close);
        assert!(capture(&view).is_empty());
        view.panel_to(Panel::Web, Control::Row(3));
        view.image_support = false;
        assert!(capture(&view).is_empty());
        let fallback = render(area, &view, ctx);
        assert!(node(&fallback, "item.4.3").sensitive);
        if area.width == 106 {
            for (protocol, prefix) in [
                (EditorGraphicsProtocol::Kitty, "\x1b_G"),
                (EditorGraphicsProtocol::Sixel, "\x1bP"),
                (EditorGraphicsProtocol::Iterm2, "\x1b]1337;File=inline=1"),
            ] {
                let probe = TerminalGraphicsProbe::from_terminal_capabilities(
                    protocol, cw, ch, false, false,
                );
                let mut host = TerminalImageCache::default();
                terminal
                    .draw(|f| host.render_workspace(f, area, &images, probe.picker().unwrap()))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                assert!(buffer[(l.body.x, l.body.y)].symbol().contains(prefix));
                assert!(!buffer[(l.body.x, l.status.y)].symbol().contains(prefix));
            }
        }
    });
}

#[test]
fn text_view_wraps_words_and_preserves_hard_breaks_when_copying() {
    let mut view = page(Rect::new(1, 2, 106, 16));
    let items = &mut Arc::make_mut(&mut view.page).items;
    items.truncate(1);
    let text = "Hello world\n\n中文 e\u{301} xxxxxxxxxxxx";
    items[0].text = text.into();
    view.reflow(8);
    assert_eq!(view.lines[0].text, "Hello ");
    assert_eq!(view.lines[1].text, "world");
    assert!(view.lines.iter().all(|line| line.text.width() <= 8));
    view.selection = Some(((0, 0), (view.lines.len() - 1, u16::MAX)));
    assert_eq!(view.selected_text().as_deref(), Some(text));
}

#[test]
fn resizing_the_text_view_keeps_focus_on_the_same_field() {
    let mut view = page(Rect::new(1, 2, 106, 16));
    Arc::make_mut(&mut view.page).items[0].text = "A long title ".repeat(6);
    view.reflow(15);
    let Control::Row(focus) = view.focus else {
        panic!()
    };
    assert!(focus > 3);
    assert_eq!(view.lines[focus].index, 3);
    view.reflow(92);
    assert_eq!(view.focus, Control::Row(3));
}

#[test]
fn find_matches_text_across_soft_wraps_and_skips_secrets() {
    let mut view = page(Rect::new(1, 2, 106, 16));
    let items = &mut Arc::make_mut(&mut view.page).items;
    items.truncate(4);
    items[0].text = "参考 abcDEFghi next x x".into();
    items[3].value = "restricted".into();
    view.reflow(8);
    assert_eq!(view.find_text("abcDEFghi", false), Some(0));
    assert_eq!(view.selected_text().as_deref(), Some("abcDEFghi"));
    assert!(view.find_text("x", false).is_some());
    let first = view.selection;
    assert!(view.find_text("x", false).is_some());
    assert_ne!(first, view.selection);
    assert!(view.find_text("x", true).is_some());
    assert_eq!(first, view.selection);
    assert!(view.find_text("参考 ABC", false).is_some());
    assert_eq!(view.selected_text().as_deref(), Some("参考 abc"));
    assert_eq!(view.find_text("restricted", false), None);
    assert_eq!(view.find_text("•••", false), None);
}

#[test]
fn initial_blank_preserves_the_draft_but_a_new_tab_focuses_its_address() {
    let mut view = BrowserView::default();
    view.panel_to(Panel::Web, Control::Canvas);
    view.address.set_value("https://example.org/");
    view.update_page(
        Page {
            tab: 1,
            url: "about:blank".into(),
            ..Default::default()
        },
        108,
    );
    assert_eq!(view.focus, Control::Canvas);
    assert_eq!(view.address.value(), "https://example.org/");
    view.update_page(
        Page {
            tab: 2,
            url: "about:blank".into(),
            ..Default::default()
        },
        108,
    );
    assert_eq!(view.focus, Control::Address);
    assert!(view.address.value().is_empty());
    view.address.set_value("draft");
    view.update_page(
        Page {
            tab: 2,
            document: 2,
            url: "https://example.org/".into(),
            ..Default::default()
        },
        108,
    );
    assert_eq!(view.address.value(), "draft");
}
