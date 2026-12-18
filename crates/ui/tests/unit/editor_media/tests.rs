use super::*;
use ratatui::{Terminal, backend::TestBackend, style::Style};
use workspace_protocol::{
    LayoutGeneration, Rect as WorkspaceRect, Size as WorkspaceSize, WindowFrame,
};

#[test]
fn rgba_preparation_rejects_wrong_buffer_length() {
    let error = rgba_image(2, 3, vec![0; 23]).unwrap_err();
    assert!(matches!(
        error,
        EditorMediaError::InvalidRgbaLength {
            width: 2,
            height: 3,
            expected: 24,
            actual: 23,
        }
    ));
}

#[test]
fn pure_capabilities_select_protocols_and_measured_render_geometry() {
    for protocol in [
        EditorGraphicsProtocol::Kitty,
        EditorGraphicsProtocol::Sixel,
        EditorGraphicsProtocol::Iterm2,
    ] {
        let probe = TerminalGraphicsProbe::from_terminal_capabilities(protocol, 5, 10, true, false);
        let prepared = probe
            .picker()
            .unwrap()
            .prepare(DynamicImage::new_rgba8(100, 100), Rect::new(0, 0, 40, 40))
            .unwrap();
        assert_eq!(prepared.protocol(), Some(protocol));
        assert_eq!(prepared.render_size(), Size::new(20, 10));
        assert!(matches!(
            (&prepared.image, protocol),
            (
                PreparedImage::Native(Protocol::Kitty(_)),
                EditorGraphicsProtocol::Kitty
            ) | (
                PreparedImage::Native(Protocol::Sixel(_)),
                EditorGraphicsProtocol::Sixel
            ) | (
                PreparedImage::Native(Protocol::ITerm2(_)),
                EditorGraphicsProtocol::Iterm2
            )
        ));
    }

    let default = TerminalGraphicsProbe::from_terminal_capabilities(
        EditorGraphicsProtocol::Kitty,
        10,
        20,
        false,
        false,
    );
    let prepared = default
        .picker()
        .unwrap()
        .prepare(DynamicImage::new_rgba8(100, 100), Rect::new(0, 0, 40, 40))
        .unwrap();
    assert_eq!(prepared.render_size(), Size::new(10, 5));
}

#[test]
fn iterm_image_targets_cells_and_preserves_the_windows_cursor_workaround() {
    for tmux in [false, true] {
        let packet = prepare_iterm2(DynamicImage::new_rgba8(16, 16), Size::new(4, 2), tmux)
            .unwrap()
            .data;
        assert!(packet.contains("width=4;height=2;preserveAspectRatio=0;"));
        assert_eq!(packet.contains("\x1bPtmux;"), tmux);
        assert_eq!(packet.starts_with("\x1b[?25h"), cfg!(windows));
        assert_eq!(packet.ends_with("\x1b[?25l"), cfg!(windows));
        assert!(!packet.contains("\x1b[?2026"));
    }
}

#[test]
fn workspace_icons_center_and_capture_the_same_pixels_as_the_fallback() {
    let picker = EditorImagePicker::for_workspace(2, 4);
    let area = Rect::new(3, 3, 10, 4);
    let content = Rect::new(2, 2, 12, 8);
    let pixels = [220, 100, 40, 128].repeat(8 * 8);
    let image = picker.prepare_rgba(8, 8, pixels, area).unwrap();
    assert_eq!(image.render_size(), Size::new(4, 2));
    let mut terminal = Terminal::new(TestBackend::new(16, 10)).unwrap();
    let expected = workspace_protocol::Rect {
        x: 4,
        y: 2,
        width: 4,
        height: 2,
    };
    let mut previous = None;
    for background in [Color::Black, Color::Black, Color::Blue] {
        let capture = WorkspaceIconCapture::begin(content);
        let rendered = terminal
            .draw(|frame| {
                frame
                    .buffer_mut()
                    .set_style(area, Style::default().bg(background));
                image.render_centered(frame, area);
            })
            .unwrap();
        let source =
            crate::capture_workspace_frame(LayoutGeneration(1), rendered.buffer, content, None);
        let images = capture.finish(&source);
        let [asset] = &images[..] else {
            panic!("expected one icon placement")
        };
        assert_eq!(asset.area, expected);
        assert_eq!(asset.visible, [expected]);
        assert_eq!([asset.width, asset.height], [8, 8]);
        assert_eq!(asset.image_id >> 63, 1);
        let cell = &terminal.backend().buffer()[(6, 4)];
        assert!(!cell.symbol().contains(char::is_control));
        let rgb = crate::theme::color_rgb(cell.bg).unwrap();
        assert_eq!(asset.rgba[..4], [rgb.0, rgb.1, rgb.2, 255]);
        let key = (background, asset.image_id);
        if let Some((old_background, old_id)) = previous {
            assert_eq!(old_background == background, old_id == asset.image_id);
        }
        previous = Some(key);
    }
}

#[test]
fn workspace_icon_hover_keeps_the_last_native_image_until_the_background_is_ready() {
    let area = Rect::new(0, 0, 4, 2);
    let picker = EditorImagePicker::for_workspace(2, 4);
    let icon = picker
        .prepare_rgba(8, 8, [220, 100, 40, 128].repeat(64), area)
        .unwrap();
    let other = picker
        .prepare_rgba(8, 8, [10, 40, 90, 255].repeat(64), area)
        .unwrap();
    let native =
        EditorImagePicker::from_terminal_capabilities(EditorGraphicsProtocol::Iterm2, 2, 4, false);
    let mut worker = Terminal::new(TestBackend::new(4, 2)).unwrap();
    let mut host = Terminal::new(TestBackend::new(4, 2)).unwrap();
    let mut cache = crate::TerminalImageCache::default();
    let mut pending: Option<crate::WorkspaceImageRequest> = None;
    let mut draw = |icon: &PreparedEditorImage, background, finish_previous: bool| {
        if finish_previous {
            let request = pending.take().unwrap();
            let encoded = request.encode();
            assert!(cache.finish_workspace_image(request, encoded).is_none());
        }
        let capture = WorkspaceIconCapture::begin(area);
        let rendered = worker
            .draw(|frame| {
                frame
                    .buffer_mut()
                    .set_style(area, Style::new().bg(background));
                icon.render(frame, area);
            })
            .unwrap();
        let source =
            crate::capture_workspace_frame(LayoutGeneration(1), rendered.buffer, area, None);
        let images = capture.finish(&source);
        let output = host
            .draw(|frame| {
                frame.buffer_mut().clone_from(rendered.buffer);
                cache.render_workspace_with(
                    frame,
                    area,
                    &images,
                    &native,
                    Color::Black,
                    Some(&mut |request| {
                        pending = Some(request.clone());
                        None
                    }),
                );
            })
            .unwrap();
        output.buffer[(0, 0)].clone()
    };

    draw(&icon, Color::Black, false);
    let normal = draw(&icon, Color::Black, true);
    assert!(normal.symbol().contains("\x1b]1337;File="));
    assert_eq!(draw(&icon, Color::Blue, false), normal);
    // The pointer has left by the time the first hover finishes encoding.
    assert_eq!(draw(&icon, Color::Black, true), normal);
    assert_eq!(draw(&icon, Color::Blue, false), normal);
    let hovered = draw(&icon, Color::Blue, true);
    assert!(hovered.symbol().contains("\x1b]1337;File="));
    assert_ne!(hovered.symbol(), normal.symbol());
    assert_eq!(draw(&icon, Color::Black, false), hovered);
    assert_eq!(draw(&icon, Color::Black, true), normal);
    let replacement = draw(&other, Color::Black, false);
    assert!(!replacement.symbol().contains('\x1b'));
    assert_eq!(replacement.bg, Color::Rgb(10, 40, 90));
}

#[test]
fn workspace_icon_visibility_keeps_final_text_and_styles_uncovered() {
    let content = Rect::new(2, 1, 12, 8);
    let area = Rect::new(5, 3, 4, 3);
    let icon = EditorImagePicker::for_workspace(2, 4)
        .prepare_rgba(8, 12, [25, 100, 200, 255].repeat(96), area)
        .unwrap();
    let mut worker = Terminal::new(TestBackend::new(16, 10)).unwrap();
    let capture = WorkspaceIconCapture::begin(content);
    let rendered = worker
        .draw(|frame| {
            icon.render(frame, area);
            let buffer = frame.buffer_mut();
            buffer[(4, 3)].set_symbol("界");
            buffer[(6, 3)].set_symbol("!");
            buffer[(7, 3)].set_bg(Color::Red);
        })
        .unwrap();
    let source =
        crate::capture_workspace_frame(LayoutGeneration(1), rendered.buffer, content, None);
    assert!(source.cells[2 * usize::from(content.width) + 3].skip);
    let images = capture.finish(&source);
    assert_eq!(images.len(), 1);
    assert_eq!(
        images[0].visible,
        [
            WorkspaceRect {
                x: 6,
                y: 2,
                width: 1,
                height: 1,
            },
            WorkspaceRect {
                x: 3,
                y: 3,
                width: 4,
                height: 2,
            },
        ]
    );
}

#[test]
fn workspace_icon_visibility_coalesces_only_matching_adjacent_runs() {
    let content = Rect::new(0, 1, 14, 6);
    let area = Rect::new(3, 2, 4, 4);
    let icon = EditorImagePicker::for_workspace(2, 4)
        .prepare_rgba(8, 16, [25, 100, 200, 255].repeat(128), area)
        .unwrap();
    let mut worker = Terminal::new(TestBackend::new(14, 8)).unwrap();
    let capture = WorkspaceIconCapture::begin(content);
    let rendered = worker
        .draw(|frame| {
            icon.render(frame, area);
            for (y, x) in (area.y..area.bottom()).zip([4, 5, 4, 4]) {
                frame.buffer_mut()[(x, y)].set_symbol("!");
            }
        })
        .unwrap();
    let source =
        crate::capture_workspace_frame(LayoutGeneration(1), rendered.buffer, content, None);
    let images = capture.finish(&source);
    let pieces = images[0]
        .visible
        .iter()
        .map(|piece| [piece.x, piece.y, piece.width, piece.height])
        .collect::<Vec<_>>();
    assert_eq!(
        pieces,
        [
            [3, 1, 1, 1],
            [5, 1, 2, 1],
            [3, 2, 2, 1],
            [6, 2, 1, 1],
            [3, 3, 1, 2],
            [5, 3, 2, 2]
        ]
    );
}

#[test]
fn workspace_icon_visibility_gives_overlap_to_the_last_drawn_icon() {
    let content = Rect::new(0, 1, 14, 6);
    let left_area = Rect::new(3, 2, 4, 2);
    let right_area = Rect { x: 4, ..left_area };
    let picker = EditorImagePicker::for_workspace(2, 4);
    let rgba = [25, 100, 200, 255].repeat(64);
    let left_icon = picker.prepare_rgba(8, 8, rgba.clone(), left_area).unwrap();
    let right_icon = picker.prepare_rgba(8, 8, rgba, right_area).unwrap();
    let mut worker = Terminal::new(TestBackend::new(14, 8)).unwrap();
    let capture = WorkspaceIconCapture::begin(content);
    let rendered = worker
        .draw(|frame| {
            left_icon.render(frame, left_area);
            left_icon.render(frame, right_area);
            right_icon.render(frame, right_area);
        })
        .unwrap();
    let source =
        crate::capture_workspace_frame(LayoutGeneration(1), rendered.buffer, content, None);
    let images = capture.finish(&source);
    let [left, right] = &images[..] else {
        panic!("expected two icon placements")
    };
    let PreparedImage::Workspace(top) = &right_icon.image else {
        unreachable!()
    };
    assert_eq!(
        right.image_id,
        top.raster.borrow().as_ref().unwrap().image_id
    );
    assert_eq!(
        left.visible,
        [WorkspaceRect {
            width: 1,
            ..left.area
        }]
    );
    assert_eq!(right.visible, [right.area]);
}

#[test]
fn workspace_icon_visibility_requires_matching_frame_dimensions_and_cells() {
    let content = Rect::new(0, 1, 14, 6);
    let area = Rect::new(10, 5, 4, 2);
    let icon = EditorImagePicker::for_workspace(2, 4)
        .prepare_rgba(8, 8, [25, 100, 200, 255].repeat(64), area)
        .unwrap();
    let mut worker = Terminal::new(TestBackend::new(14, 8)).unwrap();
    for frame in [
        WindowFrame::new(LayoutGeneration(1), WorkspaceSize::new(14, 5)),
        WindowFrame::with_cells(LayoutGeneration(1), WorkspaceSize::new(14, 6), Vec::new()),
    ] {
        let capture = WorkspaceIconCapture::begin(content);
        worker.draw(|frame| icon.render(frame, area)).unwrap();
        assert!(capture.finish(&frame).is_empty());
    }
}

#[test]
fn workspace_icon_stays_inside_the_host_pane_when_encoded_natively() {
    let mut worker = Terminal::new(TestBackend::new(14, 8)).unwrap();
    let picker = EditorImagePicker::for_workspace(2, 4);
    let area = Rect::new(2, 2, 8, 4);
    let image = picker
        .prepare_rgba(8, 8, [25, 100, 200, 255].repeat(64), area)
        .unwrap();
    let content = Rect::new(0, 1, 14, 6);
    let capture = WorkspaceIconCapture::begin(content);
    let rendered = worker
        .draw(|frame| image.render_centered(frame, area))
        .unwrap();
    let source =
        crate::capture_workspace_frame(LayoutGeneration(1), rendered.buffer, content, None);
    let images = capture.finish(&source);
    let native =
        EditorImagePicker::from_terminal_capabilities(EditorGraphicsProtocol::Iterm2, 2, 4, false);
    let mut host = Terminal::new(TestBackend::new(30, 12)).unwrap();
    let pane = Rect::new(10, 2, 14, 6);
    let mut cache = crate::TerminalImageCache::default();
    host.draw(|frame| {
        frame.buffer_mut()[(13, 4)].set_symbol("N");
        frame.buffer_mut()[(18, 4)].set_symbol("M");
        cache.render_workspace(frame, pane, &images, &native);
    })
    .unwrap();
    let buffer = host.backend().buffer();
    assert!(buffer[(14, 4)].symbol().contains("\x1b]1337;File="));
    assert_eq!(buffer[(13, 4)].symbol(), "N");
    assert_eq!(buffer[(18, 4)].symbol(), "M");
}

#[test]
fn protocol_footprint_is_centered_and_clamped_inside_its_allocation() {
    assert_eq!(
        centered_protocol_area(
            Rect::new(10, 5, 20, 6),
            Size {
                width: 8,
                height: 4,
            },
        ),
        Rect::new(16, 6, 8, 4)
    );
    assert_eq!(
        centered_protocol_area(
            Rect::new(10, 5, 4, 2),
            Size {
                width: 8,
                height: 4,
            },
        ),
        Rect::new(10, 5, 4, 2)
    );
}
