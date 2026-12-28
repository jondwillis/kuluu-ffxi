//! The one link to the search server. A player search and a comment request
//! share it: while either waits for its answer, neither is sent again
//! (docs/charts/communication-search-comment.md).

use bevy::prelude::*;

/// Who waits on the search server. Each flag is written only by its owner.
#[derive(Resource, Debug, Default)]
pub(super) struct SearchLink {
    pub(super) search: bool,
    pub(super) comment: bool,
}

impl SearchLink {
    pub(super) fn busy(&self) -> bool {
        self.search || self.comment
    }
}
