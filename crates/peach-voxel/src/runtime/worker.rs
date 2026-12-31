use super::{Command, Interest, Notice, RuntimeCompletion, RuntimeError, Shared, Update};
use crate::{
    VoxelStream,
    mesh::{NEIGHBORS, affected_chunks},
};
use glam::IVec3;
use std::{collections::BTreeSet, io, path::PathBuf, sync::Arc};

fn error(shared: &Shared, request: Option<u64>, key: Option<IVec3>, failure: io::Error) {
    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
    if request.is_none() {
        // Keep the latest background fault. Request-specific results remain
        // lossless and are bounded by the outstanding command budget.
        state
            .notices
            .retain(|notice| !matches!(notice, Notice::Error(error) if error.request.is_none()));
    }
    state.notices.push_back(Notice::Error(RuntimeError {
        request,
        key,
        kind: failure.kind(),
        message: failure.to_string(),
    }));
    state.stats.idle = false;
}

fn invalidate(dirty: &mut BTreeSet<[i32; 3]>, resident: &BTreeSet<[i32; 3]>, key: IVec3) {
    for offset in std::iter::once(IVec3::ZERO).chain(NEIGHBORS) {
        let key = (key + offset).to_array();
        if resident.contains(&key) {
            dirty.insert(key);
        }
    }
}

pub(super) fn run(root: PathBuf, mut generate: impl FnMut(IVec3) -> u16, shared: Arc<Shared>) {
    let mut stream = match VoxelStream::open(root) {
        Ok(stream) => stream,
        Err(failure) => {
            shared
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .stats
                .stopped = true;
            error(&shared, None, None, failure);
            return;
        }
    };
    let mut resident = BTreeSet::new();
    let mut dirty = BTreeSet::new();
    let mut interest = Interest::default();
    let mut applied = 0;
    let mut blocked_at = None;
    loop {
        let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.abandoned {
            drop(state);
            let _ = stream.flush();
            return;
        }
        if let Some(command) = state.commands.pop_front() {
            drop(state);
            applied = command.request();
            blocked_at = None;
            match command {
                Command::Edit {
                    request,
                    cell,
                    block,
                } => match stream.set(cell, block) {
                    Ok(()) => {
                        dirty.extend(
                            affected_chunks(cell)
                                .map(|key| key.to_array())
                                .filter(|key| resident.contains(key)),
                        );
                        shared
                            .state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .notices
                            .push_back(Notice::Complete(RuntimeCompletion::Edited {
                                request,
                                cell,
                                block,
                            }));
                    }
                    Err(failure) => error(
                        &shared,
                        Some(request),
                        Some(IVec3::from_array(crate::address(cell).0)),
                        failure,
                    ),
                },
                Command::Flush { request, shutdown } => {
                    match stream.flush() {
                        Ok(()) => {
                            if shutdown {
                                // Release the directory writer lock before publishing
                                // completion so an immediate reopen cannot race it.
                                drop(stream);
                                let mut state =
                                    shared.state.lock().unwrap_or_else(|e| e.into_inner());
                                state.notices.push_back(Notice::Complete(
                                    RuntimeCompletion::Shutdown { request },
                                ));
                                state.stats.stopped = true;
                                state.stats.idle = true;
                                return;
                            }
                            let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                            state
                                .notices
                                .push_back(Notice::Complete(RuntimeCompletion::Flushed {
                                    request,
                                }));
                        }
                        Err(failure) => {
                            let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                            if shutdown {
                                state.closing = false;
                            }
                            blocked_at = Some(state.wake);
                            drop(state);
                            error(&shared, Some(request), None, failure);
                        }
                    }
                }
            }
            continue;
        }
        if blocked_at == Some(state.wake) {
            drop(shared.ready.wait(state).unwrap_or_else(|e| e.into_inner()));
            continue;
        }
        if interest.epoch != state.interest.epoch {
            interest = state.interest.clone();
            state.interest.refresh.clear();
            dirty.retain(|key| interest.keys.contains(key));
            dirty.extend(interest.refresh.intersection(&resident).copied());
            state.stats.idle = false;
        }
        if let Some(&key) = resident.difference(&interest.keys).next() {
            let wake = state.wake;
            drop(state);
            match stream.unload(IVec3::from_array(key)) {
                Ok(()) => {
                    resident.remove(&key);
                    dirty.remove(&key);
                    invalidate(&mut dirty, &resident, IVec3::from_array(key));
                    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.stats.unloaded_chunks += 1;
                    state.stats.resident_chunks = resident.len();
                    state.stats.resident_peak = state.stats.resident_peak.max(resident.len());
                }
                Err(failure) => {
                    error(&shared, None, Some(IVec3::from_array(key)), failure);
                    blocked_at = Some(wake);
                }
            }
            continue;
        }
        if let Some(&key) = interest.keys.difference(&resident).next() {
            let wake = state.wake;
            drop(state);
            match stream.load_with(IVec3::from_array(key), &mut generate) {
                Ok(()) => {
                    resident.insert(key);
                    invalidate(&mut dirty, &resident, IVec3::from_array(key));
                    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.stats.loaded_chunks += 1;
                    state.stats.resident_chunks = resident.len();
                    state.stats.resident_peak = state.stats.resident_peak.max(resident.len());
                }
                Err(failure) => {
                    error(&shared, None, Some(IVec3::from_array(key)), failure);
                    blocked_at = Some(wake);
                }
            }
            continue;
        }
        if let Some(key) = dirty.pop_first() {
            drop(state);
            if let Some(job) = stream.mesh_job(IVec3::from_array(key)) {
                let mesh = job.build();
                let current = stream.mesh_is_current(&mesh);
                let chunk = stream.snapshot_chunk(mesh.key);
                let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                state.stats.built_meshes += 1;
                if current
                    && state.interest.epoch == interest.epoch
                    && state.interest.keys.contains(&key)
                    && applied >= state.interest.required[&key]
                {
                    if state
                        .updates
                        .insert(
                            key,
                            Update {
                                epoch: interest.epoch,
                                applied,
                                chunk,
                                mesh,
                            },
                        )
                        .is_some()
                    {
                        state.stats.discarded_meshes += 1;
                    }
                    state.stats.pending_meshes_peak =
                        state.stats.pending_meshes_peak.max(state.updates.len());
                } else {
                    state.stats.discarded_meshes += 1;
                    // A newer interest set may still need this cancelled
                    // in-flight result, even when its old snapshot was visible.
                    if state.interest.keys.contains(&key) {
                        dirty.insert(key);
                    }
                }
            }
            continue;
        }
        state.stats.idle = true;
        drop(shared.ready.wait(state).unwrap_or_else(|e| e.into_inner()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_background_faults_preserve_command_results_without_growing_the_queue() {
        let shared = Shared::default();
        error(&shared, Some(7), None, io::Error::other("save failed"));
        for index in 0..1024 {
            error(
                &shared,
                None,
                Some(IVec3::X * index),
                io::Error::other("load failed"),
            );
        }
        let state = shared.state.lock().unwrap();
        assert_eq!(state.notices.len(), 2);
        assert!(matches!(
            state.notices.front(),
            Some(Notice::Error(error)) if error.request == Some(7)
        ));
        assert!(matches!(
            state.notices.back(),
            Some(Notice::Error(error)) if error.key == Some(IVec3::X * 1023)
        ));
    }
}
