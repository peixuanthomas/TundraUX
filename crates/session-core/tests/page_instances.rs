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
