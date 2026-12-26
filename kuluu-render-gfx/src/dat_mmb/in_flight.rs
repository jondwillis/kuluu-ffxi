//! The model DAT work that runs off the main thread.
//!
//! A zone keeps hundreds of models and all their textures in one file. Each model gets its own
//! task, and the tasks of one file share one read of it. The textures are decoded once, in a task
//! of their own.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use ffxi_dat::DatRoot;
use kuluu_render_core::dat_root::resolve_actor_root;

use super::{file_textures, parse_mmb, read_dat, LoadedMmb, NamedTexture};

/// A file's bytes, read by the first task that wants them.
#[derive(Default)]
struct SharedFile(OnceLock<Result<Vec<u8>, String>>);

impl SharedFile {
    fn bytes(&self, read: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<&[u8], String> {
        self.0.get_or_init(read).as_deref().map_err(String::clone)
    }
}

/// The running model and texture tasks, and the files they read.
#[derive(Resource, Default)]
pub struct MmbLoadInFlight {
    models: HashMap<(u32, usize), Task<Option<LoadedMmb>>>,
    textures: HashMap<u32, Task<Vec<NamedTexture>>>,
    files: HashMap<u32, Arc<SharedFile>>,
}

impl MmbLoadInFlight {
    /// Drops every running task and its file.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Starts the parse of one model unless it runs, or `limit` models already do.
    pub(super) fn request_model(
        &mut self,
        root: &Option<Arc<DatRoot>>,
        (file_id, chunk_idx): (u32, usize),
        limit: usize,
    ) {
        if self.models.len() >= limit || self.models.contains_key(&(file_id, chunk_idx)) {
            return;
        }
        let task = self.spawn(root, file_id, move |bytes| {
            parse_mmb(bytes?, chunk_idx).ok()
        });
        self.models.insert((file_id, chunk_idx), task);
    }

    /// Starts the decode of a file's textures unless it runs. An unreadable file gives none, so
    /// its models still leave the queue.
    pub(super) fn request_textures(&mut self, root: &Option<Arc<DatRoot>>, file_id: u32) {
        if self.textures.contains_key(&file_id) {
            return;
        }
        let task = self.spawn(root, file_id, |bytes| {
            bytes.map(file_textures).unwrap_or_default()
        });
        self.textures.insert(file_id, task);
    }

    fn spawn<T: Send + 'static>(
        &mut self,
        root: &Option<Arc<DatRoot>>,
        file_id: u32,
        work: impl FnOnce(Option<&[u8]>) -> T + Send + 'static,
    ) -> Task<T> {
        let file = self.files.entry(file_id).or_default().clone();
        let root = root.clone();
        AsyncComputeTaskPool::get().spawn(async move {
            let bytes = file.bytes(|| {
                let root = resolve_actor_root(root)?;
                read_dat(&root, file_id).inspect_err(|e| warn!("models of file {file_id}: {e}"))
            });
            work(bytes.ok())
        })
    }

    /// The models whose parse finished since the last call. `None` is a model that cannot load.
    pub(super) fn take_models(&mut self) -> Vec<((u32, usize), Option<LoadedMmb>)> {
        take_finished(&mut self.models)
    }

    /// The files whose textures finished since the last call.
    pub(super) fn take_textures(&mut self) -> Vec<(u32, Vec<NamedTexture>)> {
        take_finished(&mut self.textures)
    }

    /// Frees each file that no running task reads.
    pub(super) fn release_idle_files(&mut self) {
        self.files.retain(|_, file| Arc::strong_count(file) > 1);
    }
}

fn take_finished<K: Copy + Eq + std::hash::Hash, T>(
    tasks: &mut HashMap<K, Task<T>>,
) -> Vec<(K, T)> {
    let mut finished = Vec::new();
    tasks.retain(
        |key, task| match future::block_on(future::poll_once(task)) {
            Some(result) => {
                finished.push((*key, result));
                false
            }
            None => true,
        },
    );
    finished
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_once_for_all_its_tasks() {
        let file = SharedFile::default();
        let mut reads = 0;
        for _ in 0..3 {
            let bytes = file.bytes(|| {
                reads += 1;
                Ok(vec![1, 2, 3])
            });
            assert_eq!(bytes, Ok(&[1, 2, 3][..]));
        }
        assert_eq!(reads, 1);
    }

    #[test]
    fn a_file_stays_in_memory_only_while_a_task_reads_it() {
        let mut in_flight = MmbLoadInFlight::default();
        let reading = in_flight.files.entry(7).or_default().clone();
        in_flight.release_idle_files();
        assert!(in_flight.files.contains_key(&7));
        drop(reading);
        in_flight.release_idle_files();
        assert!(in_flight.files.is_empty());
    }

    #[test]
    fn an_unreadable_file_still_finishes_its_model_and_its_textures() {
        AsyncComputeTaskPool::get_or_init(Default::default);
        let mut in_flight = MmbLoadInFlight::default();
        in_flight.request_model(&None, (7, 0), 1);
        in_flight.request_model(&None, (7, 1), 1);
        in_flight.request_textures(&None, 7);
        assert_eq!(in_flight.models.len(), 1, "the limit holds");
        let (mut models, mut textures) = (Vec::new(), Vec::new());
        while models.is_empty() || textures.is_empty() {
            models.extend(in_flight.take_models());
            textures.extend(in_flight.take_textures());
            std::thread::yield_now();
        }
        assert!(matches!(models[..], [((7, 0), None)]));
        assert!(matches!(&textures[..], [(7, none)] if none.is_empty()));
    }
}
