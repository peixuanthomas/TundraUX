use super::*;
#[test]
fn weather_helpers_preserve_precipitation_semantics() {
    assert!(WeatherCondition::RainShowers.is_raining());
    assert!(WeatherCondition::SnowGrains.is_snowing());
    assert_eq!(
        format_temperature(0.0, TemperatureUnit::Fahrenheit),
        (32.0, "°F")
    );
}

#[test]
fn storage_pressure_classification_covers_boundaries_and_precedence() {
    let thresholds = StorageThresholds {
        low_available_bytes: 200,
        low_percentage: 20,
        critical_available_bytes: 100,
        critical_percentage: 5,
    };

    assert_eq!(
        thresholds.classify(Some(2_000), Some(100)),
        StoragePressure::Critical
    );
    assert_eq!(
        thresholds.classify(Some(3_000), Some(200)),
        StoragePressure::Low
    );
    assert_eq!(
        thresholds.classify(Some(2_000), Some(201)),
        StoragePressure::Low
    );
    assert_eq!(
        thresholds.classify(Some(1_000), Some(50)),
        StoragePressure::Critical
    );
    assert_eq!(
        thresholds.classify(Some(1_000), Some(300)),
        StoragePressure::Normal
    );
}

#[test]
fn small_boot_volumes_only_use_thresholds_they_can_exceed() {
    let thresholds = StorageThresholds {
        low_available_bytes: 5 * 1024,
        low_percentage: 10,
        critical_available_bytes: 1024,
        critical_percentage: 5,
    };

    for (total, available, expected) in [
        (100, 98, StoragePressure::Normal),
        (100, 10, StoragePressure::Low),
        (100, 5, StoragePressure::Critical),
        (1024, 1024, StoragePressure::Normal),
        (4096, 3072, StoragePressure::Normal),
        (4096, 1024, StoragePressure::Critical),
    ] {
        assert_eq!(thresholds.classify(Some(total), Some(available)), expected);
    }
}

#[test]
fn storage_pressure_rejects_unknown_and_invalid_capacities() {
    let thresholds = StorageThresholds {
        low_available_bytes: 1,
        low_percentage: 10,
        critical_available_bytes: 1,
        critical_percentage: 5,
    };
    assert_eq!(thresholds.classify(None, Some(1)), StoragePressure::Unknown);
    assert_eq!(thresholds.classify(Some(1), None), StoragePressure::Unknown);
    assert_eq!(
        thresholds.classify(Some(0), Some(0)),
        StoragePressure::Unknown
    );
    assert_eq!(
        thresholds.classify(Some(1), Some(2)),
        StoragePressure::Unknown
    );
}

#[test]
fn storage_pressure_percentage_math_does_not_overflow() {
    let thresholds = StorageThresholds {
        low_available_bytes: 0,
        low_percentage: 50,
        critical_available_bytes: 0,
        critical_percentage: 1,
    };
    assert_eq!(
        thresholds.classify(Some(u64::MAX), Some(u64::MAX / 2)),
        StoragePressure::Low
    );
}
