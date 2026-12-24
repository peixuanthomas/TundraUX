//! A list can use local data or its own typed request and reply pair.
use crate::{ListDetail, Notification, RequestId, Selection};
use std::{convert::Infallible, marker::PhantomData};

pub struct Template<Q = Infallible, R = Infallible>(PhantomData<fn(Q) -> R>);

impl<Q, R> crate::Template for Template<Q, R> {
    type Page<'a> = ListDetail<'a>;
    type Event = Event<R>;
    type Effect = Effect<Q>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event<R = Infallible> {
    Command(String),
    Filter(String),
    Selection(Selection),
    Details(String),
    Choice(Option<String>),
    LanguageChanged,
    Result(RequestId, R),
}

impl<R> Event<R> {
    /// Only a service can supply the result for a request.
    pub fn input<T>(self) -> Option<Event<T>> {
        Some(match self {
            Self::Command(id) => Event::Command(id),
            Self::Filter(filter) => Event::Filter(filter),
            Self::Selection(selection) => Event::Selection(selection),
            Self::Details(id) => Event::Details(id),
            Self::Choice(value) => Event::Choice(value),
            Self::LanguageChanged => Event::LanguageChanged,
            Self::Result(..) => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect<Q = Infallible> {
    Request(RequestId, Q),
    Cancel(RequestId),
    AddLauncherCommand { name: String, command: String },
    Notify(Notification),
}
