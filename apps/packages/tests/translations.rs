#[test]
fn package_translations_are_self_contained_and_paired() {
    app_packages::RESOURCES.validate().unwrap();
}
