use super::*;
use crate::{CommandLineCell, TerminalGraphicsProbe};
use ratatui::{Terminal, backend::TestBackend, style::Color};

fn fragment() -> TerminalImageFragment {
    TerminalImageFragment {
        image_id: 42,
        width: 4,
        height: 2,
        rgba: Arc::from([
            255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 0,
            0, 255, 0, 255, 0, 255, 0, 255, 0, 255,
        ]),
        source: [0, 0, 4, 2],
        padding: [0; 4],
        cell_size: [2, 2],
        area: Rect::new(1, 1, 2, 1),
        z_index: 0,
    }
}

fn picker(protocol: EditorGraphicsProtocol, tmux: bool) -> EditorImagePicker {
    TerminalGraphicsProbe::from_terminal_capabilities(protocol, 8, 16, tmux, false)
        .picker()
        .unwrap()
        .clone()
}

#[test]
fn media_only_forwards_the_original_jpeg_to_an_unwrapped_iterm2_pane() {
    use EditorGraphicsProtocol::*;
    let mut bytes = Vec::new();
    let mut rgb = [0u8; 16 * 3];
    rgb[..24].fill(255);
    image::codecs::jpeg::JpegEncoder::new(&mut bytes)
        .encode(&rgb, 16, 1, image::ExtendedColorType::Rgb8)
        .unwrap();
    let media = workspace_protocol::JpegFrame {
        area: workspace_protocol::Rect {
            x: 1,
            y: 1,
            width: 4,
            height: 2,
        },
        jpeg: bytes.into(),
    };
    let context = crate::RenderContext::from_theme(
        &crate::TundraTheme::default_dark(),
        Default::default(),
        Default::default(),
    );
    let draw = |picker: Option<EditorImagePicker>, width| {
        let mut screen = Terminal::new(TestBackend::new(12, 8)).unwrap();
        screen
            .draw(|f| {
                render_workspace_media(
                    f,
                    Rect::new(2, 1, width, 4),
                    &media,
                    picker.as_ref(),
                    &context,
                )
            })
            .unwrap();
        screen.backend().buffer().clone()
    };
    let buffer = draw(Some(picker(Iterm2, false)), 6);
    let symbol = buffer[(3, 2)].symbol();
    assert!(symbol.contains("1337;File=inline=1;"));
    assert!(symbol.contains("width=4;height=2;"));
    assert!(symbol.contains(&base64_simd::STANDARD.encode_to_string(&media.jpeg)));
    for picker in [
        None,
        Some(picker(Kitty, false)),
        Some(picker(Sixel, false)),
        Some(picker(Iterm2, true)),
    ] {
        let buffer = draw(picker, 6);
        assert!(!buffer[(3, 2)].symbol().contains('\x1b'));
        assert_ne!(buffer[(3, 2)].bg, buffer[(6, 2)].bg);
    }
    let clipped = draw(Some(picker(Iterm2, false)), 3);
    assert!(!clipped[(3, 2)].symbol().contains('\x1b'));
    assert_eq!(clipped[(3, 2)].bg, clipped[(4, 2)].bg);
    assert_eq!(clipped[(5, 2)].bg, Color::Reset);
}

fn kitty_packets(symbol: &str, tmux: bool) -> (String, Vec<u8>) {
    let (_, escape, _) = ratatui_image::picker::cap_parser::Parser::tmux_start_escape_end(tmux);
    let start = format!("{escape}_G");
    let end = format!("{escape}\\");
    let chunks = symbol
        .split(&start)
        .skip(1)
        .map(|chunk| chunk.split_once(&end).unwrap().0.split_once(';').unwrap())
        .collect::<Vec<_>>();
    let mut decoded = Vec::new();
    for (index, (controls, payload)) in chunks.iter().enumerate() {
        assert!(payload.len() <= 4096 && payload.len() % 4 == 0);
        assert!(controls.ends_with(if index + 1 == chunks.len() {
            "m=0"
        } else {
            "m=1"
        }));
        decoded.extend(base64_simd::STANDARD.decode_to_vec(payload).unwrap());
    }
    (chunks[0].0.to_owned(), decoded)
}

#[test]
fn workspace_kitty_compresses_a_large_fitted_page_and_clears_it_after_hiding() {
    use std::io::Read as _;
    let area = workspace_protocol::Rect {
        x: 24,
        y: 2,
        width: 152,
        height: 98,
    };
    let width = u32::from(area.width) * 8;
    let height = u32::from(area.height) * 16;
    let image = workspace_protocol::Image {
        image_id: 42,
        preview_id: None,
        rows: None,
        width,
        height,
        rgba: Arc::from([162, 40, 20, 255].repeat((width * height) as usize)),
        source: [0, 0, width, height],
        padding: [0; 4],
        cell_size: [8, 16],
        area,
        visible: vec![area],
        z_index: 0,
    };

    for tmux in [false, true] {
        let picker = picker(EditorGraphicsProtocol::Kitty, tmux);
        let mut screen = Terminal::new(TestBackend::new(220, 104)).unwrap();
        let mut cache = TerminalImageCache::default();
        screen
            .draw(|frame| {
                cache.render_workspace(frame, frame.area(), std::slice::from_ref(&image), &picker)
            })
            .unwrap();
        let symbol = screen.backend().buffer()[(area.x, area.y)].symbol();
        let (controls, compressed) = kitty_packets(symbol, tmux);
        assert!(controls.contains("a=T,U=1,f=32,t=d,s=1216,v=1568,c=152,r=98,o=z,"));
        assert!(symbol.contains('\u{10eeee}'));
        assert!(compressed.len() < image.rgba.len() / 50);
        let mut pixels = Vec::new();
        flate2::read::ZlibDecoder::new(compressed.as_slice())
            .read_to_end(&mut pixels)
            .unwrap();
        assert_eq!(pixels.as_slice(), image.rgba.as_ref());

        let id = cache.entries.values().next().unwrap().kitty.unwrap().0;
        screen
            .draw(|frame| {
                cache.render_workspace(frame, frame.area(), std::slice::from_ref(&image), &picker)
            })
            .unwrap();
        assert!(
            !screen.backend().buffer()[(area.x, area.y)]
                .symbol()
                .contains("_G")
        );
        assert!(cache.take_cleanup().is_empty());
        screen
            .draw(|frame| cache.render_workspace(frame, frame.area(), &[], &picker))
            .unwrap();
        assert_eq!(screen.backend().buffer()[(area.x, area.y)].symbol(), " ");
        let (start, escape, end) =
            ratatui_image::picker::cap_parser::Parser::tmux_start_escape_end(tmux);
        assert_eq!(
            cache.take_cleanup(),
            format!("{start}{escape}_Ga=d,d=I,i={id}{escape}\\{end}").into_bytes()
        );
    }
}

#[test]
fn kitty_uses_unicode_placements_for_tmux_and_shared_previews() {
    let area = Rect::new(0, 0, 8, 4);
    let mut cache = TerminalImageCache::default();
    cache.capture_workspace(area);
    cache.capture_preview(area, area, &fragment(), 1, None);
    let mut images = cache.take_workspace_images();
    let mut terminal = Terminal::new(TestBackend::new(8, 4)).unwrap();
    for (tmux, shared) in [(false, false), (true, false), (false, true)] {
        if shared {
            let mut copy = images[0].clone();
            copy.area.x = 5;
            copy.visible[0] = copy.area;
            images.push(copy);
        }
        let frame = terminal
            .draw(|frame| {
                cache.render_workspace_with(
                    frame,
                    area,
                    &images,
                    &picker(EditorGraphicsProtocol::Kitty, tmux),
                    Color::Black,
                    Some(&mut |work| Some(work.encode())),
                );
            })
            .unwrap();
        for image in &images {
            let cell = &frame.buffer[(image.area.x, image.area.y)];
            assert_eq!(cell.symbol().contains('\u{10eeee}'), tmux || shared);
            assert_eq!(cell.symbol().contains("a=p,"), !tmux && !shared);
            assert_eq!(
                cell.diff_option,
                CellDiffOption::ForcedWidth(std::num::NonZeroU16::MIN)
            );
        }
    }
}

#[test]
fn opaque_sixel_and_iterm_updates_keep_the_previous_frame_until_the_new_pixels_arrive() {
    let area = Rect::new(0, 0, 8, 4);
    for backend in [
        EditorGraphicsProtocol::Sixel,
        EditorGraphicsProtocol::Iterm2,
    ] {
        let picker = picker(backend, false);
        let mut terminal = Terminal::new(TestBackend::new(8, 4)).unwrap();
        let mut cache = TerminalImageCache::default();
        let mut picture = fragment();
        picture.area.height = 2;
        picture.cell_size = [8, 16];
        let mut draw = |picture: &TerminalImageFragment| {
            cache.capture_workspace(area);
            cache.capture_preview(area, area, picture, 1, None);
            let images = cache.take_workspace_images();
            let mut work = Vec::new();
            terminal
                .draw(|frame| {
                    cache.render_workspace_with(
                        frame,
                        area,
                        &images,
                        &picker,
                        Color::Black,
                        Some(&mut |request| {
                            work.push(request.clone());
                            None
                        }),
                    );
                })
                .unwrap();
            let request = cache.workspace_image_batch(work, 1).pop().unwrap();
            let encoded = request.encode();
            assert!(cache.finish_workspace_image(request, encoded).is_none());
            terminal
                .draw(|frame| {
                    cache.render_workspace_with(
                        frame,
                        area,
                        &images,
                        &picker,
                        Color::Black,
                        Some(&mut |_| None),
                    );
                })
                .unwrap();
            let cell = &terminal.backend().buffer()[(picture.area.x, picture.area.y)];
            assert!(cell.symbol().contains("\x1bP") || cell.symbol().contains("]1337;File="));
            cell.symbol().contains("\x1b[2X")
        };
        assert!(draw(&picture));
        picture.image_id += 1;
        assert!(
            !draw(&picture),
            "{backend:?} cleared a complete opaque frame"
        );
        picture.area.x += 1;
        assert!(draw(&picture));
        picture.image_id += 1;
        Arc::make_mut(&mut picture.rgba)[3] = 0;
        assert!(draw(&picture));
    }
}

#[test]
fn fitted_preview_transfers_visible_resolution_and_keeps_the_original_for_zoom() {
    let mut image = fragment();
    image.width = 256;
    image.height = 256;
    image.source = [0, 0, 256, 256];
    image.rgba = Arc::from([16, 32, 48, 255].repeat(256 * 256));
    image.cell_size = [8, 16];
    image.area = Rect::new(0, 0, 16, 8);
    let pane = Rect::new(0, 0, 32, 16);
    let mut cache = TerminalImageCache::default();
    let mut capture = |image: &TerminalImageFragment| {
        cache.capture_workspace(pane);
        cache.capture_preview(pane, pane, image, image.image_id, None);
        cache.take_workspace_images().pop().unwrap()
    };
    let fitted = capture(&image);
    assert_eq!((fitted.width, fitted.height), (128, 128));
    assert_eq!(fitted.source, [0, 0, 128, 128]);
    assert_eq!(fitted.rgba.len(), image.rgba.len() / 4);
    let redraw = capture(&image);
    assert_eq!(redraw.image_id, fitted.image_id);
    assert!(Arc::ptr_eq(&redraw.rgba, &fitted.rgba));
    image.area = pane;
    image.source = [64, 64, 128, 128];
    let crop = capture(&image);
    assert_eq!(crop.preview_id, fitted.preview_id);
    assert_ne!(crop.image_id, fitted.image_id);
    assert_eq!(crop.source, image.source);
    assert!(Arc::ptr_eq(&crop.rgba, &image.rgba));
}

#[test]
fn pending_editor_preview_keeps_only_the_same_visible_picture_and_falls_back_on_failure() {
    let area = workspace_protocol::Rect {
        x: 1,
        y: 1,
        width: 2,
        height: 1,
    };
    let mut image = workspace_protocol::Image {
        image_id: 1,
        preview_id: Some(10),
        rows: None,
        width: 16,
        height: 16,
        rgba: Arc::from([16, 32, 48, 255].repeat(256)),
        source: [0, 0, 16, 16],
        padding: [0; 4],
        cell_size: [8, 16],
        area,
        visible: vec![area],
        z_index: 0,
    };
    let picker = picker(EditorGraphicsProtocol::Iterm2, false);
    let mut screen = Terminal::new(TestBackend::new(8, 4)).unwrap();
    let mut cache = TerminalImageCache::default();
    let mut draw = |image: &workspace_protocol::Image,
                    mut result: Option<EncodedWorkspaceImage>| {
        let mut requested = None;
        screen
            .draw(|frame| {
                frame.buffer_mut()[(1, 1)]
                    .set_symbol("▀")
                    .set_bg(Color::Red);
                cache.render_workspace_with(
                    frame,
                    frame.area(),
                    std::slice::from_ref(image),
                    &picker,
                    Color::Black,
                    Some(&mut |work| {
                        requested = Some(work.clone());
                        result.take()
                    }),
                );
            })
            .unwrap();
        (screen.backend().buffer()[(1, 1)].clone(), requested)
    };
    let (pending, request) = draw(&image, None);
    assert_eq!((pending.symbol(), pending.bg), (" ", Color::Black));
    let (first, _) = draw(&image, Some(request.unwrap().encode()));
    assert!(first.symbol().contains("\x1b]1337;File="));
    image.image_id += 1;
    image.area.width += 1;
    image.visible[0] = image.area;
    let (held, _) = draw(&image, None);
    assert_eq!(held, first);
    image.preview_id = Some(11);
    let (other, _) = draw(&image, None);
    assert_eq!(other.symbol(), " ");
    let (failed, _) = draw(&image, Some(EncodedWorkspaceImage::default()));
    assert_eq!((failed.symbol(), failed.bg), ("▀", Color::Red));
    assert!(draw(&image, None).1.is_none());
}

#[test]
fn kitty_zoom_sends_only_the_compressed_crop_and_scales_it_in_the_terminal() {
    use std::io::Read as _;

    let area = workspace_protocol::Rect {
        x: 0,
        y: 0,
        width: 48,
        height: 24,
    };
    let mut pixels = [210, 30, 30, 255].repeat(256 * 256);
    for row in pixels.chunks_exact_mut(256 * 4).skip(64).take(128) {
        for pixel in row[64 * 4..192 * 4].chunks_exact_mut(4) {
            pixel.copy_from_slice(&[10, 80, 120, 255]);
        }
    }
    let image = workspace_protocol::Image {
        image_id: 1,
        preview_id: Some(1),
        rows: None,
        width: 256,
        height: 256,
        rgba: pixels.into(),
        source: [64, 64, 128, 128],
        padding: [0; 4],
        cell_size: [8, 16],
        area,
        visible: vec![area],
        z_index: 0,
    };
    let mut screen = Terminal::new(TestBackend::new(48, 24)).unwrap();
    let mut cache = TerminalImageCache::default();
    screen
        .draw(|frame| {
            cache.render_workspace(
                frame,
                frame.area(),
                &[image],
                &picker(EditorGraphicsProtocol::Kitty, false),
            );
        })
        .unwrap();
    let (controls, compressed) = kitty_packets(screen.backend().buffer()[(0, 0)].symbol(), false);
    assert!(controls.contains("s=128,v=128,c=48,r=24,o=z,"));
    let mut cropped = Vec::new();
    flate2::read::ZlibDecoder::new(compressed.as_slice())
        .read_to_end(&mut cropped)
        .unwrap();
    assert_eq!(cropped, [10, 80, 120, 255].repeat(128 * 128));
}

#[test]
fn workspace_kitty_sends_raw_rgb_for_noisy_opaque_pixels_and_keeps_real_alpha() {
    let area = workspace_protocol::Rect {
        x: 1,
        y: 1,
        width: 20,
        height: 16,
    };
    let width = u32::from(area.width) * 8;
    let height = u32::from(area.height) * 16;
    let mut noise = 0x8bd1ff45u32;
    let pixels = (0..width * height)
        .flat_map(|_| {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let [red, green, blue, _] = noise.to_le_bytes();
            [red, green, blue, 255]
        })
        .collect::<Vec<_>>();
    let image = workspace_protocol::Image {
        image_id: 42,
        preview_id: None,
        rows: None,
        width,
        height,
        rgba: Arc::from(pixels),
        source: [0, 0, width, height],
        padding: [0; 4],
        cell_size: [8, 16],
        area,
        visible: vec![area],
        z_index: 0,
    };
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    let mut screen = Terminal::new(TestBackend::new(24, 20)).unwrap();
    let mut cache = TerminalImageCache::default();
    screen
        .draw(|frame| {
            cache.render_workspace(frame, frame.area(), std::slice::from_ref(&image), &picker)
        })
        .unwrap();
    let symbol = screen.backend().buffer()[(area.x, area.y)].symbol();
    let (controls, pixels) = kitty_packets(symbol, false);
    assert!(controls.contains("a=T,U=1,f=24,t=d,"));
    assert!(!controls.contains("o=z"));
    assert_eq!(pixels.len(), (width * height * 3) as usize);
    for (rgb, rgba) in pixels.chunks_exact(3).zip(image.rgba.chunks_exact(4)) {
        assert_eq!(rgb, &rgba[..3]);
    }

    let mut alpha = image.rgba.to_vec();
    *alpha.last_mut().unwrap() = 92;
    let key = cache.entries.keys().next().unwrap();
    let (_, packet) = kitty::encode(&alpha, [width, height], key, 123).unwrap();
    let (controls, pixels) = kitty_packets(&packet, false);
    assert!(controls.contains("a=T,U=1,f=32,t=d,"));
    assert_eq!(pixels, alpha);
}

#[test]
fn rich_text_rows_keep_the_source_pixels_when_clipped_on_multiple_sides() {
    let area = workspace_protocol::Rect {
        x: 2,
        y: 1,
        width: 2,
        height: 2,
    };
    let mut image = workspace_protocol::Image {
        image_id: 17,
        preview_id: Some(17),
        rows: Some(workspace_protocol::ImageRows { first: 1, total: 4 }),
        width: 6,
        height: 8,
        rgba: (0_u8..8)
            .flat_map(|y| (0_u8..6).flat_map(move |x| [x, y, 0, 255]))
            .collect(),
        source: [2, 2, 4, 4],
        padding: [0; 4],
        cell_size: [2, 2],
        area,
        visible: vec![area],
        z_index: 0,
    };
    let probe = TerminalGraphicsProbe::from_terminal_capabilities(
        EditorGraphicsProtocol::Iterm2,
        2,
        2,
        false,
        false,
    );
    let mut terminal = Terminal::new(TestBackend::new(8, 5)).unwrap();
    let mut cache = TerminalImageCache::default();
    let mut encodes = 0;
    for (first, y) in [(1, 1), (2, 2), (0, 1)] {
        if first == 2 {
            terminal
                .draw(|frame| {
                    cache.render_workspace(frame, frame.area(), &[], probe.picker().unwrap())
                })
                .unwrap();
            image.rgba = Arc::from(image.rgba.as_ref());
        }
        image.rows.as_mut().unwrap().first = first;
        image.source[1] = u32::from(first) * 2;
        image.area.y = y;
        image.visible[0] = image.area;
        terminal
            .draw(|frame| {
                cache.render_workspace_with(
                    frame,
                    frame.area(),
                    std::slice::from_ref(&image),
                    probe.picker().unwrap(),
                    Color::Black,
                    Some(&mut |request| {
                        encodes += 1;
                        Some(request.encode())
                    }),
                );
            })
            .unwrap();
        for row in 0..2 {
            let symbol = terminal.backend().buffer()[(area.x, y + row)].symbol();
            let (_, payload) = symbol.split_once(':').unwrap();
            let bytes = base64_simd::STANDARD
                .decode_to_vec(
                    payload
                        .strip_suffix(if cfg!(windows) {
                            "\x07\x1b[?25l"
                        } else {
                            "\x07"
                        })
                        .unwrap(),
                )
                .unwrap();
            let pixels = image::load_from_memory(&bytes).unwrap().into_rgba8();
            assert_eq!(pixels.dimensions(), (4, 2));
            let top = (first + row) as u8 * 2;
            assert_eq!(pixels[(0, 0)].0, [2, top, 0, 255]);
            assert_eq!(pixels[(3, 1)].0, [5, top + 1, 0, 255]);
        }
    }
    assert_eq!(encodes, 1);
}

#[test]
fn cached_scroll_rows_preserve_adjacent_text_and_yield_to_visible_requests() {
    let image = |id, x| {
        let area = workspace_protocol::Rect {
            x,
            y: 1,
            width: 1,
            height: 2,
        };
        workspace_protocol::Image {
            image_id: id,
            preview_id: Some(id),
            rows: Some(workspace_protocol::ImageRows { first: 1, total: 3 }),
            width: 8,
            height: 48,
            rgba: Arc::from([16, 32, 48, 255].repeat(8 * 48)),
            source: [0, 16, 8, 32],
            padding: [0; 4],
            cell_size: [8, 16],
            area,
            visible: vec![area],
            z_index: 0,
        }
    };
    for backend in [
        EditorGraphicsProtocol::Kitty,
        EditorGraphicsProtocol::Iterm2,
        EditorGraphicsProtocol::Sixel,
    ] {
        let picker = picker(backend, false);
        let mut terminal = Terminal::new(TestBackend::new(6, 4)).unwrap();
        let mut cache = TerminalImageCache::default();
        let visible = image(1, 2);
        let offscreen = image(2, 4);
        terminal
            .draw(|frame| {
                cache.render_workspace(frame, frame.area(), &[visible.clone(), offscreen], &picker);
            })
            .unwrap();
        let cached = cache.cached_bytes();
        cache
            .entries
            .iter_mut()
            .find(|(key, _)| key.id == 2)
            .unwrap()
            .1
            .bytes += CACHE_BUDGET - cached;

        let images = [image(3, 0), visible];
        for (expected_retry, expected_requests) in [(true, 0), (false, 1)] {
            let mut retry = false;
            let mut requests = 0;
            terminal
                .draw(|frame| {
                    frame.buffer_mut()[(3, 1)].set_symbol("X");
                    frame.buffer_mut()[(3, 2)].set_symbol("Y");
                    retry = cache.render_workspace_with(
                        frame,
                        frame.area(),
                        &images,
                        &picker,
                        Color::Black,
                        Some(&mut |request| {
                            requests += 1;
                            Some(request.encode())
                        }),
                    );
                })
                .unwrap();
            assert_eq!((retry, requests), (expected_retry, expected_requests));
            let buffer = terminal.backend().buffer();
            for (row, text) in [(1, "X"), (2, "Y")] {
                let symbol = buffer[(2, row)].symbol();
                assert!(
                    symbol.ends_with(&format!("\x1b[{};4H", row + 1)),
                    "{backend:?}"
                );
                assert!(!symbol.contains("a=T"));
                assert_eq!(buffer[(3, row)].symbol(), text);
            }
        }
    }
}

#[test]
fn workspace_iterm2_keeps_a_retina_preview_when_the_pane_expands_or_is_clipped() {
    let [width, height] = [1187, 1536];
    let full = workspace_protocol::Rect {
        x: 20,
        y: 1,
        width: 85,
        height: 48,
    };
    let split = workspace_protocol::Rect {
        width: 43,
        height: 24,
        ..full
    };
    let mut rgba = [162, 40, 20, 255].repeat((width * height / 2) as usize);
    rgba.extend([20, 40, 162, 255].repeat((width * height / 2) as usize));
    let mut image = workspace_protocol::Image {
        image_id: 42,
        preview_id: None,
        rows: None,
        width,
        height,
        rgba: Arc::from(rgba),
        source: [0, 0, width, height],
        padding: [0; 4],
        cell_size: [14, 32],
        area: split,
        visible: vec![split],
        z_index: 0,
    };
    let graphical = TerminalGraphicsProbe::from_terminal_capabilities(
        EditorGraphicsProtocol::Iterm2,
        14,
        32,
        false,
        false,
    );
    let picker = graphical.picker().unwrap();
    let mut screen = Terminal::new(TestBackend::new(208, 55)).unwrap();
    let mut cache = TerminalImageCache::default();
    for (area, viewport_height, source_y, rows, png_size, last_pixel) in [
        (split, 26, 0, 24, [602, 768], [20, 40, 162, 255]),
        (full, 55, 0, 48, [1187, 1536], [20, 40, 162, 255]),
        (full, 25, 0, 24, [1187, 768], [162, 40, 20, 255]),
        (
            workspace_protocol::Rect { height: 24, ..full },
            25,
            768,
            24,
            [1187, 768],
            [20, 40, 162, 255],
        ),
    ] {
        image.area = area;
        image.visible[0] = area;
        image.source = [0, source_y, width, height - source_y];
        screen
            .draw(|frame| {
                frame.buffer_mut()[(full.x, full.y)].set_symbol("▀");
                let viewport = Rect::new(0, 0, frame.area().width, viewport_height);
                cache.render_workspace(frame, viewport, std::slice::from_ref(&image), picker)
            })
            .unwrap();
        let symbol = screen.backend().buffer()[(full.x, full.y)].symbol();
        let (_, packet) = symbol
            .split_once("\x1b]1337;File=inline=1;")
            .unwrap_or_else(|| {
                panic!("no native picture for {area:?} at height {viewport_height}")
            });
        let (controls, payload) = packet.split_once(':').unwrap();
        assert!(controls.contains(&format!("width={};height={rows};", area.width)));
        let encoded = base64_simd::STANDARD
            .decode_to_vec(
                payload
                    .strip_suffix(if cfg!(windows) {
                        "\x07\x1b[?25l"
                    } else {
                        "\x07"
                    })
                    .unwrap(),
            )
            .unwrap();
        let pixels = image::load_from_memory_with_format(&encoded, image::ImageFormat::Png)
            .unwrap()
            .into_rgba8();
        assert_eq!([pixels.width(), pixels.height()], png_size);
        assert_eq!(pixels.get_pixel(0, pixels.height() - 1).0, last_pixel);
    }
}

#[test]
fn opaque_viewports_build_the_cell_fallback_without_a_full_size_canvas() {
    let mut screen = Terminal::new(TestBackend::new(6, 4)).unwrap();
    let image = TerminalImageFragment {
        width: 16,
        height: 16,
        cell_size: [8, 16],
        source: [0, 0, 16, 16],
        rgba: [20, 80, 130, 255].repeat(16 * 16).into(),
        ..fragment()
    };
    screen
        .draw(|frame| {
            let mut canvas = None;
            let key = ImageKey::new(&image, image.source, image.area, frame, None);
            let prepared = prepare_image(&image, &key, &mut canvas, 0, false).unwrap();
            assert!(canvas.is_none());
            prepared.protocol.render(frame, image.area, 0);
        })
        .unwrap();
    let cells = screen.backend().buffer();
    assert_eq!(cells[(1, 1)].bg, Color::Rgb(20, 80, 130));
    assert_eq!(cells[(2, 1)].fg, Color::Rgb(20, 80, 130));
    assert_eq!(cells[(3, 1)].bg, Color::Reset);
}

#[test]
fn fallback_crops_pixels_to_the_visible_terminal_and_applies_the_host_offset() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(fragment());
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(12, 8)).unwrap();
    screen
        .draw(|frame| cache.render(frame, Rect::new(5, 3, 2, 2), &snapshot, None))
        .unwrap();
    let buffer = screen.backend().buffer();
    assert_eq!(buffer[(6, 4)].bg, Color::Rgb(255, 0, 0));
    assert_eq!(buffer[(7, 4)].bg, Color::Reset);
    assert_eq!(buffer[(5, 4)].bg, Color::Reset);
    assert_eq!(buffer[(6, 3)].bg, Color::Reset);
}

#[test]
fn background_images_leave_text_and_wide_continuations_visible() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    let mut image = fragment();
    image.area = Rect::new(0, 0, 4, 2);
    image.z_index = -1;
    snapshot.images.push(image);
    snapshot.set_cell(
        1,
        0,
        CommandLineCell {
            symbol: "界".into(),
            ..Default::default()
        },
    );
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    screen
        .draw(|frame| {
            frame.buffer_mut()[(1, 0)].set_symbol("界");
            cache.render(frame, frame.area(), &snapshot, None);
        })
        .unwrap();
    let buffer = screen.backend().buffer();
    assert_eq!(buffer[(1, 0)].symbol(), "界");
    assert_eq!(buffer[(2, 0)].bg, Color::Reset);
    assert_ne!(buffer[(0, 1)].bg, Color::Reset);
}

#[test]
fn native_backends_encode_only_the_clipped_picture_area() {
    for (protocol, prefix) in [
        (EditorGraphicsProtocol::Kitty, "\x1b_G"),
        (EditorGraphicsProtocol::Sixel, "\x1bP"),
        (EditorGraphicsProtocol::Iterm2, "\x1b]1337;File=inline=1"),
    ] {
        let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
        snapshot.images.push(fragment());
        let mut cache = TerminalImageCache::default();
        let mut screen = Terminal::new(TestBackend::new(12, 8)).unwrap();
        screen
            .draw(|frame| {
                cache.render(
                    frame,
                    Rect::new(5, 3, 2, 2),
                    &snapshot,
                    Some(&picker(protocol, false)),
                )
            })
            .unwrap();
        let buffer = screen.backend().buffer();
        assert!(buffer[(6, 4)].symbol().contains(prefix), "{protocol:?}");
        assert!(!buffer[(7, 4)].symbol().contains('\x1b'));
        assert!(!buffer[(5, 4)].symbol().contains('\x1b'));
    }
}

#[test]
fn workspace_round_trip_clips_native_picture_and_cleans_up_kitty() {
    use workspace_protocol::transport::Framed;

    let mut source = CommandLineTerminalSnapshot::blank(4, 2);
    source.images.push(fragment());
    let mut worker_cache = TerminalImageCache::default();
    let mut worker = Terminal::new(TestBackend::new(10, 5)).unwrap();
    worker_cache.capture_workspace(Rect::new(2, 1, 4, 3));
    worker
        .draw(|frame| {
            worker_cache.render(frame, Rect::new(2, 1, 2, 2), &source, None);
        })
        .unwrap();
    let images = worker_cache.take_workspace_images();
    assert_eq!(worker.backend().buffer()[(3, 2)].bg, Color::Rgb(255, 0, 0));
    assert_eq!(images[0].area.width, 2);
    assert_eq!(images[0].visible[0].width, 1);
    #[cfg(unix)]
    use std::os::unix::net::UnixStream;
    #[cfg(unix)]
    let (sender, receiver) = UnixStream::pair().unwrap();
    #[cfg(windows)]
    let (sender, receiver) = {
        use std::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sender = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (sender, listener.accept().unwrap().0)
    };
    sender.set_nonblocking(true).unwrap();
    receiver.set_nonblocking(true).unwrap();
    let mut sender = Framed::new(sender, 4096);
    let mut receiver = Framed::new(receiver, 4096);
    sender.queue(&images).unwrap();
    sender.poll::<Vec<workspace_protocol::Image>>().unwrap();
    let mut images = receiver.poll::<Vec<workspace_protocol::Image>>().unwrap();
    let images = images.pop().unwrap();

    for (protocol, prefix) in [
        (EditorGraphicsProtocol::Kitty, "\x1b_G"),
        (EditorGraphicsProtocol::Sixel, "\x1bP"),
        (EditorGraphicsProtocol::Iterm2, "\x1b]1337;File=inline=1"),
    ] {
        let mut shell_cache = TerminalImageCache::default();
        let mut shell = Terminal::new(TestBackend::new(12, 7)).unwrap();
        let pane = Rect::new(5, 3, 4, 3);
        let picker = picker(protocol, false);
        shell
            .draw(|frame| {
                frame.buffer_mut()[(7, 4)].set_symbol("X");
                shell_cache.render_workspace(frame, pane, &images, &picker);
            })
            .unwrap();
        assert!(
            shell.backend().buffer()[(6, 4)].symbol().contains(prefix),
            "{protocol:?}"
        );
        // The adjacent X can follow the protocol anchor without another Crossterm MoveTo.
        assert!(
            shell.backend().buffer()[(6, 4)]
                .symbol()
                .ends_with("\x1b[5;8H")
        );
        assert_eq!(shell.backend().buffer()[(7, 4)].symbol(), "X");

        if protocol == EditorGraphicsProtocol::Kitty {
            let id = shell_cache
                .entries
                .values()
                .next()
                .unwrap()
                .kitty
                .unwrap()
                .0;
            shell
                .draw(|frame| shell_cache.render_workspace(frame, pane, &images, &picker))
                .unwrap();
            assert!(shell_cache.take_cleanup().is_empty());
            shell
                .draw(|frame| {
                    shell_cache.render_workspace(frame, Rect::new(6, 3, 4, 3), &images, &picker);
                })
                .unwrap();
            assert!(shell_cache.take_cleanup().is_empty());
            assert_eq!(
                shell_cache
                    .entries
                    .values()
                    .next()
                    .unwrap()
                    .kitty
                    .unwrap()
                    .0,
                id
            );
            assert!(!shell.backend().buffer()[(7, 4)].symbol().contains("_G"));
            shell_cache.clear();
            assert_eq!(
                shell_cache.take_cleanup(),
                format!("\x1b_Ga=d,d=I,i={id}\x1b\\").as_bytes()
            );
        }
    }
}

#[test]
fn repeated_native_images_share_encoding_until_the_last_placement_disappears() {
    let pane = Rect::new(0, 0, 8, 2);
    let mut capture = TerminalImageCache::default();
    let mut image = fragment();
    capture.capture_workspace_image(pane, pane, &image, &[image.area], Some(1), None);
    image.area.x += 4;
    capture.capture_workspace_image(pane, pane, &image, &[image.area], Some(2), None);
    let placements = capture.take_workspace_images();
    for backend in [
        EditorGraphicsProtocol::Kitty,
        EditorGraphicsProtocol::Iterm2,
        EditorGraphicsProtocol::Sixel,
    ] {
        let mut terminal = Terminal::new(TestBackend::new(8, 2)).unwrap();
        let picker = picker(backend, false);
        let mut cache = TerminalImageCache::default();
        let mut images = placements.clone();
        terminal
            .draw(|frame| cache.render_workspace(frame, frame.area(), &images, &picker))
            .unwrap();
        assert_eq!(cache.entries.len(), 1);
        if backend == EditorGraphicsProtocol::Kitty {
            let buffer = terminal.backend().buffer();
            assert!(buffer[(1, 1)].symbol().contains("a=T"));
            assert!(buffer[(5, 1)].symbol().contains('\u{10eeee}'));
            assert!(!buffer[(5, 1)].symbol().contains("a=T"));
        }
        images.remove(0);
        terminal
            .draw(|frame| cache.render_workspace(frame, frame.area(), &images, &picker))
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(1, 1)].symbol(), " ");
        assert!(cache.take_cleanup().is_empty());
        images.clear();
        terminal
            .draw(|frame| cache.render_workspace(frame, frame.area(), &images, &picker))
            .unwrap();
        assert_eq!(
            cache.take_cleanup().is_empty(),
            backend != EditorGraphicsProtocol::Kitty
        );
    }
}

#[test]
fn workspace_captures_only_native_safe_images() {
    let mut source = CommandLineTerminalSnapshot::blank(4, 2);
    let mut image = fragment();
    Arc::make_mut(&mut image.rgba)[3] = 0;
    source.images.push(image);
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(6, 4)).unwrap();
    let size = Rect::new(0, 0, 4, 2);
    cache.capture_workspace(size);
    screen
        .draw(|frame| cache.render(frame, size, &source, None))
        .unwrap();
    assert!(cache.take_workspace_images().is_empty());
    assert_ne!(screen.backend().buffer()[(1, 1)].bg, Color::Reset);
}

#[test]
fn clearing_or_replacing_a_picture_retires_only_its_owned_native_resource() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(fragment());
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    let old = cache.entries.values().next().unwrap().kitty.unwrap().0;
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    assert!(cache.take_cleanup().is_empty());
    snapshot.images[0].rgba = Arc::from([255_u8; 32]);
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    let new = cache.entries.values().next().unwrap().kitty.unwrap().0;
    assert_ne!(old, new);
    assert_eq!(
        cache.take_cleanup(),
        format!("\x1b_Ga=d,d=I,i={old}\x1b\\").as_bytes()
    );
    snapshot.images.clear();
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    assert!(cache.entries.is_empty());
    assert_eq!(
        cache.take_cleanup(),
        format!("\x1b_Ga=d,d=I,i={new}\x1b\\").as_bytes()
    );
    assert_eq!(screen.backend().buffer()[(1, 1)].symbol(), " ");
}

#[test]
fn tmux_cleanup_wraps_only_generated_resource_identifiers() {
    let mut cleanup = Vec::new();
    append_cleanup(&mut cleanup, Some((19, true)));
    assert_eq!(cleanup, b"\x1bPtmux;\x1b\x1b_Ga=d,d=I,i=19\x1b\x1b\\\x1b\\");
}

#[test]
fn malformed_or_oversized_picture_data_does_not_change_the_screen() {
    for image in [
        TerminalImageFragment {
            rgba: Arc::from([0_u8; 4]),
            ..fragment()
        },
        TerminalImageFragment {
            source: [4, 0, 1, 1],
            ..fragment()
        },
        TerminalImageFragment {
            width: u32::MAX,
            height: u32::MAX,
            ..fragment()
        },
    ] {
        let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
        snapshot.images.push(image);
        let mut cache = TerminalImageCache::default();
        let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
        screen
            .draw(|frame| cache.render(frame, frame.area(), &snapshot, None))
            .unwrap();
        assert!(cache.entries.is_empty());
        assert!(
            screen
                .backend()
                .buffer()
                .content()
                .iter()
                .all(|cell| cell.symbol() == " ")
        );
    }
}

fn offset_picture() -> TerminalImageFragment {
    TerminalImageFragment {
        image_id: 100,
        width: 17,
        height: 6,
        rgba: Arc::from([255, 0, 0, 255].repeat(17 * 6)),
        source: [0, 0, 17, 6],
        padding: [3, 4, 4, 6],
        cell_size: [8, 16],
        area: Rect::new(0, 0, 3, 1),
        z_index: 0,
    }
}

#[test]
fn native_pixel_canvas_preserves_non_cell_size_and_xy_offsets() {
    let image = offset_picture();
    let canvas = image_canvas(&image).unwrap();
    assert_eq!(canvas.dimensions(), (24, 16));
    assert_eq!(canvas.get_pixel(3, 4).0, [255, 0, 0, 255]);
    assert_eq!(canvas.get_pixel(19, 9).0, [255, 0, 0, 255]);
    for (x, y) in [(2, 4), (3, 3), (20, 4), (3, 10), (23, 15)] {
        assert_eq!(canvas.get_pixel(x, y)[3], 0, "{x},{y}");
    }
    assert_eq!(
        source_for_area(&image, Rect::new(1, 0, 1, 1)),
        Some([8, 0, 8, 16])
    );
    let clipped = image::imageops::crop_imm(&canvas, 8, 0, 8, 16).to_image();
    assert_eq!(clipped.get_pixel(0, 4).0, [255, 0, 0, 255]);
    assert_eq!(clipped.get_pixel(7, 9).0, [255, 0, 0, 255]);
    assert_eq!(clipped.get_pixel(0, 10)[3], 0);
}

#[test]
fn viewport_and_scrollback_crop_the_padded_canvas_without_rescaling_it() {
    let image = TerminalImageFragment {
        height: 20,
        rgba: Arc::from([255, 0, 0, 255].repeat(17 * 20)),
        source: [0, 0, 17, 20],
        padding: [3, 4, 4, 8],
        area: Rect::new(0, 0, 3, 2),
        ..offset_picture()
    };
    let canvas = image_canvas(&image).unwrap();
    assert_eq!(
        source_for_area(&image, Rect::new(1, 1, 2, 1)),
        Some([8, 16, 16, 16])
    );
    let cropped = image::imageops::crop_imm(&canvas, 8, 16, 16, 16).to_image();
    assert_eq!(cropped.get_pixel(11, 7).0, [255, 0, 0, 255]);
    assert_eq!(cropped.get_pixel(12, 7)[3], 0);
    assert_eq!(cropped.get_pixel(0, 8)[3], 0);
}

#[test]
fn fallback_composites_alpha_over_the_existing_background_and_preserves_empty_pixels() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(1, 1);
    snapshot.images.push(TerminalImageFragment {
        width: 2,
        height: 2,
        rgba: Arc::from([255, 0, 0, 128].repeat(4)),
        source: [0, 0, 2, 2],
        area: Rect::new(0, 0, 1, 1),
        ..fragment()
    });
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(1, 1)).unwrap();
    screen
        .draw(|frame| {
            frame.buffer_mut()[(0, 0)].set_bg(Color::Rgb(0, 0, 255));
            cache.render(frame, frame.area(), &snapshot, None);
        })
        .unwrap();
    let Color::Rgb(red, green, blue) = screen.backend().buffer()[(0, 0)].bg else {
        panic!("RGB fallback")
    };
    assert!((127..=128).contains(&red));
    assert_eq!(green, 0);
    assert!((126..=128).contains(&blue));
    snapshot.images[0].rgba = Arc::from([255, 0, 0, 0].repeat(4));
    screen
        .draw(|frame| {
            frame.buffer_mut()[(0, 0)]
                .set_symbol("X")
                .set_bg(Color::Rgb(4, 5, 6));
            cache.render(frame, frame.area(), &snapshot, None);
        })
        .unwrap();
    assert_eq!(screen.backend().buffer()[(0, 0)].symbol(), "X");
    assert_eq!(screen.backend().buffer()[(0, 0)].bg, Color::Rgb(4, 5, 6));
}

#[test]
fn fallback_uses_source_cell_geometry_for_partial_edge_cells() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(3, 1);
    snapshot.images.push(TerminalImageFragment {
        height: 16,
        rgba: Arc::from([255, 0, 0, 255].repeat(17 * 16)),
        source: [0, 0, 17, 16],
        padding: [3, 0, 4, 0],
        ..offset_picture()
    });
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(3, 1)).unwrap();
    screen
        .draw(|frame| {
            for x in 0..3 {
                frame.buffer_mut()[(x, 0)].set_bg(Color::Rgb(0, 0, 255));
            }
            cache.render(frame, frame.area(), &snapshot, None);
        })
        .unwrap();
    let buffer = screen.backend().buffer();
    assert_eq!(buffer[(1, 0)].bg, Color::Rgb(255, 0, 0));
    for x in [0, 2] {
        let Color::Rgb(red, green, blue) = buffer[(x, 0)].bg else {
            panic!("RGB fallback")
        };
        assert!(red > 0 && blue > 0);
        assert_eq!(green, 0);
    }
}

#[test]
fn native_transparent_holes_preserve_text_without_protocol_skip_cells() {
    for protocol in [
        EditorGraphicsProtocol::Kitty,
        EditorGraphicsProtocol::Sixel,
        EditorGraphicsProtocol::Iterm2,
    ] {
        let mut snapshot = CommandLineTerminalSnapshot::blank(2, 1);
        snapshot.images.push(TerminalImageFragment {
            width: 2,
            height: 2,
            rgba: Arc::from([0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255]),
            source: [0, 0, 2, 2],
            cell_size: [1, 2],
            area: Rect::new(0, 0, 2, 1),
            ..fragment()
        });
        let mut cache = TerminalImageCache::default();
        let mut screen = Terminal::new(TestBackend::new(2, 1)).unwrap();
        screen
            .draw(|frame| {
                frame.buffer_mut()[(0, 0)].set_symbol("X");
                cache.render(
                    frame,
                    frame.area(),
                    &snapshot,
                    Some(&picker(protocol, false)),
                );
            })
            .unwrap();
        let buffer = screen.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), "X", "{protocol:?}");
        assert_eq!(
            raster_background(&buffer[(1, 0)]),
            [Color::Rgb(255, 0, 0); 2]
        );
        assert!(cache.entries.values().all(|entry| matches!(
            entry.protocol,
            PreparedProtocol::Fixed(Protocol::Halfblocks(_))
        )));
        assert!(buffer.content().iter().all(|cell| {
            !cell.symbol().contains('\x1b')
                && cell.diff_option != ratatui::buffer::CellDiffOption::Skip
        }));
    }
}

#[test]
fn overlapping_native_images_keep_both_layers_when_their_payload_anchors_coincide() {
    for protocol in [
        EditorGraphicsProtocol::Kitty,
        EditorGraphicsProtocol::Sixel,
        EditorGraphicsProtocol::Iterm2,
    ] {
        let mut snapshot = CommandLineTerminalSnapshot::blank(2, 1);
        snapshot.images.push(TerminalImageFragment {
            width: 2,
            height: 2,
            rgba: Arc::from([255, 0, 0, 255].repeat(4)),
            source: [0, 0, 2, 2],
            cell_size: [1, 2],
            area: Rect::new(0, 0, 2, 1),
            ..fragment()
        });
        snapshot.images.push(TerminalImageFragment {
            image_id: 43,
            width: 1,
            height: 2,
            rgba: Arc::from([0, 0, 255, 255].repeat(2)),
            source: [0, 0, 1, 2],
            cell_size: [1, 2],
            area: Rect::new(0, 0, 1, 1),
            z_index: 1,
            ..fragment()
        });
        let mut cache = TerminalImageCache::default();
        let mut screen = Terminal::new(TestBackend::new(2, 1)).unwrap();
        screen
            .draw(|frame| {
                cache.render(
                    frame,
                    frame.area(),
                    &snapshot,
                    Some(&picker(protocol, false)),
                );
            })
            .unwrap();
        let buffer = screen.backend().buffer();
        assert_eq!(
            raster_background(&buffer[(0, 0)]),
            [Color::Rgb(0, 0, 255); 2]
        );
        assert_eq!(
            raster_background(&buffer[(1, 0)]),
            [Color::Rgb(255, 0, 0); 2]
        );
        assert!(
            buffer
                .content()
                .iter()
                .all(|cell| !cell.symbol().contains('\x1b')),
            "{protocol:?}"
        );
    }
}

#[test]
fn independent_opaque_images_stay_native_beside_overlapping_and_transparent_images() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(12, 1);
    let opaque = fragment();
    for (x, z_index) in [(0, 0), (1, 1), (2, 2), (4, 0), (6, 0), (8, 0), (10, 0)] {
        let mut image = TerminalImageFragment {
            area: Rect::new(x, 0, 2, 1),
            z_index,
            ..opaque.clone()
        };
        if x == 4 || x == 10 {
            Arc::make_mut(&mut image.rgba)[3] = 0;
        } else if x == 6 {
            image.padding[0] = 1;
        }
        snapshot.images.push(image);
    }

    for (protocol, prefix) in [
        (EditorGraphicsProtocol::Kitty, "\x1b_G"),
        (EditorGraphicsProtocol::Sixel, "\x1bP"),
        (EditorGraphicsProtocol::Iterm2, "\x1b]1337;File=inline=1"),
    ] {
        let mut cache = TerminalImageCache::default();
        let mut screen = Terminal::new(TestBackend::new(10, 1)).unwrap();
        screen
            .draw(|frame| {
                cache.render(
                    frame,
                    Rect::new(0, 0, 12, 1),
                    &snapshot,
                    Some(&picker(protocol, false)),
                );
            })
            .unwrap();
        let buffer = screen.backend().buffer();
        assert!(buffer[(8, 0)].symbol().contains(prefix), "{protocol:?}");
        assert!((0..8).all(|x| !buffer[(x, 0)].symbol().contains('\x1b')));

        screen
            .draw(|frame| {
                cache.capture_workspace(frame.area());
                cache.render(frame, Rect::new(0, 0, 12, 1), &snapshot, None);
            })
            .unwrap();
        let captured = cache.take_workspace_images();
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].area.x, 8);
    }
}

#[test]
fn text_occluded_cells_do_not_create_false_image_overlaps() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(3, 1);
    snapshot.set_cell(
        1,
        0,
        CommandLineCell {
            symbol: "X".into(),
            ..Default::default()
        },
    );
    snapshot.images.push(TerminalImageFragment {
        area: Rect::new(0, 0, 3, 1),
        z_index: -1,
        ..fragment()
    });
    snapshot.images.push(TerminalImageFragment {
        area: Rect::new(1, 0, 1, 1),
        ..fragment()
    });

    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(3, 1)).unwrap();
    screen
        .draw(|frame| {
            cache.capture_workspace(frame.area());
            cache.render(frame, frame.area(), &snapshot, None);
        })
        .unwrap();
    let captured = cache.take_workspace_images();
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[0].visible.len(), 2);
    assert_eq!(captured[0].visible[0].x, 0);
    assert_eq!(captured[0].visible[1].x, 2);
    assert_eq!(captured[1].visible[0].x, 1);
}

#[test]
fn alpha_classification_reuses_immutable_pixels_and_has_a_fixed_capacity() {
    let mut cache = TerminalImageCache::default();
    let mut rgba: Arc<[u8]> = Arc::from([16, 32, 48, 255]);
    assert!(!cache.resource_has_alpha(&rgba));
    assert!(!cache.resource_has_alpha(&rgba.clone()));
    assert_eq!(cache.image_alpha.len(), 1);
    assert_eq!(Arc::strong_count(&rgba), 1);

    Arc::make_mut(&mut rgba)[3] = 0;
    assert!(cache.resource_has_alpha(&rgba));
    for _ in 0..ALPHA_CACHE_MAX_ENTRIES {
        assert!(!cache.resource_has_alpha(&Arc::from([16, 32, 48, 255])));
        assert!(cache.image_alpha.len() <= ALPHA_CACHE_MAX_ENTRIES);
    }
    cache.clear();
    assert!(cache.image_alpha.is_empty());
    assert_eq!(cache.image_alpha_bytes, 0);
}

#[test]
fn alpha_classification_drops_when_an_image_leaves_the_viewport() {
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(fragment());
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    assert_eq!(Arc::weak_count(&snapshot.images[0].rgba), 1);

    snapshot.images[0].area.x = 4;
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    assert_eq!(Arc::weak_count(&snapshot.images[0].rgba), 0);
    assert_eq!(cache.image_alpha_bytes, 0);
}

#[test]
fn translucent_layers_blend_each_half_cell_and_leave_transparent_lower_pixels_visible() {
    for protocol in [
        EditorGraphicsProtocol::Kitty,
        EditorGraphicsProtocol::Sixel,
        EditorGraphicsProtocol::Iterm2,
    ] {
        let mut snapshot = CommandLineTerminalSnapshot::blank(1, 1);
        snapshot.images.push(TerminalImageFragment {
            width: 1,
            height: 2,
            rgba: Arc::from([255, 0, 0, 255, 0, 0, 255, 255]),
            source: [0, 0, 1, 2],
            cell_size: [1, 2],
            area: Rect::new(0, 0, 1, 1),
            ..fragment()
        });
        snapshot.images.push(TerminalImageFragment {
            image_id: 43,
            rgba: Arc::from([0, 255, 0, 128, 0, 0, 0, 0]),
            z_index: 1,
            ..snapshot.images[0].clone()
        });
        let mut cache = TerminalImageCache::default();
        let mut screen = Terminal::new(TestBackend::new(1, 1)).unwrap();
        screen
            .draw(|frame| {
                cache.render(
                    frame,
                    frame.area(),
                    &snapshot,
                    Some(&picker(protocol, false)),
                );
            })
            .unwrap();
        let [upper, lower] = raster_background(&screen.backend().buffer()[(0, 0)]);
        let Color::Rgb(red, green, blue) = upper else {
            panic!("RGB raster")
        };
        assert!((126..=128).contains(&red), "{protocol:?}: {upper:?}");
        assert!((127..=128).contains(&green));
        assert_eq!(blue, 0);
        assert_eq!(lower, Color::Rgb(0, 0, 255));
    }
}

#[test]
fn preparation_rejects_large_temporary_canvases_before_allocating_or_encoding() {
    let image = TerminalImageFragment {
        width: 1,
        height: 1,
        rgba: Arc::from([255, 0, 0, 255]),
        source: [0, 0, 1, 1],
        cell_size: [1024, 1024],
        area: Rect::new(0, 0, 4, 4),
        ..fragment()
    };
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    let crop = source_for_area(&image, image.area).unwrap();
    let (stored, working) = preparation_cost(&image, Size::new(4, 4), crop, Some(&picker)).unwrap();
    assert!(stored + working > CACHE_BUDGET);
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 4);
    snapshot.images.push(image);
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 4)).unwrap();
    screen
        .draw(|frame| {
            cache.render(frame, frame.area(), &snapshot, Some(&picker));
        })
        .unwrap();
    assert!(cache.entries.is_empty());
    assert!(
        screen
            .backend()
            .buffer()
            .content()
            .iter()
            .all(|cell| cell.symbol() == " ")
    );
}

#[test]
fn preparation_bounds_resize_passes_and_accounts_for_terminal_upscaling() {
    let image = TerminalImageFragment {
        width: 8192,
        height: 1,
        rgba: Arc::from([255, 0, 0, 255].repeat(8192)),
        source: [0, 0, 8192, 1],
        cell_size: [1, 4096],
        area: Rect::new(0, 0, 1, 1),
        ..fragment()
    };
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    let crop = source_for_area(&image, image.area).unwrap();
    assert!(preparation_cost(&image, Size::new(1, 1), crop, Some(&picker)).is_none());
    for (protocol, fits) in [
        (EditorGraphicsProtocol::Kitty, true),
        (EditorGraphicsProtocol::Iterm2, true),
        (EditorGraphicsProtocol::Sixel, false),
    ] {
        let matching_cell =
            TerminalGraphicsProbe::from_terminal_capabilities(protocol, 1, 4096, false, false);
        assert_eq!(
            preparation_cost(&image, Size::new(1, 1), crop, matching_cell.picker()).is_some(),
            fits
        );
    }
}

#[test]
fn preparing_a_picture_evicts_unused_cached_resources_before_the_new_allocation() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(fragment());
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    let old = cache.entries.values().next().unwrap().kitty.unwrap().0;
    cache.entries.values_mut().next().unwrap().bytes = CACHE_BUDGET - snapshot.images[0].rgba.len();
    snapshot.images[0].rgba = Arc::from([0, 0, 255, 255].repeat(8));
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    assert_eq!(cache.entries.len(), 1);
    assert!(cache.cached_bytes() <= CACHE_BUDGET);
    assert_ne!(cache.entries.values().next().unwrap().kitty.unwrap().0, old);
    assert_eq!(
        cache.take_cleanup(),
        format!("\x1b_Ga=d,d=I,i={old}\x1b\\").as_bytes()
    );
}

#[test]
fn pictures_already_used_this_frame_count_against_later_preparation() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(fragment());
    let picker = picker(EditorGraphicsProtocol::Kitty, false);
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    let old = cache.entries.values().next().unwrap().kitty.unwrap().0;
    cache.entries.values_mut().next().unwrap().bytes = CACHE_BUDGET - snapshot.images[0].rgba.len();
    snapshot.images.push(TerminalImageFragment {
        image_id: 43,
        rgba: Arc::from([0, 0, 255, 255].repeat(8)),
        area: Rect::new(0, 0, 1, 1),
        z_index: 1,
        ..fragment()
    });
    screen
        .draw(|frame| cache.render(frame, frame.area(), &snapshot, Some(&picker)))
        .unwrap();
    assert_eq!(cache.entries.len(), 1);
    assert_eq!(cache.cached_bytes(), CACHE_BUDGET);
    assert_eq!(cache.entries.values().next().unwrap().kitty.unwrap().0, old);
    assert!(cache.take_cleanup().is_empty());
    assert_eq!(screen.backend().buffer()[(0, 0)].symbol(), " ");
}

#[test]
fn raster_images_remove_inherited_skip_and_inverse_styles() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(TerminalImageFragment {
        rgba: Arc::from([255, 0, 0, 255].repeat(8)),
        ..fragment()
    });
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    screen
        .draw(|frame| {
            frame.buffer_mut()[(1, 1)]
                .set_style(ratatui::style::Style::new().reversed())
                .set_diff_option(ratatui::buffer::CellDiffOption::Skip);
            cache.render(frame, frame.area(), &snapshot, None);
            assert_eq!(
                frame.buffer_mut()[(1, 1)].diff_option,
                ratatui::buffer::CellDiffOption::None
            );
            assert!(
                !frame.buffer_mut()[(1, 1)]
                    .modifier
                    .contains(Modifier::REVERSED)
            );
        })
        .unwrap();
    assert_eq!(
        raster_background(&screen.backend().buffer()[(1, 1)]),
        [Color::Rgb(255, 0, 0); 2]
    );
}

#[test]
fn deeply_negative_images_respect_the_effective_background_of_inverse_cells() {
    let mut snapshot = CommandLineTerminalSnapshot::blank(4, 2);
    snapshot.images.push(TerminalImageFragment {
        z_index: i32::MIN,
        ..fragment()
    });
    snapshot.set_cell(
        1,
        1,
        CommandLineCell {
            style: crate::CommandLineCellStyle {
                foreground: CommandLineColor::Rgb(0, 0, 255),
                inverse: true,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let mut cache = TerminalImageCache::default();
    let mut screen = Terminal::new(TestBackend::new(4, 2)).unwrap();
    screen
        .draw(|frame| {
            frame.buffer_mut()[(1, 1)]
                .set_fg(Color::Rgb(0, 0, 255))
                .set_style(ratatui::style::Style::new().reversed());
            cache.render(frame, frame.area(), &snapshot, None);
        })
        .unwrap();
    assert_eq!(
        raster_background(&screen.backend().buffer()[(1, 1)]),
        [Color::Rgb(0, 0, 255); 2]
    );
    assert_ne!(screen.backend().buffer()[(2, 1)].bg, Color::Reset);
}
