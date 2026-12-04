use app::editor::EditorState;
use image::ImageError;

// Synthetic grid reusing one red HEVC tile, with a separately encoded red thumbnail.
const HEIC_48_MP: &[u8] = include_bytes!("fixtures/photo-48mp.heic");

#[test]
fn a_nominal_48_mp_heic_decodes_the_embedded_thumbnail() {
    let editor =
        EditorState::open_preview_image("photo.heic".into(), HEIC_48_MP, || false).unwrap();
    assert!(editor.is_read_only());
    let photo = &editor.embedded_preview_images()[0];
    assert_eq!((photo.width, photo.height), (320, 240));
    let [r, g, b, a] = photo.sample(0, 0, 1, 1);
    assert!(r >= 230 && g <= 20 && b <= 20 && a == 255);
}

#[test]
fn a_nominal_48_mp_heic_without_a_thumbnail_is_scaled_from_the_primary_image() {
    let mut bytes = HEIC_48_MP.to_vec();
    let reference = bytes.windows(4).position(|tag| tag == b"thmb").unwrap();
    bytes[reference..reference + 4].copy_from_slice(b"free");

    let editor = EditorState::open_preview_image("photo.heic".into(), &bytes, || false).unwrap();
    let photo = &editor.embedded_preview_images()[0];
    assert_eq!((photo.width, photo.height), (1536, 1152));
    let [r, g, b, a] = photo.sample_full(1535, 1151, 1536, 1152);
    assert!(r >= 230 && g <= 20 && b <= 20 && a == 255);
}

#[test]
fn a_heic_over_the_pixel_limit_is_rejected_even_if_it_has_a_thumbnail() {
    let mut bytes = HEIC_48_MP.to_vec();
    let extent = bytes.windows(4).position(|tag| tag == b"ispe").unwrap();
    bytes[extent + 8..extent + 12].copy_from_slice(&8065u32.to_be_bytes());
    assert!(matches!(
        EditorState::open_preview_image("photo.heic".into(), &bytes, || false),
        Err(ImageError::Limits(_))
    ));
}
