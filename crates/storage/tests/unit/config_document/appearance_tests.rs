use super::*;

#[test]
fn missing_icon_mode_uses_the_platform_default_and_saved_modes_are_preserved() {
    let expected = if cfg!(target_os = "linux") {
        IconDisplayMode::Ascii
    } else {
        IconDisplayMode::Image
    };
    let missing: AppearanceConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(missing.icon_display_mode, expected);
    assert_eq!(
        StorageConfig::default().appearance.icon_display_mode,
        expected
    );
    for (value, mode) in [
        ("ascii", IconDisplayMode::Ascii),
        ("image", IconDisplayMode::Image),
    ] {
        let appearance: AppearanceConfig =
            serde_json::from_value(serde_json::json!({ "icon_display_mode": value })).unwrap();
        assert_eq!(appearance.icon_display_mode, mode);
    }
}

#[test]
fn old_profiles_default_to_full_color() {
    let appearance: AppearanceConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(appearance.color_mode, ColorMode::Full);
}

#[test]
fn animation_speed_defaults_and_clamps_when_loaded() {
    let missing: AppearanceConfig = serde_json::from_str("{}").expect("default appearance");
    let below: AppearanceConfig =
        serde_json::from_str(r#"{"animation_speed_percent":0}"#).expect("lower bound appearance");
    let above: AppearanceConfig =
        serde_json::from_str(r#"{"animation_speed_percent":999}"#).expect("upper bound appearance");

    assert_eq!(
        missing.animation_speed_percent,
        DEFAULT_ANIMATION_SPEED_PERCENT
    );
    assert_eq!(below.animation_speed_percent, MIN_ANIMATION_SPEED_PERCENT);
    assert_eq!(above.animation_speed_percent, MAX_ANIMATION_SPEED_PERCENT);
}

#[test]
fn system_status_defaults_and_normalization_are_stable() {
    assert_eq!(
        SystemStatusConfig::default(),
        SystemStatusConfig {
            low_available_gib: 5,
            low_percentage: 10,
            critical_available_gib: 1,
            critical_percentage: 5,
        }
    );

    let mut config = SystemStatusConfig {
        low_available_gib: 0,
        low_percentage: 101,
        critical_available_gib: u16::MAX,
        critical_percentage: 0,
    };
    assert!(config.normalize());
    assert_eq!(config.low_available_gib, SYSTEM_STATUS_MIN_AVAILABLE_GIB);
    assert_eq!(config.low_percentage, SYSTEM_STATUS_MAX_PERCENTAGE);
    assert_eq!(config.critical_available_gib, config.low_available_gib);
    assert_eq!(config.critical_percentage, SYSTEM_STATUS_MIN_PERCENTAGE);

    let mut inverted = SystemStatusConfig {
        low_available_gib: 20,
        low_percentage: 30,
        critical_available_gib: 21,
        critical_percentage: 31,
    };
    assert!(inverted.normalize());
    assert_eq!(inverted.critical_available_gib, 20);
    assert_eq!(inverted.critical_percentage, 30);
    assert!(!inverted.normalize());
}
