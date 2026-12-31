//! Real, bounded CPU paging workload. This measures neither rendering nor display FPS.
use crate::source;
use glam::IVec3;
use peach_client::Result;
use peach_voxel::{RuntimeConfig, VoxelRuntime};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const RESIDENT: usize = 9;
const PENDING: usize = 16;
const DELIVERY: usize = 2;
pub const DEFAULT_CHUNKS: usize = 4096;
pub const MAX_CHUNKS: usize = 262_144;

#[derive(Default)]
struct Evidence {
    resident_peak: usize,
    command_peak: usize,
    mesh_queue_peak: usize,
    delivery_peak: usize,
    delivered_meshes: usize,
    delivered_faces: usize,
    mesh_bytes_peak: usize,
    discarded_meshes: u64,
    loaded_chunks: u64,
    unloaded_chunks: u64,
    waits_ms: Vec<f64>,
}

impl Evidence {
    fn settle(&mut self, runtime: &mut VoxelRuntime, requests: &[u64]) -> Result<()> {
        let start = Instant::now();
        let mut completed = BTreeSet::new();
        loop {
            let batch = runtime.poll();
            if let Some(error) = batch.errors.first() {
                return Err(format!("world workload: {}", error.message).into());
            }
            let stats = batch.stats;
            self.resident_peak = self.resident_peak.max(stats.resident_peak);
            self.command_peak = self.command_peak.max(stats.pending_commands_peak);
            self.mesh_queue_peak = self.mesh_queue_peak.max(stats.pending_meshes_peak);
            self.delivery_peak = self.delivery_peak.max(batch.meshes.len());
            self.discarded_meshes = self.discarded_meshes.max(stats.discarded_meshes);
            self.loaded_chunks = self.loaded_chunks.max(stats.loaded_chunks);
            self.unloaded_chunks = self.unloaded_chunks.max(stats.unloaded_chunks);
            if stats.resident_peak > RESIDENT
                || stats.pending_commands_peak > PENDING
                || stats.pending_meshes_peak > RESIDENT
                || batch.meshes.len() > DELIVERY
            {
                return Err(
                    "world workload exceeded configured residency or delivery budget".into(),
                );
            }
            let mut mesh_bytes = 0;
            for mesh in batch.meshes {
                self.delivered_meshes += 1;
                self.delivered_faces += mesh.faces.len();
                mesh_bytes += mesh.faces.len() * std::mem::size_of::<peach_voxel::Face>();
            }
            self.mesh_bytes_peak = self.mesh_bytes_peak.max(mesh_bytes);
            for done in batch.completed {
                completed.insert(done.request());
            }
            if stats.idle && requests.iter().all(|id| completed.contains(id)) {
                self.waits_ms.push(start.elapsed().as_secs_f64() * 1000.);
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(90) {
                return Err("world workload timed out waiting for background paging".into());
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

fn windows(chunks: usize) -> Vec<Vec<IVec3>> {
    let mut windows = Vec::new();
    for first in (0..chunks).step_by(RESIDENT) {
        let group = first / RESIDENT;
        let mut keys = Vec::new();
        for local in 0..RESIDENT.min(chunks - first) {
            keys.push(IVec3::new(
                (group % 16 * 3 + local % 3) as i32 - 24,
                (group / 256) as i32 - 1,
                (group / 16 % 16 * 3 + local / 3) as i32 - 24,
            ));
        }
        windows.push(keys);
    }
    windows
}

fn verify(runtime: &VoxelRuntime, keys: &[IVec3], edited: bool) -> Result<()> {
    for &key in keys {
        let cell = key * 16;
        if runtime.get(cell) != Some(if edited { 2 } else { 1 })
            || runtime.get(cell + IVec3::ONE) != Some(1)
        {
            return Err(format!("world workload lost page or edit at {key:?}").into());
        }
        let mut count = 0;
        for (point, block) in runtime.cells_in_chunk(key) {
            if block != if edited && point == cell { 2 } else { 1 } {
                return Err(format!("world workload has incorrect block at {point:?}").into());
            }
            count += 1;
        }
        if count != 4096 {
            return Err(format!("world workload has incomplete chunk at {key:?}").into());
        }
    }
    Ok(())
}

fn open(root: &Path, generated: &Arc<AtomicU64>) -> Result<VoxelRuntime> {
    let generated = Arc::clone(generated);
    Ok(VoxelRuntime::open(
        root,
        RuntimeConfig {
            max_resident: RESIDENT,
            max_pending: PENDING,
            max_meshes_per_poll: DELIVERY,
        },
        move |_| {
            generated.fetch_add(1, Ordering::Relaxed);
            1
        },
    )?)
}

/// Requires a new directory, so existing worlds can never be altered by a benchmark.
pub fn run(root: &Path, chunks: usize) -> Result<Value> {
    if !(1..=MAX_CHUNKS).contains(&chunks) {
        return Err(format!("world workload chunks must be within 1..={MAX_CHUNKS}").into());
    }
    fs::create_dir(root)?;
    let start = Instant::now();
    let generated = Arc::new(AtomicU64::new(0));
    let route = windows(chunks);
    let mut evidence = Evidence::default();
    let mut runtime = open(root, &generated)?;
    for keys in &route {
        runtime.set_interest(keys.iter().copied())?;
        evidence.settle(&mut runtime, &[])?;
        verify(&runtime, keys, false)?;
        let requests: Vec<_> = keys
            .iter()
            .map(|key| runtime.try_edit(*key * 16, 2))
            .collect::<std::io::Result<_>>()?;
        evidence.settle(&mut runtime, &requests)?;
        verify(&runtime, keys, true)?;
    }
    let generation_ms = start.elapsed().as_secs_f64() * 1000.;
    let revisit_start = Instant::now();
    for keys in route.iter().rev() {
        runtime.set_interest(keys.iter().copied())?;
        evidence.settle(&mut runtime, &[])?;
        verify(&runtime, keys, true)?;
    }
    let revisit_ms = revisit_start.elapsed().as_secs_f64() * 1000.;
    // Replacing interest repeatedly must coalesce, rather than queue all old windows.
    for keys in route.iter().cycle().take(144) {
        runtime.set_interest(keys.iter().copied())?;
    }
    evidence.settle(&mut runtime, &[])?;
    let flush = runtime.flush()?;
    evidence.settle(&mut runtime, &[flush])?;
    let shutdown = runtime.shutdown()?;
    evidence.settle(&mut runtime, &[shutdown])?;
    drop(runtime);
    let first_loaded = evidence.loaded_chunks;
    let first_unloaded = evidence.unloaded_chunks;
    let first_discarded = evidence.discarded_meshes;
    evidence.loaded_chunks = 0;
    evidence.unloaded_chunks = 0;
    evidence.discarded_meshes = 0;
    let reopen_start = Instant::now();
    let mut runtime = open(root, &generated)?;
    for keys in &route {
        runtime.set_interest(keys.iter().copied())?;
        evidence.settle(&mut runtime, &[])?;
        verify(&runtime, keys, true)?;
    }
    let shutdown = runtime.shutdown()?;
    evidence.settle(&mut runtime, &[shutdown])?;
    drop(runtime);
    let reopen_ms = reopen_start.elapsed().as_secs_f64() * 1000.;
    let mut disk_bytes = 0_u64;
    let mut disk_pages = 0;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "pvx") {
            disk_pages += 1;
            disk_bytes += entry.metadata()?.len();
        }
    }
    let generated_blocks = generated.load(Ordering::Relaxed);
    if generated_blocks != chunks as u64 * 4096 || disk_pages != chunks {
        return Err(
            "world workload did not persist every chunk, or regenerated a saved page".into(),
        );
    }
    evidence.waits_ms.sort_by(f64::total_cmp);
    let p95 =
        evidence.waits_ms[(evidence.waits_ms.len() * 95 / 100).min(evidence.waits_ms.len() - 1)];
    Ok(json!({
        "schema":"peach.world-benchmark/1","status":"passed","commit":source(),
        "mode":"background-paging-and-cpu-meshing","display_fps_measured":false,
        "unique_generated_chunks":chunks,"unique_generated_blocks":generated_blocks,
        "edited_chunks":chunks,"revisited_chunks":chunks,"reopened_chunks_verified":chunks,
        "all_cells_verified":true,"saved_pages_regenerated":false,
        "negative_coordinates_verified":true,"interest_replacements":144,
        "resident_limit":RESIDENT,"resident_peak":evidence.resident_peak,
        "peak_scope":"worker and submission high-water counters, including between polls",
        "pending_command_limit":PENDING,"pending_command_peak":evidence.command_peak,
        "pending_mesh_limit":RESIDENT,"pending_mesh_peak":evidence.mesh_queue_peak,"mesh_delivery_limit":DELIVERY,
        "mesh_delivery_peak":evidence.delivery_peak,"delivered_meshes":evidence.delivered_meshes,
        "delivered_faces":evidence.delivered_faces,"discarded_meshes":first_discarded+evidence.discarded_meshes,
        "loaded_chunks":first_loaded+evidence.loaded_chunks,
        "unloaded_chunks":first_unloaded+evidence.unloaded_chunks,
        "resident_cell_bytes_upper_bound":RESIDENT*4096*2,
        "mesh_delivery_face_bytes_peak":evidence.mesh_bytes_peak,
        "memory_scope":"cell-buffer and delivered-face bytes only; excludes allocator, queues, snapshots and GPU",
        "disk_pages":disk_pages,"disk_bytes":disk_bytes,"generation_edit_ms":generation_ms,
        "revisit_ms":revisit_ms,"reopen_verify_ms":reopen_ms,
        "settle_ms_p95":p95,"total_ms":start.elapsed().as_secs_f64()*1000.
    }))
}
