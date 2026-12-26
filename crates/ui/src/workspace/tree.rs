use workspace_protocol::SessionId;

use super::{WorkspaceSplitMode, layout::SplitSizes};

/// The requested grid or row of up to three windows survives size-driven hiding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceTree {
    Window(SessionId),
    Split {
        axis: WorkspaceSplitMode,
        sizes: SplitSizes,
        first: Box<Self>,
        second: Box<Self>,
    },
}

impl WorkspaceTree {
    pub fn ids(&self) -> Vec<SessionId> {
        match self {
            Self::Window(id) => vec![*id],
            Self::Split { first, second, .. } => {
                let mut ids = first.ids();
                ids.extend(second.ids());
                ids
            }
        }
    }

    pub fn dimensions(&self) -> (usize, usize) {
        match self {
            Self::Window(_) => (1, 1),
            Self::Split {
                axis,
                first,
                second,
                ..
            } => {
                let (a, b) = first.dimensions();
                let (c, d) = second.dimensions();
                match axis {
                    WorkspaceSplitMode::LeftRight => (a + c, b.max(d)),
                    WorkspaceSplitMode::TopBottom => (a.max(c), b + d),
                }
            }
        }
    }

    pub fn split(&mut self, id: SessionId, next: SessionId, axis: WorkspaceSplitMode) -> bool {
        let Some(tree) = self.with_split(id, next, axis) else {
            return false;
        };
        *self = tree;
        true
    }

    pub(super) fn with_split(
        &self,
        id: SessionId,
        next: SessionId,
        axis: WorkspaceSplitMode,
    ) -> Option<Self> {
        self.with_neighbor(&Self::Window(id), next, axis, false)
    }

    pub fn replace(&mut self, id: SessionId, next: SessionId) {
        self.map_windows(|current| if current == id { next } else { current });
    }

    /// Exchange occupants without changing the split axes or pane sizes.
    pub fn swap(&mut self, a: SessionId, b: SessionId) -> bool {
        let ids = self.ids();
        if !ids.contains(&a) || !ids.contains(&b) {
            return false;
        }
        self.map_windows(|current| match current {
            id if id == a => b,
            id if id == b => a,
            id => id,
        });
        true
    }

    fn map_windows(&mut self, map: impl Fn(SessionId) -> SessionId + Copy) {
        match self {
            Self::Window(current) => *current = map(*current),
            Self::Split { first, second, .. } => {
                first.map_windows(map);
                second.map_windows(map);
            }
        }
    }

    pub fn retain(&self, ids: &[SessionId]) -> Option<Self> {
        match self {
            Self::Window(id) => ids.contains(id).then(|| self.clone()),
            Self::Split {
                axis,
                first,
                second,
                sizes,
            } => match (first.retain(ids), second.retain(ids)) {
                (Some(first), Some(second)) => Some(Self::Split {
                    axis: *axis,
                    sizes: sizes.retained(&first, &second),
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (first, second) => first.or(second),
            },
        }
    }

    pub fn without(&self, id: SessionId) -> Option<Self> {
        self.retain(
            &self
                .ids()
                .into_iter()
                .filter(|other| *other != id)
                .collect::<Vec<_>>(),
        )
    }

    pub fn restore(&self, previous: &Self, id: SessionId) -> Option<Self> {
        let (axis, before, sibling) = previous.placement(id)?;
        if previous.without(id).as_ref() == Some(self) {
            return Some(previous.clone());
        }
        self.with_neighbor(&sibling, id, axis, before)
    }

    fn with_neighbor(
        &self,
        sibling: &Self,
        id: SessionId,
        axis: WorkspaceSplitMode,
        before: bool,
    ) -> Option<Self> {
        if self.ids().contains(&id) {
            return None;
        }
        let mut result = self.clone();
        (result.insert_beside(sibling, id, axis, before)
            && matches!(result.dimensions(), (1..=2, 1..=2) | (3, 1)))
        .then_some(result)
    }

    fn placement(&self, id: SessionId) -> Option<(WorkspaceSplitMode, bool, Self)> {
        let Self::Split {
            axis,
            first,
            second,
            ..
        } = self
        else {
            return None;
        };
        if **first == Self::Window(id) {
            Some((*axis, true, *second.clone()))
        } else if **second == Self::Window(id) {
            Some((*axis, false, *first.clone()))
        } else {
            first.placement(id).or_else(|| second.placement(id))
        }
    }

    fn insert_beside(
        &mut self,
        sibling: &Self,
        id: SessionId,
        axis: WorkspaceSplitMode,
        before: bool,
    ) -> bool {
        // A pair can be resized while the full-length pane of a T is minimized.
        let same_slot = match (&*self, sibling) {
            (Self::Split { axis: a, .. }, Self::Split { axis: b, .. }) => {
                a == b && self.ids() == sibling.ids()
            }
            _ => self == sibling,
        };
        if same_slot {
            let (first, second) = if before {
                (Self::Window(id), self.clone())
            } else {
                (self.clone(), Self::Window(id))
            };
            *self = Self::Split {
                axis,
                sizes: SplitSizes::default(),
                first: Box::new(first),
                second: Box::new(second),
            };
            true
        } else if let Self::Split { first, second, .. } = self {
            first.insert_beside(sibling, id, axis, before)
                || second.insert_beside(sibling, id, axis, before)
        } else {
            false
        }
    }
}
