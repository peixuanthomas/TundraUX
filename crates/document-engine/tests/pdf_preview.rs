use std::path::Path;

use document_engine::{PdfPreviewDocument, is_pdf_path};

const PREVIEW: &[u8] = include_bytes!("fixtures/pdf/preview.pdf");

#[test]
fn warm_pdf_batch_matches_individual_pages_and_the_estimated_raster_sizes() {
    let document = PdfPreviewDocument::open(PREVIEW.to_vec()).unwrap();
    let viewport = [106, 14];
    let cell_size = [9, 18];
    let pages = [1, 0, 1];
    for (index, raster) in pages
        .into_iter()
        .zip(document.render_pages(pages, viewport, cell_size))
    {
        let raster = raster.unwrap();
        let size = document.page_size(index, viewport, cell_size).unwrap();
        assert_eq!(size.cells, raster.cells);
        assert_eq!(size.pixels.map(u32::from), [raster.width, raster.height]);
        assert_eq!(
            raster.rgba.len(),
            raster.width as usize * raster.height as usize * 4
        );
        assert!(raster.rgba.chunks_exact(4).all(|pixel| pixel[3] == 255));
        assert_eq!(
            raster,
            document.render_page(index, viewport, cell_size).unwrap()
        );
    }
}

#[test]
fn pdf_preview_renders_vector_and_scanned_pages_at_their_own_aspect_ratio() {
    assert!(is_pdf_path(Path::new("report.PdF")));
    assert!(!is_pdf_path(Path::new("report.pdf.txt")));
    let document = PdfPreviewDocument::open(PREVIEW.to_vec()).unwrap();
    assert_eq!(document.page_count(), 2);

    let vector = document.render_page(0, [106, 14], [8, 16]).unwrap();
    assert_eq!(
        (vector.cells, vector.width, vector.height),
        ([21, 14], 168, 224)
    );
    assert!(
        vector
            .rgba
            .chunks_exact(4)
            .any(|pixel| pixel == [0, 0, 128, 255])
    );
    assert!(
        vector
            .rgba
            .chunks_exact(4)
            .any(|pixel| pixel == [255, 255, 255, 255])
    );

    let scan = document.render_page(1, [106, 14], [8, 16]).unwrap();
    assert_eq!((scan.cells, scan.width, scan.height), ([42, 14], 336, 224));
    assert!(
        scan.rgba
            .chunks_exact(4)
            .any(|pixel| pixel == [162, 40, 20, 255])
    );
    assert!(
        scan.rgba
            .chunks_exact(4)
            .any(|pixel| pixel == [236, 231, 214, 255])
    );

    let tall = document.render_page(0, [30, 40], [9, 18]).unwrap();
    assert_eq!((tall.cells, tall.width, tall.height), ([30, 20], 270, 360));
}

#[test]
fn pdf_rotation_moves_the_blue_top_band_clockwise() {
    let document = PdfPreviewDocument::open(PREVIEW.to_vec()).unwrap();
    for (turns, size, [x, y]) in [
        (0, [180, 240], [8, 12]),
        (1, [240, 180], [227, 8]),
        (2, [180, 240], [171, 227]),
        (3, [240, 180], [12, 171]),
    ] {
        let raster = document
            .render_rotated_pages([0], [240, 240], [1, 1], turns)
            .next()
            .unwrap()
            .unwrap();
        assert_eq!([raster.width, raster.height], size);
        let offset = ((y * raster.width + x) * 4) as usize;
        assert_eq!(&raster.rgba[offset..offset + 4], &[0, 0, 128, 255]);
    }
}

#[test]
fn pdf_preview_reports_invalid_documents_and_missing_passwords() {
    assert_eq!(
        PdfPreviewDocument::open(b"%PDF-1.4\nbroken".to_vec()).unwrap_err(),
        i18n::msg!("editor-pdf-invalid").into()
    );
    assert_eq!(
        PdfPreviewDocument::open(include_bytes!("fixtures/pdf/password.pdf").to_vec()).unwrap_err(),
        i18n::msg!("editor-pdf-encrypted").into()
    );
}
