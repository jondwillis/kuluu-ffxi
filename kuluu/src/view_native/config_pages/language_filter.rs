//! Config > Global > Chat Language Filter: loads the install's profanity
//! dictionary and publishes it while the field is ON.

use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::word_mask::WordMask;
use kuluu_render::chat_mask::ChatWordMask;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigFieldValuesExt, ConfigKey};

use crate::view_native::DatRootRes;

pub(super) const CHAT_LANGUAGE_FILTER: ConfigKey = ConfigKey::new("chat_language_filter");

const ON: u16 = 1;

/// The dictionary of the current install; `None` when the install has none.
#[derive(Resource, Debug, Default)]
struct Dictionary(Option<Arc<WordMask>>);

pub(super) struct ChatLanguageFilterPlugin;

impl Plugin for ChatLanguageFilterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dictionary>()
            .init_resource::<ChatWordMask>()
            .add_systems(
                Update,
                (
                    load_dictionary.run_if(resource_exists_and_changed::<DatRootRes>),
                    follow_field,
                )
                    .chain()
                    .after(super::publish_config_values),
            );
    }
}

fn load_dictionary(dat: Res<DatRootRes>, mut dictionary: ResMut<Dictionary>) {
    let Some(root) = dat.get() else {
        dictionary.0 = None;
        return;
    };
    dictionary.0 = match WordMask::load(root.root()) {
        Ok(mask) => Some(Arc::new(mask)),
        Err(error) => {
            tracing::warn!(%error, "Chat Language Filter: no dictionary, chat is not masked");
            None
        }
    };
}

fn follow_field(
    values: Res<ConfigFieldValues>,
    dictionary: Res<Dictionary>,
    mut mask: ResMut<ChatWordMask>,
) {
    if !values.is_changed() && !dictionary.is_changed() {
        return;
    }
    mask.0 = (values.get(CHAT_LANGUAGE_FILTER) == ON)
        .then(|| dictionary.0.clone())
        .flatten();
}
