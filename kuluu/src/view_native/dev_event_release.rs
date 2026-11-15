//! The optional developer release for server events the client left open.

use bevy::prelude::*;

/// Marks the developer event release as selected for sessions this app opens.
#[derive(Resource, Debug, Default)]
pub struct DevEventRelease;

/// Lets a grace timer or walking away end a server event the client left
/// open, with a client line for each. The reference has no such release: it
/// keeps the event open with no log line (kuluu-next-t6c4.1). So the baseline
/// profile omits this plugin. It applies to sessions opened after it is added.
pub struct DevEventReleasePlugin;

impl Plugin for DevEventReleasePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DevEventRelease>();
    }
}

pub(super) fn event_end_policy(dev_event_release: bool) -> kuluu_session::session::EventEndPolicy {
    use kuluu_session::session::EventEndPolicy;
    if dev_event_release {
        EventEndPolicy::PlayerDrivenWithDevRelease
    } else {
        EventEndPolicy::PlayerDriven
    }
}

#[cfg(test)]
mod tests {
    use super::{event_end_policy, DevEventRelease, DevEventReleasePlugin};
    use bevy::prelude::*;
    use kuluu_session::session::EventEndPolicy;

    fn policy(app: &App) -> EventEndPolicy {
        event_end_policy(app.world().contains_resource::<DevEventRelease>())
    }

    #[test]
    fn without_the_plugin_only_the_player_ends_events() {
        assert_eq!(policy(&App::new()), EventEndPolicy::PlayerDriven);
    }

    #[test]
    fn the_plugin_selects_the_developer_release() {
        let mut app = App::new();
        app.add_plugins(DevEventReleasePlugin);
        assert_eq!(policy(&app), EventEndPolicy::PlayerDrivenWithDevRelease);
    }
}
