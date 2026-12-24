use session_core::{PageInstanceId, PageInstances};
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn unused_templates_do_not_construct_an_application() {
    static STARTS: AtomicUsize = AtomicUsize::new(0);
    struct Page(usize);
    impl Default for Page {
        fn default() -> Self {
            Self(STARTS.fetch_add(1, Ordering::Relaxed))
        }
    }
    let mut pages = PageInstances::<Page>::default();
    assert_eq!(STARTS.load(Ordering::Relaxed), 0);
    assert!(pages.initialized_mut().is_none());
    let id = PageInstanceId::new();
    pages.create(id);
    pages.select(Some(id));
    assert_eq!(pages.initialized_mut().unwrap().0, 0);
    assert_eq!(pages.0, 0);
    pages.clear();
    assert_eq!(STARTS.load(Ordering::Relaxed), 1);
    pages.0 = 9;
    assert_eq!(pages.initialized_mut().unwrap().0, 9);
    assert_eq!(STARTS.load(Ordering::Relaxed), 2);
}

#[test]
fn unused_templates_do_not_reserve_a_full_page_in_each_window() {
    assert_eq!(
        size_of::<PageInstances<[u8; 8192]>>(),
        size_of::<PageInstances<()>>()
    );
}

#[test]
fn selecting_a_real_page_never_replaces_or_clones_the_fallback() {
    let mut pages = PageInstances::<String>::default();
    pages.push_str("fallback");
    let id = PageInstanceId::new();
    pages.insert(id, "real".to_owned());
    pages.select(Some(id));
    pages.push('!');
    assert_eq!(pages.get(id).map(String::as_str), Some("real!"));
    assert_eq!(pages.remove(id).as_deref(), Some("real!"));
    assert_eq!(pages.as_str(), "fallback");
    pages.clear();
    assert!(pages.initialized_mut().is_none());
}
