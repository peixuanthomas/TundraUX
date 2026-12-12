use super::*;
use ratatui::{Terminal, backend::TestBackend};

#[test]
fn batch_counts_unique_pixels_and_peak_working_space_with_the_existing_cache() {
    let probe = crate::TerminalGraphicsProbe::from_terminal_capabilities(
        EditorGraphicsProtocol::Iterm2,
        1,
        1,
        false,
        false,
    );
    let cached: Arc<[u8]> = Arc::from([255_u8; 4]);
    let uncached: Arc<[u8]> = Arc::from([127_u8; 4]);
    let mut terminal = Terminal::new(TestBackend::new(1, 1)).unwrap();
    terminal
        .draw(|frame| {
            let area = frame.area();
            let mut make_request = |id, rgba: &Arc<[u8]>, bytes, working| {
                let image = TerminalImageFragment {
                    image_id: id,
                    width: 1,
                    height: 1,
                    rgba: rgba.clone(),
                    source: [0, 0, 1, 1],
                    padding: [0; 4],
                    cell_size: [1, 1],
                    area,
                    z_index: 0,
                };
                WorkspaceImageRequest {
                    preview: None,
                    replacing: false,
                    key: ImageKey::new(&image, image.source, area, frame, probe.picker()),
                    image,
                    bytes,
                    working,
                }
            };
            let mut cache = TerminalImageCache::default();
            let retained = make_request(1, &cached, CACHE_BUDGET - 1024 - cached.len(), 0);
            let mut prepared = retained.encode().0.unwrap();
            prepared.bytes = retained.bytes;
            cache.entries.insert(retained.key, prepared);
            let first = make_request(2, &cached, 300, 200);
            let too_large = make_request(3, &uncached, 200, 600);
            let second = make_request(4, &uncached, 400, 100);
            let third = make_request(5, &uncached, 120, 100);
            let over_the_limit = make_request(6, &cached, 1, 0);
            let requests = vec![
                first.clone(),
                first,
                too_large,
                second,
                third,
                over_the_limit,
            ];
            let ids = |batch: Vec<WorkspaceImageRequest>| {
                batch
                    .into_iter()
                    .map(|request| request.key.id)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                ids(cache.workspace_image_batch(requests.clone(), 2)),
                [2, 4]
            );
            assert_eq!(ids(cache.workspace_image_batch(requests, 8)), [2, 4, 5]);
        })
        .unwrap();
}

#[test]
fn budget_misses_keep_visible_images_and_recheck_only_when_stale_entries_leave() {
    let probe = crate::TerminalGraphicsProbe::from_terminal_capabilities(
        EditorGraphicsProtocol::Iterm2,
        1,
        1,
        false,
        false,
    );
    let picker = probe.picker().unwrap();
    let image = |x, preview_id| {
        let area = workspace_protocol::Rect {
            x,
            y: 0,
            width: 1,
            height: 1,
        };
        workspace_protocol::Image {
            image_id: u64::from(x),
            preview_id,
            rows: None,
            width: 1,
            height: 1,
            rgba: Arc::from([255_u8; 4]),
            source: [0, 0, 1, 1],
            padding: [0; 4],
            cell_size: [1, 1],
            area,
            visible: vec![area],
            z_index: 0,
        }
    };
    let pending = image(0, Some(42));
    let retained = image(1, None);
    let mut terminal = Terminal::new(TestBackend::new(2, 1)).unwrap();
    let mut cache = TerminalImageCache::default();
    terminal
        .draw(|frame| {
            cache.render_workspace(frame, frame.area(), std::slice::from_ref(&retained), picker);
        })
        .unwrap();
    let entry = cache.entries.values_mut().next().unwrap();
    entry.bytes = CACHE_BUDGET - entry._rgba.len();

    let mut draw = |images: &[workspace_protocol::Image]| {
        let mut recheck = false;
        let mut requests = 0;
        terminal
            .draw(|frame| {
                frame.buffer_mut()[(0, 0)].set_symbol("R");
                recheck = cache.render_workspace_with(
                    frame,
                    frame.area(),
                    images,
                    picker,
                    Color::Black,
                    Some(&mut |request| {
                        requests += 1;
                        Some(request.encode())
                    }),
                );
            })
            .unwrap();
        let cells = [0, 1].map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_owned());
        (recheck, requests, cells)
    };
    let both = [pending.clone(), retained];
    for _ in 0..2 {
        let (recheck, requests, [raster, native]) = draw(&both);
        assert!(!recheck);
        assert_eq!(requests, 0);
        assert_eq!(raster, "R");
        assert!(native.contains("\x1b]1337;File="));
    }
    let remaining = [pending];
    let (recheck, requests, [raster, _]) = draw(&remaining);
    assert!(recheck);
    assert_eq!(requests, 0);
    assert_eq!(raster, "R");
    let (recheck, requests, [native, _]) = draw(&remaining);
    assert!(!recheck);
    assert_eq!(requests, 1);
    assert!(native.contains("\x1b]1337;File="));
}
