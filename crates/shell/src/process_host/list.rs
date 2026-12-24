//! The registration pairs an application's requests with one service per window.
use tundra_sdk::{App, Close, Effect, Event, Instance, Launch, ListDetail, RequestId, list};

#[derive(Clone, Copy)]
pub(crate) enum ListFactory {
    Standard(fn() -> Instance),
    Bound(fn() -> Box<dyn HostedList>),
}

impl ListFactory {
    pub(crate) fn create(self, packages: bool) -> Box<dyn HostedList> {
        match self {
            Self::Standard(create) if packages => Box::new(create()),
            Self::Standard(create) => bind(create(), Unavailable::default()),
            Self::Bound(create) => create(),
        }
    }
}

pub(crate) trait HostedList: App {
    fn poll(&mut self) -> Option<Vec<Effect>> {
        None
    }
    fn waiting(&self) -> bool {
        false
    }
}

impl HostedList for Instance {}

pub(crate) trait ListService {
    type Request: 'static;
    type Reply: 'static;
    fn submit(&mut self, id: RequestId, request: Self::Request);
    fn cancel(&mut self, id: RequestId);
    fn poll(&mut self) -> Vec<(RequestId, Self::Reply)>;
}

// Older local lists use the default request types but have no access to package operations.
#[derive(Default)]
struct Unavailable(Vec<(RequestId, tundra_sdk::ServiceResult)>);

impl ListService for Unavailable {
    type Request = tundra_sdk::SystemRequest;
    type Reply = tundra_sdk::ServiceResult;

    fn submit(&mut self, id: RequestId, _: Self::Request) {
        self.0.push((
            id,
            Self::Reply::Denied(i18n::msg!("sdk-operation-session-denied").into()),
        ));
    }
    fn cancel(&mut self, id: RequestId) {
        self.0.retain(|(key, _)| *key != id);
    }
    fn poll(&mut self) -> Vec<(RequestId, Self::Reply)> {
        std::mem::take(&mut self.0)
    }
}

struct BoundList<S: ListService> {
    app: Instance<list::Template<S::Request, S::Reply>>,
    service: S,
    pending: std::collections::BTreeSet<RequestId>,
    last: RequestId,
}

pub(crate) fn bind<S: ListService + 'static>(
    app: Instance<list::Template<S::Request, S::Reply>>,
    service: S,
) -> Box<dyn HostedList> {
    Box::new(BoundList {
        app,
        service,
        pending: Default::default(),
        last: 0,
    })
}

impl<S: ListService> BoundList<S> {
    fn apply(&mut self, effects: Vec<list::Effect<S::Request>>) -> Vec<Effect> {
        let mut output = Vec::new();
        for effect in effects {
            match effect {
                list::Effect::Request(id, request) if id > self.last => {
                    self.last = id;
                    self.pending.insert(id);
                    self.service.submit(id, request);
                }
                list::Effect::Cancel(id) if self.pending.remove(&id) => self.service.cancel(id),
                list::Effect::Notify(message) => output.push(Effect::Notify(message)),
                list::Effect::AddLauncherCommand { name, command } => {
                    output.push(Effect::AddLauncherCommand { name, command })
                }
                _ => {}
            }
        }
        output
    }
}

impl<S: ListService> App for BoundList<S> {
    fn start(&mut self, launch: Launch) -> Vec<Effect> {
        let effects = self.app.start(launch);
        self.apply(effects)
    }
    fn update(&mut self, event: Event) -> Vec<Effect> {
        let Some(input) = event.input() else {
            return Vec::new();
        };
        let effects = self.app.update(input);
        self.apply(effects)
    }
    fn page(&self) -> ListDetail<'_> {
        self.app.page()
    }
    fn request_close(&mut self) -> Close {
        self.app.request_close()
    }
}

impl<S: ListService> HostedList for BoundList<S> {
    fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    fn poll(&mut self) -> Option<Vec<Effect>> {
        let mut output = None;
        let last_submitted = self.last;
        for (id, result) in self.service.poll() {
            if id <= last_submitted && self.pending.remove(&id) {
                let effects = self.app.update(list::Event::Result(id, result));
                output
                    .get_or_insert_with(Vec::new)
                    .extend(self.apply(effects));
            }
        }
        output
    }
}

impl<S: ListService> Drop for BoundList<S> {
    fn drop(&mut self) {
        for &id in &self.pending {
            self.service.cancel(id);
        }
    }
}
