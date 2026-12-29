use bevy::prelude::*;

// Hybrid-core scheduling is per-OS: macOS QoS classes steer P- vs E-cores
// directly; Windows steers via thread priority (plus EcoQoS power throttling,
// see kuluu-3q8t for the follow-up); Linux only offers per-thread niceness and
// leaves core placement to capacity-aware scheduling. No OS exposes pinning we
// should use, so this module classifies threads by ROLE and translates per-OS.
// Observed motivation: frame-critical threads at default class get parked on
// E-cores under contention (E-cores pegged, P-cores idle in a Jeuno crowd).
#[derive(Clone, Copy)]
pub enum ThreadClass {
    FrameCritical,
    AsyncCompute,
    Background,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::ThreadClass;

    // XNU pthread/qos.h class values.
    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
    const QOS_CLASS_USER_INITIATED: u32 = 0x19;
    const QOS_CLASS_UTILITY: u32 = 0x11;

    extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }

    pub fn classify_current_thread(class: ThreadClass) {
        let qos = match class {
            ThreadClass::FrameCritical => QOS_CLASS_USER_INTERACTIVE,
            ThreadClass::AsyncCompute => QOS_CLASS_USER_INITIATED,
            ThreadClass::Background => QOS_CLASS_UTILITY,
        };
        // SAFETY: *_self_np only touches the calling thread's scheduling class;
        // no pointers cross the boundary and invalid classes are rejected
        // wholesale via the return code.
        let rc = unsafe { pthread_set_qos_class_self_np(qos, 0) };
        if rc != 0 {
            bevy::log::warn!("pthread_set_qos_class_self_np({qos:#x}) failed: {rc}");
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::ThreadClass;

    // processthreadsapi.h values; ABOVE_NORMAL for frame threads is the
    // conventional game setting — Windows' scheduler and Intel Thread Director
    // steer by priority/utilization, and EcoQoS opt-in for Background threads
    // is a follow-up needing real hybrid-Windows measurement (kuluu-3q8t).
    const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;

    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }

    pub fn classify_current_thread(class: ThreadClass) {
        let priority = match class {
            ThreadClass::FrameCritical => THREAD_PRIORITY_ABOVE_NORMAL,
            ThreadClass::AsyncCompute => return,
            ThreadClass::Background => THREAD_PRIORITY_BELOW_NORMAL,
        };
        // SAFETY: GetCurrentThread returns a pseudo-handle needing no close;
        // SetThreadPriority on it affects only the calling thread.
        let ok = unsafe { SetThreadPriority(GetCurrentThread(), priority) };
        if ok == 0 {
            bevy::log::warn!("SetThreadPriority({priority}) failed");
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::ThreadClass;

    // Only Background is demoted: raising priority above default needs
    // privileges on Linux, and default niceness already competes fine.
    const BACKGROUND_NICE: i32 = 5;
    const PRIO_PROCESS: i32 = 0;

    extern "C" {
        fn setpriority(which: i32, who: u32, prio: i32) -> i32;
        fn gettid() -> i32;
    }

    pub fn classify_current_thread(class: ThreadClass) {
        if !matches!(class, ThreadClass::Background) {
            return;
        }
        // SAFETY: setpriority with the calling thread's tid affects only this
        // thread's niceness; failure is reported via the return code.
        unsafe { setpriority(PRIO_PROCESS, gettid() as u32, BACKGROUND_NICE) };
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod imp {
    pub fn classify_current_thread(_class: super::ThreadClass) {}
}

pub use imp::classify_current_thread;

/// Default ceiling for compute pool workers. With [`ScheduleExecutor::Single`]
/// they serve the render world's systems and `par_iter` work.
///
/// Measured on a 10-core laptop in a busy town scene: two workers
/// held 30 and 60 FPS like six, at 87% against 102% and 149% against 190%
/// process CPU. Most systems are short, so extra workers mostly park and wake.
/// `KULUU_COMPUTE_THREADS` overrides it for comparison and for heavier machines.
pub const COMPUTE_THREAD_CEILING: usize = 2;

/// The executor for the main world's per-frame schedules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleExecutor {
    /// Bevy's single-threaded executor, on the main thread. The default.
    Single,
    /// Bevy's multi-threaded executor, on the compute pool.
    Multi,
}

impl ScheduleExecutor {
    /// The default, or `KULUU_SCHEDULE_EXECUTOR=multi` for Bevy's own choice.
    ///
    /// Measured on a 10-core laptop in a busy town scene with two
    /// compute workers. The main world runs about 1,100 short systems a frame.
    /// The multi-threaded executor spends more on task wakeups than it gains,
    /// and it takes the workers from the render world. Single-threaded
    /// schedules held 30 FPS at 66% against 79% process CPU and 60 FPS at 132%
    /// against 154%. At a 120 FPS cap they reached 79-82 FPS at 177%. The
    /// multi-threaded executor reached 56-76 FPS at 157-196% with two workers,
    /// and 77-79 FPS at 263% with six.
    fn from_setting(setting: Option<&str>) -> Self {
        match setting.map(str::trim) {
            Some(value) if value.eq_ignore_ascii_case("multi") => Self::Multi,
            _ => Self::Single,
        }
    }
}

/// Sets the executor of the main per-frame schedules. Call after
/// `DefaultPlugins` adds them. Systems keep their order constraints either way.
pub fn configure_schedule_executors(app: &mut App) {
    use bevy::ecs::schedule::SingleThreadedExecutor;
    let executor =
        ScheduleExecutor::from_setting(std::env::var("KULUU_SCHEDULE_EXECUTOR").ok().as_deref());
    bevy::log::info!(target: "perf", ?executor, "main schedule executor");
    if executor == ScheduleExecutor::Multi {
        return;
    }
    app.edit_schedule(First, single_threaded);
    app.edit_schedule(PreUpdate, single_threaded);
    app.edit_schedule(Update, single_threaded);
    app.edit_schedule(PostUpdate, single_threaded);
    app.edit_schedule(Last, single_threaded);
    if let Some(pool) = MAIN_WORLD_POOL.get() {
        separate_main_world_pool(app, pool);
    }

    fn single_threaded(schedule: &mut bevy::ecs::schedule::Schedule) {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
}

/// The compute pool of the main world, set by [`init_task_pools_with_qos`].
static MAIN_WORLD_POOL: std::sync::OnceLock<&'static bevy::tasks::ComputeTaskPool> =
    std::sync::OnceLock::new();

/// Gives the main world's schedules their own compute pool from `First` to `Last`.
///
/// A thread that waits for its parallel query runs whatever the pool holds next. On the
/// shared pool that is render work, so one short query in `PostUpdate` can hold the main
/// thread for a whole render pass. In a Steam Deck profile render work was 41% of the main
/// thread's samples. Extraction runs after `Last`, and there the main thread helps the
/// render world again.
fn separate_main_world_pool(app: &mut App, pool: &'static bevy::tasks::ComputeTaskPool) {
    use bevy::ecs::system::NonSendMarker;
    use bevy::tasks::ComputeTaskPool;
    app.add_systems(First, move |_main_thread: NonSendMarker| {
        ComputeTaskPool::set_for_thread(Some(pool));
    });
    app.add_systems(Last, |_main_thread: NonSendMarker| {
        ComputeTaskPool::set_for_thread(None);
    });
}

/// Workers of the main world's pool. Bevy runs a parallel query inline on a pool of one,
/// and its transform propagation needs at least one worker.
fn main_world_threads(total: usize) -> usize {
    if total >= 8 {
        2
    } else {
        1
    }
}

/// Compute pool size: Bevy's partition held to [`COMPUTE_THREAD_CEILING`],
/// or a positive `KULUU_COMPUTE_THREADS` value.
fn compute_threads(partitioned: usize, explicit: Option<&str>) -> usize {
    explicit
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|threads| *threads > 0)
        .unwrap_or_else(|| partitioned.min(COMPUTE_THREAD_CEILING))
}

// Mirrors bevy_app task_pool_plugin.rs TaskPoolOptions defaults (io 25% clamp
// 1..=4 of total, async-compute likewise from the remainder, compute = rest)
// so pool sizes match what TaskPoolPlugin would have built before
// `compute_threads` caps the compute pool; get_or_init before DefaultPlugins
// makes these pools win and create_default_pools no-op.
fn default_partition(total: usize) -> (usize, usize, usize) {
    // clamp AFTER min(remaining): bevy's formula lets min-floors oversubscribe
    // tiny machines rather than starve a pool.
    let slice = |remaining: usize| ((total as f32 * 0.25) as usize).min(remaining).clamp(1, 4);
    let io = slice(total);
    let async_compute = slice(total.saturating_sub(io));
    let compute = total.saturating_sub(io + async_compute).max(1);
    (io, async_compute, compute)
}

pub fn init_task_pools_with_qos() {
    use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool, TaskPoolBuilder};
    let total = std::thread::available_parallelism().map_or(1, |n| n.get());
    let (io, async_compute, compute) = default_partition(total);
    let compute = compute_threads(
        compute,
        std::env::var("KULUU_COMPUTE_THREADS").ok().as_deref(),
    );
    bevy::log::info!(target: "perf", io, async_compute, compute, "task pool threads");

    IoTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(io)
            .thread_name("IO Task Pool".to_string())
            .on_thread_spawn(|| classify_current_thread(ThreadClass::Background))
            .build()
    });
    AsyncComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(async_compute)
            .thread_name("Async Compute Taskpool".to_string())
            .on_thread_spawn(|| classify_current_thread(ThreadClass::AsyncCompute))
            .build()
    });
    ComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(compute)
            .thread_name("Compute Task Pool".to_string())
            .on_thread_spawn(|| classify_current_thread(ThreadClass::FrameCritical))
            .build()
    });
    MAIN_WORLD_POOL.get_or_init(|| {
        ComputeTaskPool::separate(
            TaskPoolBuilder::new()
                .num_threads(main_world_threads(total))
                .thread_name("Main World Pool".to_string())
                .on_thread_spawn(|| classify_current_thread(ThreadClass::FrameCritical))
                .build(),
        )
    });
}

// Runs in the Render schedule because that is the only place guaranteed to
// execute on the pipelined render thread (RenderStartup can run on the main
// thread before the sub-app migrates).
pub fn promote_render_thread(mut promoted: Local<bool>) {
    if *promoted {
        return;
    }
    *promoted = true;
    classify_current_thread(ThreadClass::FrameCritical);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_world_uses_its_own_pool_from_first_to_last() {
        use bevy::tasks::{ComputeTaskPool, TaskPoolBuilder};
        #[derive(Resource, Default)]
        struct Seen(Vec<bool>);

        ComputeTaskPool::get_or_init(Default::default);
        let pool = ComputeTaskPool::separate(TaskPoolBuilder::new().num_threads(1).build());
        let own = move || std::ptr::eq(ComputeTaskPool::get(), pool);
        let mut app = App::new();
        app.init_resource::<Seen>()
            .add_systems(Update, move |mut seen: ResMut<Seen>| seen.0.push(own()));
        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        separate_main_world_pool(&mut app, pool);
        app.update();
        assert_eq!(app.world().resource::<Seen>().0, [true]);
        assert!(!own(), "extraction uses the shared pool");
        assert!(!std::thread::spawn(own).join().unwrap());
    }

    #[test]
    fn the_main_world_pool_always_has_a_worker() {
        assert!((1..=128).all(|total| main_world_threads(total) >= 1));
    }

    #[test]
    fn partition_invariants_hold_across_core_counts() {
        for total in 1..=128 {
            let (io, ac, compute) = default_partition(total);
            assert!((1..=4).contains(&io), "io {io} out of range at {total}");
            assert!((1..=4).contains(&ac), "async {ac} out of range at {total}");
            assert!(compute >= 1, "compute floor at {total}");
            assert!(
                io + ac + compute <= total.max(3),
                "oversubscribed beyond min-floors at {total}"
            );
        }
    }

    #[test]
    fn partition_mirrors_bevy_default_examples() {
        // Spot values computed from bevy_app's formula (25% trunc, clamp 1..=4,
        // sequential remainder), not from any particular machine.
        assert_eq!(default_partition(4), (1, 1, 2));
        assert_eq!(default_partition(8), (2, 2, 4));
        assert_eq!(default_partition(16), (4, 4, 8));
        assert_eq!(default_partition(32), (4, 4, 24));
    }

    #[test]
    fn compute_threads_cap_the_partition_unless_overridden() {
        assert_eq!(compute_threads(6, None), COMPUTE_THREAD_CEILING);
        assert_eq!(compute_threads(1, None), 1);
        assert_eq!(compute_threads(6, Some("4")), 4);
        assert_eq!(compute_threads(6, Some(" 8 ")), 8);
        assert_eq!(compute_threads(6, Some("0")), COMPUTE_THREAD_CEILING);
        assert_eq!(compute_threads(6, Some("many")), COMPUTE_THREAD_CEILING);
    }

    #[test]
    fn schedules_run_single_threaded_unless_multi_is_requested() {
        assert_eq!(
            ScheduleExecutor::from_setting(None),
            ScheduleExecutor::Single
        );
        assert_eq!(
            ScheduleExecutor::from_setting(Some(" Multi ")),
            ScheduleExecutor::Multi
        );
        assert_eq!(
            ScheduleExecutor::from_setting(Some("single")),
            ScheduleExecutor::Single
        );
        assert_eq!(
            ScheduleExecutor::from_setting(Some("parallel")),
            ScheduleExecutor::Single
        );
    }

    #[test]
    fn classify_runs_without_error_on_a_real_thread() {
        std::thread::spawn(|| {
            classify_current_thread(ThreadClass::Background);
            classify_current_thread(ThreadClass::FrameCritical);
        })
        .join()
        .unwrap();
    }
}
