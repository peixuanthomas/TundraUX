use std::fmt::Write as _;

use super::*;

fn blank_document(count: usize) -> PdfPreviewDocument {
    let kids = (3..count + 3)
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    let mut object = |body: &str| {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{body}\nendobj", offsets.len()).unwrap();
    };
    object("<< /Type /Catalog /Pages 2 0 R >>");
    object(&format!(
        "<< /Type /Pages /Count {count} /Kids [ {kids} ] >>"
    ));
    for _ in 0..count {
        object("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 120 120] >>");
    }
    let xref = pdf.len();
    let size = offsets.len() + 1;
    writeln!(pdf, "xref\n0 {size}\n0000000000 65535 f ").unwrap();
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        pdf,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )
    .unwrap();
    PdfPreviewDocument::open(pdf.into_bytes()).unwrap()
}

#[test]
fn pdf_previews_report_only_the_visible_failure_and_do_not_repeat_it() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
    state.open_editor();
    state.pages.editor.editor_pdf = Some(EditorPdfPreview::new(blank_document(2)));
    let viewport = state.editor_pdf_render_viewport().unwrap();
    let preview = state.pages.editor.editor_pdf.as_mut().unwrap();
    preview.viewport = Some(viewport);
    preview.plan_targets();
    let page = preview
        .document
        .render_page(0, viewport.cells, viewport.cell_size)
        .unwrap();
    preview.record(0, prepare_page(0, Ok(page)));
    preview.record(1, Err(page_render_error(1)));
    state.poll_editor_pdf_preview();
    assert!(state.notification_history.panel(false).cards.is_empty());
    state.pages.editor.editor_pdf.as_mut().unwrap().go_to(1);
    state.poll_editor_pdf_preview();
    state.poll_editor_pdf_preview();
    assert_eq!(state.notification_history.panel(false).cards.len(), 1);
    assert_eq!(
        state.to_shell_chrome_view_model().status.error,
        Some(page_render_error(1).render_current())
    );
    state.pages.editor.editor_pdf.as_mut().unwrap().go_to(0);
    state.poll_editor_pdf_preview();
    assert!(state.to_shell_chrome_view_model().status.error.is_none());
}

#[test]
fn pdf_prefetch_publishes_first_page_while_the_next_page_is_still_running() {
    let document = blank_document(2);
    let viewport = PdfViewport {
        cells: [30, 18],
        cell_size: [8, 16],
        quarter_turns: 0,
    };
    let raster = document
        .render_page(0, viewport.cells, viewport.cell_size)
        .unwrap();
    let image = EditorPdfPageImage::prepare(raster).unwrap();
    let mut preview = EditorPdfPreview::new(document);
    preview.viewport = Some(viewport);
    preview.plan_targets();
    let (sender, completed) = mpsc::channel();
    preview.task.batch = Some(RenderBatch {
        viewport,
        pages: [0, 1].into(),
        completed,
    });

    sender.send(Ok((1, image.clone()))).unwrap();
    assert!(preview.poll(Some(viewport), None, None));
    assert_eq!(preview.view_model(Some(viewport)).image.unwrap().0, 1);
    assert_eq!(preview.task.batch.as_ref().unwrap().pages, [1]);

    sender.send(Ok((2, image.clone()))).unwrap();
    assert!(!preview.poll(Some(viewport), None, None));
    assert_eq!(preview.view_model(Some(viewport)).image.unwrap().0, 1);
    preview.turn(Next);
    let (id, cached) = preview.view_model(Some(viewport)).image.unwrap();
    assert_eq!(id, 2);
    assert!(Arc::ptr_eq(&cached.raster.rgba, &image.raster.rgba));
}

#[test]
fn pdf_open_starts_with_the_visible_page_in_the_shared_prefetch_batch() {
    let group = super::super::tasks::default_editor_watchdog()
        .unwrap()
        .task_group("pdf-initial-batch-test");
    let viewport = PdfViewport {
        cells: [30, 18],
        cell_size: [8, 16],
        quarter_turns: 0,
    };
    let mut preview = EditorPdfPreview::new(blank_document(20));

    assert!(preview.poll(Some(viewport), None, Some(&group)));
    assert!(preview.task.current.is_none());
    assert_eq!(preview.task.batch.as_ref().unwrap().pages, [0, 1, 2]);
}

#[test]
fn zoom_adopts_the_inflight_larger_page_without_rendering_it_twice() {
    let mut preview = EditorPdfPreview::new(blank_document(1));
    let viewport = PdfViewport {
        cells: [30, 18],
        cell_size: [8, 16],
        quarter_turns: 0,
    };
    let next = PdfViewport {
        cells: [45, 27],
        ..viewport
    };
    let group = super::super::tasks::default_editor_watchdog()
        .unwrap()
        .task_group("pdf-zoom-prefetch");
    preview.viewport = Some(viewport);
    preview.plan_targets();
    let first = preview
        .document
        .render_page(0, viewport.cells, viewport.cell_size);
    preview.record(0, prepare_page(0, first));
    preview.poll(Some(viewport), Some(next), Some(&group));
    assert_eq!(preview.task.batch.as_ref().unwrap().viewport, next);
    let deadline = Instant::now() + Duration::from_secs(5);
    while preview.cached_at(next, 0).is_none() {
        preview.poll(Some(next), None, Some(&group));
        assert!(preview.task.current.is_none());
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(
        preview
            .cached_at(next, 0)
            .unwrap()
            .as_ref()
            .unwrap()
            .1
            .raster
            .viewport,
        next.cells
    );
    assert!(preview.cached_at(viewport, 0).is_some());
}

#[test]
fn pdf_visible_page_does_not_wait_for_unrelated_prefetch() {
    let group = super::super::tasks::default_editor_watchdog()
        .unwrap()
        .task_group("pdf-prefetch-priority-test");
    let viewport = PdfViewport {
        cells: [30, 18],
        cell_size: [8, 16],
        quarter_turns: 0,
    };
    let mut preview = EditorPdfPreview::new(blank_document(20));
    preview.viewport = Some(viewport);
    preview.turn(Next);
    let (_prefetch_sender, completed) = mpsc::channel();
    preview.task.batch = Some(RenderBatch {
        viewport,
        pages: [3].into(),
        completed,
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let image = loop {
        preview.poll(Some(viewport), None, Some(&group));
        if let Some((_, image)) = preview.view_model(Some(viewport)).image {
            break image;
        }
        assert!(
            Instant::now() < deadline,
            "visible page waited for prefetch"
        );
        std::thread::yield_now();
    };
    assert_eq!(image.raster.viewport, viewport.cells);
    assert!(preview.task.batch.is_some());
    let resized = PdfViewport {
        cells: [28, 18],
        ..viewport
    };
    assert!(preview.view_model(Some(resized)).image.is_none());
}

#[test]
fn pdf_prefetch_stays_close_to_the_current_page_and_respects_both_cache_limits() {
    let document = blank_document(20);
    assert_eq!(document.page_count(), 20);
    for cells in [[20, 12], [204, 120]] {
        let viewport = PdfViewport {
            cells,
            cell_size: [8, 16],
            quarter_turns: 0,
        };
        let raster = document.render_page(0, cells, viewport.cell_size).unwrap();
        let image = EditorPdfPageImage::prepare(raster).unwrap();
        let mut preview = EditorPdfPreview::new(document.clone());
        preview.viewport = Some(viewport);
        preview.plan_targets();
        assert_eq!(preview.targets, [0, 1, 2]);
        for page in 0..document.page_count() {
            assert_eq!(preview.page, page);
            assert_eq!(preview.targets.first(), Some(&page));
            assert!(
                preview
                    .targets
                    .iter()
                    .all(|&other| other.abs_diff(page) <= 2)
            );
            for target in preview.targets.clone() {
                preview.record(target, Ok((target as u64, image.clone())));
            }
            assert!(
                preview
                    .targets
                    .iter()
                    .all(|&target| preview.cached(target).is_some())
            );
            assert!(preview.cache.len() <= DOCUMENT.pdf.max_cached_pages);
            assert!(preview.cache.len() * image.bytes() <= DOCUMENT.pdf.max_cache_bytes);
            preview.turn(Next);
        }
        let bound = DOCUMENT
            .pdf
            .max_cached_pages
            .min(DOCUMENT.pdf.max_cache_bytes / image.bytes());
        assert_eq!(preview.cache.len(), bound);
        assert!(preview.cached(0).is_none());
    }
}
