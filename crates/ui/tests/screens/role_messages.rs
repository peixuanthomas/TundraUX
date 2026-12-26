use i18n::{ApplicationResources, LanguageSnapshot, SnapshotGuard};
use std::sync::{Arc, OnceLock};

fn with_roles(mut snapshot: LanguageSnapshot) -> Arc<LanguageSnapshot> {
    for resources in [
        ApplicationResources {
            english: include_str!("../../../shell/src/components/setup/locales/en-US/setup.ftl"),
            chinese: include_str!("../../../shell/src/components/setup/locales/zh-CN/setup.ftl"),
        },
        ApplicationResources {
            english: include_str!("../../../shell/src/components/home/locales/en-US/home.ftl"),
            chinese: include_str!("../../../shell/src/components/home/locales/zh-CN/home.ftl"),
        },
        ApplicationResources {
            english: include_str!(
                "../../../shell/src/components/launcher/locales/en-US/launcher.ftl"
            ),
            chinese: include_str!(
                "../../../shell/src/components/launcher/locales/zh-CN/launcher.ftl"
            ),
        },
    ] {
        snapshot.add_application(resources).unwrap();
    }
    Arc::new(snapshot)
}

pub fn english() -> SnapshotGuard {
    static ENGLISH: OnceLock<Arc<LanguageSnapshot>> = OnceLock::new();
    i18n::enter_snapshot(
        ENGLISH
            .get_or_init(|| with_roles(LanguageSnapshot::embedded(1)))
            .clone(),
    )
}

pub fn enter(snapshot: LanguageSnapshot) -> SnapshotGuard {
    i18n::enter_snapshot(with_roles(snapshot))
}
