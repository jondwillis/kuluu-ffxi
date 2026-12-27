use bevy::app::OnAppExitSystems;
use bevy::prelude::{
    Added, App, AppExit, Component, IntoScheduleConfigs, Last, MessageReader, Query, Update, With,
};
use bevy::window::{PrimaryWindow, RawHandleWrapper};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

#[derive(Clone, Copy)]
pub enum Stage {
    AppExitObserved = 1,
    AppRunReturned = 2,
    RuntimeDropped = 3,
    MainReturning = 4,
}

fn stage_name(v: u8) -> &'static str {
    match v {
        0 => "idle (no AppExit yet)",
        1 => "AppExit observed — Bevy/winit/wgpu teardown beginning",
        2 => "app.run() returned — winit loop exited cleanly",
        3 => "tokio runtime dropped",
        4 => "main returning — process should terminate now",
        _ => "unknown",
    }
}

static LAST_STAGE: AtomicU8 = AtomicU8::new(0);
static ARMED: AtomicBool = AtomicBool::new(false);
static COMPLETE: AtomicBool = AtomicBool::new(false);

pub fn mark(stage: Stage) {
    let v = stage as u8;
    LAST_STAGE.store(v, Ordering::SeqCst);
    tracing::info!(stage = stage_name(v), "exit-watchdog: teardown checkpoint");
}

pub fn note_complete() {
    COMPLETE.store(true, Ordering::SeqCst);
}

/// Arms the watchdog in the frame that requests the exit, and keeps the window open until
/// the process ends.
pub(super) fn configure(app: &mut App) {
    on_exit_request(app, arm);
    app.add_systems(Update, keep_for_process::<RawHandleWrapper>);
}

/// Leaks one share of the primary window's handle, so no other thread drops the last one.
/// macOS closes a window on the main thread: a render thread that drops the last share waits
/// for the main thread, which the teardown holds while it waits for the render thread.
fn keep_for_process<H: Component + Clone>(added: Query<&H, (With<PrimaryWindow>, Added<H>)>) {
    for handle in &added {
        std::mem::forget(handle.clone());
    }
}

/// Runs `arm` in the set that follows Bevy's own request for a closed window. The window
/// runner starts no frame after a request, so an earlier system can miss it.
fn on_exit_request(app: &mut App, arm: fn()) {
    let arm_on_request = move |mut exits: MessageReader<AppExit>| {
        if exits.read().next().is_some() {
            arm();
        }
    };
    app.add_systems(Last, arm_on_request.in_set(OnAppExitSystems));
}

#[allow(
    clippy::disallowed_methods,
    reason = "The exit watchdog uses its own blocking thread."
)]
fn arm() {
    if ARMED.swap(true, Ordering::SeqCst) {
        return;
    }
    mark(Stage::AppExitObserved);

    let mode = std::env::var("FFXI_EXIT_WATCHDOG").unwrap_or_default();
    if mode == "off" {
        tracing::info!("exit-watchdog: disabled via FFXI_EXIT_WATCHDOG=off");
        return;
    }
    let abort_on_timeout = mode != "exit";
    let secs = std::env::var("FFXI_EXIT_WATCHDOG_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(8);

    let _ = std::thread::Builder::new()
        .name("exit-watchdog".into())
        .spawn(move || {
            let limit = Duration::from_secs(secs);
            let step = Duration::from_millis(100);
            let mut waited = Duration::ZERO;
            while waited < limit {
                if COMPLETE.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(step);
                waited += step;
            }
            if COMPLETE.load(Ordering::SeqCst) {
                return;
            }

            let stage = LAST_STAGE.load(Ordering::SeqCst);
            tracing::error!(
                stuck_after_secs = secs,
                last_stage = stage_name(stage),
                "exit-watchdog: process did not finish exiting; the main thread is wedged"
            );
            if abort_on_timeout {
                // SIGABRT (rather than a quiet exit) so the OS captures an all-thread
                // backtrace pinpointing the wedged call — macOS writes it to
                // ~/Library/Logs/DiagnosticReports/. FFXI_EXIT_WATCHDOG=exit for a
                // quiet exit, =off to disable.
                tracing::error!(
                    "exit-watchdog: aborting to capture a crash report \
                     (~/Library/Logs/DiagnosticReports/)"
                );
                std::process::abort();
            } else {
                std::process::exit(0);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::{ExitCondition, WindowPlugin};
    use std::sync::Arc;

    #[test]
    fn the_frame_that_closes_the_last_window_arms_the_watchdog() {
        static ARMS: AtomicU8 = AtomicU8::new(0);
        let mut app = App::new();
        on_exit_request(&mut app, || {
            ARMS.fetch_add(1, Ordering::SeqCst);
        });
        app.add_plugins(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::OnAllClosed,
            ..Default::default()
        });
        app.update();
        assert_eq!(ARMS.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_despawned_primary_window_keeps_its_handle() {
        #[derive(Component, Clone)]
        struct Handle(#[expect(dead_code, reason = "only its share count is read")] Arc<()>);

        let share = Arc::new(());
        let mut app = App::new();
        app.add_systems(Update, keep_for_process::<Handle>);
        let window = app
            .world_mut()
            .spawn((PrimaryWindow, Handle(share.clone())))
            .id();
        app.update();
        app.update();
        app.world_mut().despawn(window);
        assert_eq!(Arc::strong_count(&share), 2);
    }
}
