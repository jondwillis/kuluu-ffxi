use super::TaskPool;
use bevy_platform::sync::OnceLock;
use core::ops::Deref;

macro_rules! taskpool {
    ($(#[$attr:meta])* ($static:ident, $type:ident, $scoped:path)) => {
        static $static: OnceLock<$type> = OnceLock::new();

        $(#[$attr])*
        #[derive(Debug)]
        pub struct $type(TaskPool);

        impl $type {
            #[doc = concat!(" Gets the global [`", stringify!($type), "`] instance, or initializes it with `f`.")]
            pub fn get_or_init(f: impl FnOnce() -> TaskPool) -> &'static Self {
                if let Some(pool) = $scoped() {
                    return pool;
                }
                $static.get_or_init(|| Self(f()))
            }

            #[doc = concat!(" Attempts to get the global [`", stringify!($type), "`] instance, \
                or returns `None` if it is not initialized.")]
            pub fn try_get() -> Option<&'static Self> {
                $scoped().or_else(|| $static.get())
            }

            #[doc = concat!(" Gets the global [`", stringify!($type), "`] instance.")]
            #[doc = ""]
            #[doc = " # Panics"]
            #[doc = " Panics if the global instance has not been initialized yet."]
            pub fn get() -> &'static Self {
                Self::try_get().expect(
                    concat!(
                        "The ",
                        stringify!($type),
                        " has not been initialized yet. Please call ",
                        stringify!($type),
                        "::get_or_init beforehand."
                    )
                )
            }
        }

        impl Deref for $type {
            type Target = TaskPool;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    };
}

// KULUU PATCH: a thread can use its own compute pool.
//
// A thread that waits on a scope runs any task queued on that pool. With pipelined
// rendering the main thread then runs whole render systems while it waits for a short
// query of its own, and the main world waits for the render world.
#[cfg(all(not(target_arch = "wasm32"), feature = "multi_threaded"))]
mod thread_pool {
    use super::ComputeTaskPool;
    use core::cell::Cell;

    std::thread_local! {
        static CURRENT: Cell<Option<&'static ComputeTaskPool>> = const { Cell::new(None) };
    }

    pub(super) fn current() -> Option<&'static ComputeTaskPool> {
        CURRENT.get()
    }

    impl ComputeTaskPool {
        /// Wraps `pool` for [`Self::set_for_thread`]. The global pool stays as it is.
        pub fn separate(pool: crate::TaskPool) -> &'static Self {
            std::boxed::Box::leak(std::boxed::Box::new(Self(pool)))
        }

        /// Makes the getters return `pool` on this thread, or the global pool for `None`.
        pub fn set_for_thread(pool: Option<&'static Self>) {
            CURRENT.set(pool);
        }
    }
}

#[cfg(not(all(not(target_arch = "wasm32"), feature = "multi_threaded")))]
mod thread_pool {
    pub(super) fn current() -> Option<&'static super::ComputeTaskPool> {
        None
    }
}

fn no_thread_pool<T>() -> Option<&'static T> {
    None
}

taskpool! {
    /// A newtype for a task pool for CPU-intensive work that must be completed to
    /// deliver the next frame
    ///
    /// See [`TaskPool`] documentation for details on Bevy tasks.
    /// [`AsyncComputeTaskPool`] should be preferred if the work does not have to be
    /// completed before the next frame.
    (COMPUTE_TASK_POOL, ComputeTaskPool, thread_pool::current)
}

taskpool! {
    /// A newtype for a task pool for CPU-intensive work that may span across multiple frames
    ///
    /// See [`TaskPool`] documentation for details on Bevy tasks.
    /// Use [`ComputeTaskPool`] if the work must be complete before advancing to the next frame.
    (ASYNC_COMPUTE_TASK_POOL, AsyncComputeTaskPool, no_thread_pool)
}

taskpool! {
    /// A newtype for a task pool for IO-intensive work (i.e. tasks that spend very little time in a
    /// "woken" state)
    ///
    /// See [`TaskPool`] documentation for details on Bevy tasks.
    (IO_TASK_POOL, IoTaskPool, no_thread_pool)
}

crate::cfg::web! {
    if {} else {
        /// A function used by `bevy_app` to tick the global tasks pools on the main thread.
        /// This will run a maximum of 100 local tasks per executor per call to this function.
        ///
        /// # Warning
        ///
        /// This function *must* be called on the main thread, or the task pools will not be updated appropriately.
        pub fn tick_global_task_pools_on_main_thread() {
            COMPUTE_TASK_POOL
                .get()
                .unwrap()
                .with_local_executor(|compute_local_executor| {
                    ASYNC_COMPUTE_TASK_POOL
                        .get()
                        .unwrap()
                        .with_local_executor(|async_local_executor| {
                            IO_TASK_POOL
                                .get()
                                .unwrap()
                                .with_local_executor(|io_local_executor| {
                                    for _ in 0..100 {
                                        compute_local_executor.try_tick();
                                        async_local_executor.try_tick();
                                        io_local_executor.try_tick();
                                    }
                                });
                        });
                });
        }
    }
}
