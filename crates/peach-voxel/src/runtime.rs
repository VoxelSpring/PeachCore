//! Bounded, nonblocking front end to a single disk and meshing worker.
use crate::{
    Chunk, ChunkMesh, VoxelHit, VoxelWorld, address, mesh::affected_chunks, storage::validate_key,
};
use glam::IVec3;
use peach_core::Ray;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    path::Path,
    sync::{Arc, Condvar, Mutex, TryLockError},
    thread::{self, JoinHandle},
};

mod worker;

#[derive(Debug, Clone, Copy)]
pub struct RuntimeConfig {
    /// Includes air pages. Each page holds at most 4096 u16 cells.
    pub max_resident: usize,
    /// Commands awaiting a completion consumed by poll. Backpressure is explicit.
    pub max_pending: usize,
    /// Limits mesh publication and snapshot copies into the calling thread.
    pub max_meshes_per_poll: usize,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            max_resident: 128,
            max_pending: 64,
            max_meshes_per_poll: 2,
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct RuntimeStats {
    pub resident_chunks: usize,
    pub resident_peak: usize,
    pub desired_chunks: usize,
    pub pending_commands: usize,
    pub pending_meshes: usize,
    pub pending_commands_peak: usize,
    pub pending_meshes_peak: usize,
    pub loaded_chunks: u64,
    pub unloaded_chunks: u64,
    pub built_meshes: u64,
    pub discarded_meshes: u64,
    pub idle: bool,
    pub stopped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeCompletion {
    Edited {
        request: u64,
        cell: IVec3,
        block: u16,
    },
    Flushed {
        request: u64,
    },
    Shutdown {
        request: u64,
    },
}

impl RuntimeCompletion {
    pub fn request(&self) -> u64 {
        match *self {
            Self::Edited { request, .. }
            | Self::Flushed { request }
            | Self::Shutdown { request } => request,
        }
    }
}

#[derive(Debug)]
pub struct RuntimeError {
    pub request: Option<u64>,
    pub key: Option<IVec3>,
    pub kind: io::ErrorKind,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct RuntimeBatch {
    pub meshes: Vec<ChunkMesh>,
    pub removed: Vec<IVec3>,
    pub completed: Vec<RuntimeCompletion>,
    pub errors: Vec<RuntimeError>,
    pub stats: RuntimeStats,
}

#[derive(Clone, Default)]
struct Interest {
    epoch: u64,
    keys: BTreeSet<[i32; 3]>,
    required: BTreeMap<[i32; 3], u64>,
    refresh: BTreeSet<[i32; 3]>,
}

#[derive(Clone, Copy)]
enum Command {
    Edit {
        request: u64,
        cell: IVec3,
        block: u16,
    },
    Flush {
        request: u64,
        shutdown: bool,
    },
}

impl Command {
    fn request(&self) -> u64 {
        match *self {
            Self::Edit { request, .. } | Self::Flush { request, .. } => request,
        }
    }
}

struct Update {
    epoch: u64,
    applied: u64,
    chunk: Option<Chunk>,
    mesh: ChunkMesh,
}

enum Notice {
    Complete(RuntimeCompletion),
    Error(RuntimeError),
}

#[derive(Default)]
struct State {
    interest: Interest,
    commands: VecDeque<Command>,
    updates: BTreeMap<[i32; 3], Update>,
    notices: VecDeque<Notice>,
    sequence: u64,
    wake: u64,
    outstanding: usize,
    closing: bool,
    abandoned: bool,
    stats: RuntimeStats,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    ready: Condvar,
}

/// Main-thread queries read only published snapshots; unknown pages stay None.
/// Disk I/O, generation, save and mesh construction run on one worker.
/// Calls never wait for disk or worker completion. Budget exhaustion returns
/// WouldBlock; poll returns the previous statistics on brief lock contention.
/// Explicit shutdown must complete before disposing the runtime. Drop requests
/// one best-effort background flush but cannot report errors or promise saving.
pub struct VoxelRuntime {
    config: RuntimeConfig,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    view: VoxelWorld,
    visible: BTreeSet<[i32; 3]>,
    desired: BTreeSet<[i32; 3]>,
    removed: Vec<IVec3>,
    stats: RuntimeStats,
}

fn busy() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "voxel runtime is busy; poll and retry",
    )
}

impl VoxelRuntime {
    /// Opening the directory is asynchronous. Poll errors before treating the
    /// runtime as ready. The generator is called only for missing disk pages.
    pub fn open(
        root: impl AsRef<Path>,
        config: RuntimeConfig,
        generate: impl FnMut(IVec3) -> u16 + Send + 'static,
    ) -> io::Result<Self> {
        if !(1..=4096).contains(&config.max_resident)
            || !(1..=65536).contains(&config.max_pending)
            || config.max_meshes_per_poll == 0
            || config.max_meshes_per_poll > config.max_resident
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid voxel runtime budgets",
            ));
        }
        let shared = Arc::new(Shared::default());
        let work = shared.clone();
        let root = root.as_ref().to_path_buf();
        let thread = thread::Builder::new()
            .name("peach-voxel".into())
            .spawn(move || {
                worker::run(root, generate, work);
            })?;
        Ok(Self {
            config,
            shared,
            thread: Some(thread),
            view: VoxelWorld::default(),
            visible: BTreeSet::new(),
            desired: BTreeSet::new(),
            removed: Vec::new(),
            stats: RuntimeStats::default(),
        })
    }

    /// Replace the entire interest set. No per-movement loading queue accumulates.
    /// Duplicate keys are ignored, invalid or over-budget sets change nothing.
    pub fn set_interest(&mut self, keys: impl IntoIterator<Item = IVec3>) -> io::Result<()> {
        let mut desired = BTreeSet::new();
        for key in keys {
            validate_key(key)?;
            desired.insert(key.to_array());
            if desired.len() > self.config.max_resident {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "interest exceeds residency budget",
                ));
            }
        }
        if desired == self.desired {
            return Ok(());
        }
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closing || state.stats.stopped {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "voxel runtime is closing",
            ));
        }
        let epoch = state
            .interest
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("interest epoch exhausted"))?;
        let required = desired
            .iter()
            .map(|&key| {
                (
                    key,
                    state
                        .interest
                        .required
                        .get(&key)
                        .copied()
                        .unwrap_or(state.sequence),
                )
            })
            .collect();
        // Preserve work whose publication is cancelled by this replacement,
        // including replacements the worker has not observed yet. Published
        // overlapping chunks otherwise remain valid until a neighbor changes.
        let mut refresh = state.interest.refresh.clone();
        refresh.extend(state.updates.keys().copied());
        refresh.extend(desired.difference(&self.visible).copied());
        refresh.retain(|key| desired.contains(key));
        state.interest = Interest {
            epoch,
            keys: desired.clone(),
            required,
            refresh,
        };
        state.stats.discarded_meshes += state.updates.len() as u64;
        state.updates.clear();
        state.stats.idle = false;
        state.wake = state.wake.wrapping_add(1);
        for key in self.visible.difference(&desired) {
            self.view.chunks.remove(key);
            self.removed.push(IVec3::from_array(*key));
        }
        self.visible.retain(|key| desired.contains(key));
        self.desired = desired;
        self.stats.idle = false;
        self.stats.desired_chunks = self.desired.len();
        self.shared.ready.notify_one();
        Ok(())
    }

    pub fn get(&self, cell: IVec3) -> Option<u16> {
        self.visible
            .contains(&address(cell).0)
            .then(|| self.view.get(cell))
    }

    pub fn cells_in_chunk(&self, key: IVec3) -> impl Iterator<Item = (IVec3, u16)> + '_ {
        self.view.cells_in_chunk(key)
    }

    pub fn resident_keys(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.visible.iter().copied().map(IVec3::from_array)
    }

    pub fn raycast(&self, ray: &Ray) -> Option<VoxelHit> {
        self.view.raycast(ray)
    }

    /// Submission is not confirmation. Wait for Edited or Error with this ticket.
    /// Queries retain the old published snapshot until a fresh mesh is delivered.
    pub fn try_edit(&mut self, cell: IVec3, block: u16) -> io::Result<u64> {
        let key = address(cell).0;
        if !self.visible.contains(&key) || !self.desired.contains(&key) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "chunk has no published resident snapshot",
            ));
        }
        self.submit(|request| Command::Edit {
            request,
            cell,
            block,
        })
    }

    pub fn flush(&mut self) -> io::Result<u64> {
        self.submit(|request| Command::Flush {
            request,
            shutdown: false,
        })
    }

    /// A failed flush reports Error and reopens submissions for a retry.
    /// A successful Shutdown confirmation means all accepted edits were saved.
    pub fn shutdown(&mut self) -> io::Result<u64> {
        self.submit(|request| Command::Flush {
            request,
            shutdown: true,
        })
    }

    /// Retry a failed load or eviction after fixing the reported I/O error.
    /// Polling alone never repeatedly retries a broken disk page.
    pub fn retry(&mut self) -> io::Result<()> {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closing || state.stats.stopped {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "voxel runtime is closing",
            ));
        }
        state.stats.idle = false;
        state.wake = state.wake.wrapping_add(1);
        self.stats.idle = false;
        self.shared.ready.notify_one();
        Ok(())
    }

    fn submit(&mut self, make: impl FnOnce(u64) -> Command) -> io::Result<u64> {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closing || state.stats.stopped {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "voxel runtime is closing",
            ));
        }
        if state.outstanding >= self.config.max_pending {
            return Err(busy());
        }
        let request = state
            .sequence
            .checked_add(1)
            .ok_or_else(|| io::Error::other("request sequence exhausted"))?;
        let command = make(request);
        if let Command::Edit { cell, .. } = command {
            for key in affected_chunks(cell) {
                let key = key.to_array();
                if let Some(required) = state.interest.required.get_mut(&key) {
                    *required = request;
                }
                if state.updates.remove(&key).is_some() {
                    state.stats.discarded_meshes += 1;
                }
            }
        }
        state.closing = matches!(command, Command::Flush { shutdown: true, .. });
        state.sequence = request;
        state.commands.push_back(command);
        state.outstanding += 1;
        state.stats.pending_commands_peak =
            state.stats.pending_commands_peak.max(state.outstanding);
        state.stats.idle = false;
        state.wake = state.wake.wrapping_add(1);
        self.stats.idle = false;
        self.stats.pending_commands = state.outstanding;
        self.shared.ready.notify_one();
        Ok(request)
    }

    pub fn is_stopped(&self) -> bool {
        self.stats.stopped
    }

    pub fn stats(&self) -> RuntimeStats {
        self.stats
    }

    pub fn poll(&mut self) -> RuntimeBatch {
        let mut batch = RuntimeBatch {
            removed: std::mem::take(&mut self.removed),
            stats: self.stats,
            ..RuntimeBatch::default()
        };
        let mut state = match self.shared.state.try_lock() {
            Ok(state) => state,
            Err(TryLockError::WouldBlock) => return batch,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
        };
        while let Some(notice) = state.notices.pop_front() {
            match notice {
                Notice::Complete(done) => {
                    state.outstanding = state.outstanding.saturating_sub(1);
                    batch.completed.push(done);
                }
                Notice::Error(error) => {
                    if error.request.is_some() {
                        state.outstanding = state.outstanding.saturating_sub(1);
                    }
                    batch.errors.push(error);
                }
            }
        }
        while batch.meshes.len() < self.config.max_meshes_per_poll {
            let Some((key, update)) = state.updates.pop_first() else {
                break;
            };
            if update.epoch != state.interest.epoch
                || !state.interest.keys.contains(&key)
                || update.applied < state.interest.required[&key]
            {
                state.stats.discarded_meshes += 1;
                continue;
            }
            self.visible.insert(key);
            if let Some(chunk) = update.chunk {
                self.view.chunks.insert(key, chunk);
            } else {
                self.view.chunks.remove(&key);
            }
            batch.meshes.push(update.mesh);
        }
        self.stats = state.stats;
        self.stats.desired_chunks = state.interest.keys.len();
        self.stats.pending_commands = state.outstanding;
        self.stats.pending_meshes = state.updates.len();
        self.stats.idle &= state.outstanding == 0 && state.updates.is_empty();
        batch.stats = self.stats;
        self.shared.ready.notify_one();
        drop(state);
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            self.stats.stopped = true;
            self.stats.idle = false;
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.stats.stopped = true;
            state.stats.idle = false;
            state.closing = true;
            batch.stats = self.stats;
            batch.errors.push(RuntimeError {
                request: None,
                key: None,
                kind: io::ErrorKind::Other,
                message: "voxel worker panicked; saving was not confirmed".into(),
            });
        }
        batch
    }
}

impl Drop for VoxelRuntime {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        state.abandoned = true;
        self.shared.ready.notify_one();
        // Detach: dropping a runtime must not stall a frame on filesystem I/O.
    }
}
