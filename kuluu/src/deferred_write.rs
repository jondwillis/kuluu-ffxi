//! The write half of a setting store. The store records what it has to write, and its
//! [`StorePersistencePlugin`] writes it at the end of the same frame. Without that member the
//! store loads and keeps the values of the session, and writes no file.

use std::marker::PhantomData;

use bevy::ecs::component::Mutable;
use bevy::prelude::{App, DetectChangesMut, Plugin, PostUpdate, ResMut, Resource};

pub trait DeferredWrite: Resource<Mutability = Mutable> {
    /// Writes what the store recorded since the last call, if anything.
    fn write_pending(&mut self);
}

fn write_pending<R: DeferredWrite>(store: Option<ResMut<R>>) {
    if let Some(mut store) = store {
        // A write changes no value that a reader of the store uses.
        store.bypass_change_detection().write_pending();
    }
}

/// The one writer of the file behind the store `R`.
pub struct StorePersistencePlugin<R>(PhantomData<fn() -> R>);

impl<R> Default for StorePersistencePlugin<R> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<R: DeferredWrite> Plugin for StorePersistencePlugin<R> {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, write_pending::<R>);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::ability_order_store::{AbilityOrderStore, AbilityOrderStoreRes, AbilityOrders};
    use crate::item_order_store::{ItemOrderStore, ItemOrderStoreRes};
    use crate::spell_order_store::SpellOrderStoreRes;

    const CHAR_ID: u32 = 7;

    /// Loads a character, records a change, and runs a frame with or without the member.
    fn check<R: DeferredWrite>(make: impl Fn(&Path) -> R, record: impl Fn(&mut R)) {
        for persists in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("store.json");
            let mut app = App::new();
            app.insert_resource(make(&path));
            if persists {
                app.add_plugins(StorePersistencePlugin::<R>::default());
            }
            record(&mut app.world_mut().resource_mut::<R>());
            app.update();
            assert_eq!(path.exists(), persists);
        }
    }

    #[test]
    fn only_the_persistence_member_writes_a_recorded_change() {
        check(
            |path| ItemOrderStoreRes::new(Some(ItemOrderStore::new(path))),
            |res| {
                res.sync(CHAR_ID, &[]);
                res.sync(CHAR_ID, &[2, 1]);
            },
        );
        check(
            |path| AbilityOrderStoreRes::new(Some(AbilityOrderStore::new(path))),
            |res| {
                res.load(CHAR_ID);
                res.save_if_changed(CHAR_ID, &AbilityOrders::from([(2, vec![5, 3])]));
            },
        );
        check(
            |path| SpellOrderStoreRes::new(Some(path.to_owned())),
            |res| {
                res.load(CHAR_ID);
                res.save_if_changed(CHAR_ID, &[473]);
            },
        );
    }
}
