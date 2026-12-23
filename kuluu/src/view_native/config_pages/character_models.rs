//! Applies the Config > Misc. Character Models Displayed value to the
//! renderer's actor draw budget.

use bevy::prelude::*;
use kuluu_render::actor_draw_budget::CharacterModelsLimit;
use kuluu_render::hud::config_page::ConfigFieldValuesExt;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};

pub(in crate::view_native) const CHARACTER_MODELS: ConfigKey = ConfigKey::new("character_models");

/// Writes the committed value before the budget pass reads it. Without the
/// renderer's resource the field has no effect.
pub(super) fn apply_character_models(
    values: Res<ConfigFieldValues>,
    limit: Option<ResMut<CharacterModelsLimit>>,
) {
    let Some(mut limit) = limit else {
        return;
    };
    let want = values.get(CHARACTER_MODELS);
    if limit.0 != want {
        limit.0 = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_value_reaches_the_budget_limit() {
        let mut app = App::new();
        app.init_resource::<ConfigFieldValues>()
            .init_resource::<CharacterModelsLimit>()
            .add_systems(Update, apply_character_models);
        app.update();
        assert_eq!(app.world().resource::<CharacterModelsLimit>().0, 50);
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(CHARACTER_MODELS, 25);
        app.update();
        assert_eq!(app.world().resource::<CharacterModelsLimit>().0, 25);
    }
}
