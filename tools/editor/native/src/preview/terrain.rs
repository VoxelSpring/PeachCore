//! Bounded background meshing for finite authoring documents.
use crate::scene::PALETTE;
use glam::IVec3;
use peach_client::Mesh;
use peach_voxel::{MeshJob, VoxelWorld};
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::Instant,
};

pub(super) const MAX_PARTS: usize = 96;
const MAX_JOBS: usize = 2;

struct Work {
    key: [i32; 3],
    revision: u64,
    snapshot: MeshJob,
}

pub(super) struct Built {
    pub key: [i32; 3],
    pub revision: u64,
    pub mesh: Mesh,
    pub milliseconds: f64,
}

pub(super) struct TerrainJobs {
    sender: Option<SyncSender<Work>>,
    receiver: Receiver<Built>,
    worker: Option<JoinHandle<()>>,
    pending: BTreeMap<[i32; 3], u64>,
}

impl TerrainJobs {
    pub fn new() -> std::io::Result<Self> {
        let (sender, jobs) = mpsc::sync_channel::<Work>(MAX_JOBS);
        // At most MAX_JOBS outstanding requests, including completed results.
        let (results, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("peach-scene-mesh".into())
            .spawn(move || {
                while let Ok(work) = jobs.recv() {
                    let start = Instant::now();
                    let mut mesh = Mesh::default();
                    for face in work.snapshot.build().faces {
                        let (_, color, material) = PALETTE[face.block as usize - 1];
                        mesh.quad(face.corners, color, material);
                    }
                    if results
                        .send(Built {
                            key: work.key,
                            revision: work.revision,
                            mesh,
                            milliseconds: start.elapsed().as_secs_f64() * 1000.,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            receiver,
            worker: Some(worker),
            pending: BTreeMap::new(),
        })
    }

    pub fn submit(&mut self, world: &VoxelWorld, key: [i32; 3], revision: u64) -> bool {
        if self.pending.len() >= MAX_JOBS || self.pending.contains_key(&key) {
            return false;
        }
        let work = Work {
            key,
            revision,
            snapshot: world.mesh_job(IVec3::from_array(key)),
        };
        if self
            .sender
            .as_ref()
            .is_some_and(|sender| sender.try_send(work).is_ok())
        {
            self.pending.insert(key, revision);
            true
        } else {
            false
        }
    }

    pub fn poll(&mut self) -> Option<Built> {
        match self.receiver.try_recv() {
            Ok(result) => {
                self.pending.remove(&result.key);
                Some(result)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => panic!("scene mesh worker stopped unexpectedly"),
        }
    }
}

impl Drop for TerrainJobs {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
