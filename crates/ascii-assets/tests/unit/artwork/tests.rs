use super::*;

#[test]
fn ascii_art_rejects_characters_with_non_unit_terminal_width() {
    for content in ["天气", "column\tcolumn", "\u{1b}[31m", "\u{7f}"] {
        for key in ["example", "banner"] {
            let error = validate_art_lines(key, "text art", &[content.to_string()])
                .expect_err("non-cell-width art must be rejected");
            assert!(matches!(error, AssetError::InvalidAsset { .. }));
            assert!(error.to_string().contains("printable ASCII"));
        }
    }
}

#[test]
fn only_banners_accept_the_glacial_ridge_blocks() {
    let lines = [" ▄█▀".to_string()];
    assert!(validate_art_lines("banner", "art item", &lines).is_ok());
    assert!(validate_art_lines("app_icons", "art item", &lines).is_err());
}
