//! What a launcher composition provides.
//!
//! A step is a part of the way into the world. Exactly one plugin provides each step, and a
//! composition that lacks one stops at startup. A workflow is optional: its plugin offers it, and
//! the screens show its entry only then.

use bevy::prelude::*;

/// A part of the launcher that signing in, choosing a character or entering the world needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LauncherStep {
    Shell,
    SignIn,
    ErrorBox,
    Agreement,
    LobbyDialogs,
    ServerProfiles,
    InstallSetup,
    Settings,
    SettingsManagement,
    CharacterSelect,
    /// The screen of `LauncherState::CharList`: the reference roster or the compact list.
    CharacterList,
    CharacterDeletion,
    WorldHandoff,
}

impl LauncherStep {
    const ALL: [Self; 13] = [
        Self::Shell,
        Self::SignIn,
        Self::ErrorBox,
        Self::Agreement,
        Self::LobbyDialogs,
        Self::ServerProfiles,
        Self::InstallSetup,
        Self::Settings,
        Self::SettingsManagement,
        Self::CharacterSelect,
        Self::CharacterList,
        Self::CharacterDeletion,
        Self::WorldHandoff,
    ];
}

#[derive(Resource, Default)]
struct LauncherSteps(Vec<LauncherStep>);

/// Records that the calling plugin provides `step`.
pub(super) fn provide_step(app: &mut App, step: LauncherStep) {
    let mut steps = app.world_mut().get_resource_or_init::<LauncherSteps>();
    assert!(
        !steps.0.contains(&step),
        "two launcher plugins provide {step:?}; disable one of them"
    );
    steps.0.push(step);
}

pub(super) fn assert_every_step(app: &App) {
    let steps = app.world().get_resource::<LauncherSteps>();
    let missing: Vec<LauncherStep> = LauncherStep::ALL
        .into_iter()
        .filter(|step| !steps.is_some_and(|steps| steps.0.contains(step)))
        .collect();
    assert!(
        missing.is_empty(),
        "no launcher plugin provides {missing:?}; add the plugin or its replacement"
    );
}

/// A launcher workflow that a composition may leave out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LauncherWorkflow {
    CreateAccount,
    ChangePassword,
    CreateCharacter,
}

/// The optional workflows this composition offers. A screen shows no entry for the others.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LauncherWorkflows(Vec<LauncherWorkflow>);

impl LauncherWorkflows {
    pub(crate) fn offers(&self, workflow: LauncherWorkflow) -> bool {
        self.0.contains(&workflow)
    }

    #[cfg(test)]
    pub(crate) fn every() -> Self {
        Self(vec![
            LauncherWorkflow::CreateAccount,
            LauncherWorkflow::ChangePassword,
            LauncherWorkflow::CreateCharacter,
        ])
    }
}

/// Records that the calling plugin owns the screens of `workflow`.
pub(super) fn offer_workflow(app: &mut App, workflow: LauncherWorkflow) {
    let mut workflows = app.world_mut().get_resource_or_init::<LauncherWorkflows>();
    assert!(
        !workflows.offers(workflow),
        "two launcher plugins offer {workflow:?}; disable one of them"
    );
    workflows.0.push(workflow);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "no launcher plugin provides [WorldHandoff]")]
    fn a_missing_step_is_named() {
        let mut app = App::new();
        for step in LauncherStep::ALL {
            if step != LauncherStep::WorldHandoff {
                provide_step(&mut app, step);
            }
        }
        assert_every_step(&app);
    }

    #[test]
    #[should_panic(expected = "two launcher plugins provide CharacterList")]
    fn a_step_has_one_provider() {
        let mut app = App::new();
        provide_step(&mut app, LauncherStep::CharacterList);
        provide_step(&mut app, LauncherStep::CharacterList);
    }

    #[test]
    #[should_panic(expected = "two launcher plugins offer CreateCharacter")]
    fn a_workflow_has_one_owner() {
        let mut app = App::new();
        offer_workflow(&mut app, LauncherWorkflow::CreateCharacter);
        offer_workflow(&mut app, LauncherWorkflow::CreateCharacter);
    }
}
