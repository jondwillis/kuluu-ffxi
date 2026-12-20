//! The order of Kuluu's passes on the operator view between Bevy's
//! post-processing and the interface passes.
//!
//! A pass in this slot reads the view's current main texture when its system
//! runs, and a pass that calls `ViewTarget::post_process_write` flips that
//! texture at the same moment. The commands of each pass are submitted later,
//! in schedule order. Two passes with no order between them can run in either
//! order from tick to tick; when the run order and the schedule order differ,
//! one pass draws on a texture that the other then overwrites. The lens flare
//! and the nameplates did this, and every nameplate vanished for single frames.
//!
//! Each pass in the slot therefore joins [`ProcessedFramePass`], which is one
//! chain. A new pass takes a place in the chain; it does not order itself
//! against Bevy's sets directly.

use bevy::core_pipeline::{upscaling::upscaling, Core3d, Core3dSystems};
use bevy::ecs::schedule::{InternedSystemSet, ScheduleConfigs};
use bevy::prelude::*;

/// The passes in the slot, in the order they run and draw.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProcessedFramePass {
    /// Applies the Config > Gameplay Gamma gains to the scene, before any
    /// nameplate or interface pixel is drawn.
    SceneGamma,
    /// Flips the main texture: copies the frame and adds the flare.
    LensFlare,
    /// Draws heat and water distortion over the frame.
    Distortion,
    /// Draws the distortion-model rings, which brighten the frame behind them.
    DistortionRing,
    /// Draws the nameplates over the finished scene.
    Nameplates,
    /// Mixes the previous displayed frame over this one for scheduler stage 0x0E, nameplates
    /// included, and keeps the result as the next frame's history.
    Afterimage,
    /// Holds the frame, nameplates included, for an event camera's shot
    /// dissolve, and draws the held frame over a later one.
    ShotDissolve,
    LauncherFilter,
}

fn chain() -> ScheduleConfigs<InternedSystemSet> {
    (
        ProcessedFramePass::SceneGamma,
        ProcessedFramePass::LensFlare,
        ProcessedFramePass::Distortion,
        ProcessedFramePass::DistortionRing,
        ProcessedFramePass::Nameplates,
        ProcessedFramePass::Afterimage,
        ProcessedFramePass::ShotDissolve,
        ProcessedFramePass::LauncherFilter,
    )
        .chain()
}

/// Places the chain after Bevy's post-processing and before the interface
/// passes and upscaling. Each pass plugin calls this, so a pass keeps its
/// place when another pass plugin is omitted. Repeated calls add nothing.
pub fn configure_processed_frame_order(render_app: &mut SubApp) {
    render_app.configure_sets(
        Core3d,
        chain()
            .after(Core3dSystems::PostProcess)
            .before(bevy::ui_render::ui_pass)
            .before(crate::schedule_sets::ByteSpaceUiPassSet)
            .before(upscaling),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::{MultiThreadedExecutor, Schedule};

    #[derive(Resource, Default)]
    struct Ran(std::sync::Mutex<Vec<ProcessedFramePass>>);

    fn record(pass: ProcessedFramePass) -> impl Fn(Res<Ran>) {
        move |ran: Res<Ran>| ran.0.lock().unwrap().push(pass)
    }

    /// The members run in the declared order on the multi-threaded executor,
    /// whatever order they were added in.
    #[test]
    fn the_passes_run_in_one_order() {
        let mut world = World::new();
        world.init_resource::<Ran>();
        let mut schedule = Schedule::default();
        schedule.set_executor(MultiThreadedExecutor::new());
        schedule.configure_sets(chain());
        schedule.add_systems((
            record(ProcessedFramePass::LauncherFilter).in_set(ProcessedFramePass::LauncherFilter),
            record(ProcessedFramePass::ShotDissolve).in_set(ProcessedFramePass::ShotDissolve),
            record(ProcessedFramePass::Afterimage).in_set(ProcessedFramePass::Afterimage),
            record(ProcessedFramePass::Nameplates).in_set(ProcessedFramePass::Nameplates),
            record(ProcessedFramePass::DistortionRing).in_set(ProcessedFramePass::DistortionRing),
            record(ProcessedFramePass::Distortion).in_set(ProcessedFramePass::Distortion),
            record(ProcessedFramePass::LensFlare).in_set(ProcessedFramePass::LensFlare),
            record(ProcessedFramePass::SceneGamma).in_set(ProcessedFramePass::SceneGamma),
        ));
        for _ in 0..64 {
            world.resource::<Ran>().0.lock().unwrap().clear();
            schedule.run(&mut world);
            assert_eq!(
                *world.resource::<Ran>().0.lock().unwrap(),
                [
                    ProcessedFramePass::SceneGamma,
                    ProcessedFramePass::LensFlare,
                    ProcessedFramePass::Distortion,
                    ProcessedFramePass::DistortionRing,
                    ProcessedFramePass::Nameplates,
                    ProcessedFramePass::Afterimage,
                    ProcessedFramePass::ShotDissolve,
                    ProcessedFramePass::LauncherFilter,
                ]
            );
        }
    }

    /// A pass that orders itself after Bevy's post-processing has no place in
    /// the chain. Only this module and the interface pass, which the chain
    /// names as its end, may do so.
    #[test]
    fn no_pass_takes_the_slot_outside_the_chain() {
        const SLOT: &str = concat!(".after(Core3dSystems::", "PostProcess)");
        const ALLOWED: [&str; 2] = ["processed_frame_order.rs", "byte_space_ui.rs"];
        // Every crate of the kuluu-render family, so the scan survives a layer split.
        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut stack: Vec<_> = std::fs::read_dir(&workspace)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|dir| {
                dir.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("kuluu-render"))
            })
            .map(|dir| dir.join("src"))
            .filter(|dir| dir.is_dir())
            .collect();
        let mut offenders = Vec::new();
        let mut checked = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    checked += 1;
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    let source = std::fs::read_to_string(&path).unwrap();
                    let in_code = source
                        .lines()
                        .any(|line| !line.trim_start().starts_with("//") && line.contains(SLOT));
                    if in_code && !ALLOWED.contains(&name.as_str()) {
                        offenders.push(name);
                    }
                }
            }
        }
        assert!(checked > 100, "the source tree was not found");
        assert!(
            offenders.is_empty(),
            "give these passes a ProcessedFramePass member: {offenders:?}"
        );
    }
}
