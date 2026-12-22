use super::*;
use crate::msg;

#[test]
fn identical_english_fallbacks_share_bundle_indices_and_render() {
    let snapshot = LanguageSnapshot::embedded(1);
    assert!(Arc::ptr_eq(&snapshot.english, &snapshot.embedded));
    assert_eq!(msg!("notifications-action-ok").render(&snapshot), "OK");
}

#[test]
fn empty_disk_english_shares_builtin_bundle_without_changing_current_language() {
    let snapshot = LanguageSnapshotData {
        code: "fr-FR".into(),
        generation: 3,
        current: vec!["notifications-action-ok = Choisir\n".into()],
        english: Vec::new(),
    }
    .restore_validated()
    .unwrap();
    assert!(Arc::ptr_eq(&snapshot.english, &snapshot.embedded));
    assert!(!Arc::ptr_eq(&snapshot.current, &snapshot.english));
    assert_eq!(snapshot.code(), "fr-FR");
    assert_eq!(snapshot.generation(), 3);
    assert_eq!(msg!("notifications-action-ok").render(&snapshot), "Choisir");
    assert_eq!(msg!("resources-recovery-ok").render(&snapshot), "OK");
}

#[test]
fn shared_resources_keep_fallback_layers_and_snapshot_generations_independent() {
    let mut data = LanguageSnapshotData {
        code: "fr-FR".into(),
        generation: 1,
        current: vec!["notifications-action-ok = Choisir\n".into()],
        english: vec!["notifications-action-ok = Customized English\n".into()],
    };
    let current = data.clone().restore_validated().unwrap();
    assert!(!Arc::ptr_eq(&current.english, &current.embedded));
    assert_eq!(msg!("notifications-action-ok").render(&current), "Choisir");

    data.current = vec!["notifications-action-ok = { $missing }\n".into()];
    let english = data.clone().restore_validated().unwrap();
    assert_eq!(
        msg!("notifications-action-ok").render(&english),
        "Customized English"
    );

    data.english = data.current.clone();
    let embedded = data.clone().restore_validated().unwrap();
    assert_eq!(msg!("notifications-action-ok").render(&embedded), "OK");

    data.code = DEFAULT_LANGUAGE.into();
    data.generation = 2;
    data.current.clear();
    data.english = vec!["notifications-action-ok = Updated English\n".into()];
    let next = data.restore_validated().unwrap();
    assert_eq!(next.code(), DEFAULT_LANGUAGE);
    assert_eq!(next.generation(), 2);
    assert!(!Arc::ptr_eq(&next.english, &next.embedded));
    assert_eq!(
        msg!("notifications-action-ok").render(&next),
        "Updated English"
    );
    assert_eq!(current.code(), "fr-FR");
    assert_eq!(current.generation(), 1);
    assert_eq!(msg!("notifications-action-ok").render(&current), "Choisir");
    assert_eq!(
        msg!("notifications-action-ok").render(&english),
        "Customized English"
    );
}

#[test]
fn shared_parsing_still_rejects_duplicate_declarations_in_one_bundle() {
    let error = LanguageSnapshotData {
        code: "fr-FR".into(),
        generation: 1,
        current: vec!["test-duplicate = Value\n".into(); 2],
        english: Vec::new(),
    }
    .restore_validated()
    .unwrap_err();
    assert_eq!(error.kind, LanguageErrorKind::Duplicate);
    assert_eq!(error.path, Some("<memory>/current/1.ftl".into()));
}

#[test]
fn isolated_application_uses_the_same_language_for_shared_commands() {
    let resources = ApplicationResources {
        english: "app-demo-name = Demo",
        chinese: "app-demo-name = 示例",
    };
    for (locale, name, ok) in [
        ("zh-CN", "示例", "确定"),
        ("zh-Hans", "示例", "确定"),
        ("en-US", "Demo", "OK"),
        ("fr-FR", "Demo", "OK"),
    ] {
        resources
            .with_language(locale, || {
                assert_eq!(crate::tr!("app-demo-name"), name);
                assert_eq!(crate::tr!("notifications-action-ok"), ok);
            })
            .unwrap();
    }
}

#[test]
fn application_resources_follow_snapshot_language_and_survive_worker_transfer() {
    let resources = ApplicationResources {
        english: "app-demo-count = Count { $n }",
        chinese: "app-demo-count = 数量 { $n }",
    };
    resources.validate().unwrap();
    for (locale, expected) in [
        ("zh-CN", "数量 2"),
        ("en-US", "Count 2"),
        ("fr-FR", "Count 2"),
    ] {
        let mut data = LanguageSnapshot::embedded(1).export();
        data.code = locale.into();
        let mut snapshot = data.restore_validated().unwrap();
        snapshot.add_application(resources).unwrap();
        let worker = snapshot.export().restore_validated().unwrap();
        assert_eq!(worker.render(&msg!("app-demo-count", n = 2)), expected);
    }
    assert!(
        ApplicationResources {
            chinese: "app-demo-count = { $other }",
            ..resources
        }
        .validate()
        .is_err()
    );
    assert!(
        ApplicationResources {
            chinese: "app-demo-other = { $n }",
            ..resources
        }
        .validate()
        .is_err()
    );
}

#[test]
fn custom_application_translations_survive_default_registration() {
    let mut snapshot = LanguageSnapshotData {
        code: "fr-FR".into(),
        generation: 1,
        current: vec!["app-demo-name = Essai".into()],
        english: Vec::new(),
    }
    .restore_validated()
    .unwrap();
    snapshot
        .add_application(ApplicationResources {
            english: "app-demo-name = Demo\napp-demo-command = Close",
            chinese: "app-demo-name = 示例\napp-demo-command = 关闭",
        })
        .unwrap();
    assert_eq!(snapshot.render(&msg!("app-demo-name")), "Essai");
    assert_eq!(snapshot.render(&msg!("app-demo-command")), "Close");
}
