use crate::{App, Close, Launch, ListTemplate, Template};
use std::{any::Any, fmt};

/// A page owns a copy of its application state, even when the host snapshots the page.
pub struct Instance<T: Template + 'static = ListTemplate>(Box<dyn Model<T>>);

trait Model<T: Template>: App<T> + Any + Send + Sync {
    fn copy_model(&self) -> Box<dyn Model<T>>;
    fn same_state(&self, other: &dyn Any) -> bool;
}

impl<T, A> Model<T> for A
where
    T: Template,
    A: App<T> + Clone + Eq + Send + Sync + 'static,
{
    fn copy_model(&self) -> Box<dyn Model<T>> {
        Box::new(self.clone())
    }

    fn same_state(&self, other: &dyn Any) -> bool {
        other.downcast_ref::<Self>() == Some(self)
    }
}

impl<T: Template> Instance<T> {
    /// Starts a fresh model and returns its initial effects to the template driver.
    pub fn launch(create: fn() -> Self, launch: Launch) -> (Self, Vec<T::Effect>) {
        let mut instance = create();
        let effects = instance.start(launch);
        (instance, effects)
    }

    pub fn new(app: impl App<T> + Clone + Eq + Send + Sync + 'static) -> Self {
        Self(Box::new(app))
    }
}

impl<T: Template> App<T> for Instance<T> {
    fn start(&mut self, launch: Launch) -> Vec<T::Effect> {
        self.0.start(launch)
    }
    fn update(&mut self, event: T::Event) -> Vec<T::Effect> {
        self.0.update(event)
    }
    fn page(&self) -> T::Page<'_> {
        self.0.page()
    }
    fn request_close(&mut self) -> Close {
        self.0.request_close()
    }
}

impl<T: Template> Clone for Instance<T> {
    fn clone(&self) -> Self {
        Self(self.0.copy_model())
    }
}

impl<T: Template> fmt::Debug for Instance<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Instance").finish_non_exhaustive()
    }
}

impl<T: Template> PartialEq for Instance<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_state(&*other.0)
    }
}

impl<T: Template> Eq for Instance<T> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Effect, Event, ListDetail};

    #[derive(Clone, PartialEq, Eq)]
    struct Counter(u64);

    impl App for Counter {
        fn start(&mut self, _: Launch) -> Vec<Effect> {
            Vec::new()
        }
        fn update(&mut self, _: Event) -> Vec<Effect> {
            self.0 += 1;
            Vec::new()
        }
        fn page(&self) -> ListDetail<'_> {
            ListDetail {
                revision: self.0,
                ..Default::default()
            }
        }
        fn request_close(&mut self) -> Close {
            Close::Allow
        }
    }

    #[test]
    fn host_debug_output_does_not_include_private_application_state() {
        let app = Instance::new(Counter(123456));
        assert_eq!(format!("{app:?}"), "Instance { .. }");
    }

    #[test]
    fn a_copied_window_has_independent_state() {
        let mut window = Instance::new(Counter(3));
        let snapshot = window.clone();
        assert_eq!(snapshot, window);
        window.update(Event::LanguageChanged);
        assert_ne!(snapshot, window);
        assert_eq!(snapshot.page().revision, 3);
        assert_eq!(window.page().revision, 4);
        assert_eq!(window.request_close(), Close::Allow);
    }
}
