use glam::IVec3;
use peach_voxel::{ChunkMesh, RuntimeConfig, RuntimeError, VoxelRuntime};
use std::{
    collections::BTreeSet,
    fs, io,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("peach-runtime-{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn config() -> RuntimeConfig {
    RuntimeConfig {
        max_resident: 2,
        max_pending: 4,
        max_meshes_per_poll: 1,
    }
}

fn window(left: i32) -> Vec<IVec3> {
    (0..5)
        .flat_map(|z| (left..left + 5).map(move |x| IVec3::new(x, 0, z)))
        .collect()
}

#[test]
fn sliding_interest_reuses_interior_meshes_and_preserves_edits_during_churn() -> io::Result<()> {
    let root = Scratch::new();
    let mut runtime = VoxelRuntime::open(
        &root.0,
        RuntimeConfig {
            max_resident: 25,
            ..config()
        },
        |_| 1,
    )?;
    runtime.set_interest(window(0))?;
    settle(&mut runtime, &[]);
    let before = runtime.stats().built_meshes;
    runtime.set_interest(window(1))?;
    let meshes = settle(&mut runtime, &[]);
    let rebuilt = runtime.stats().built_meshes - before;
    assert_eq!(rebuilt, 15);
    assert_eq!(meshes.len(), 15);
    assert!(!meshes.iter().any(|mesh| mesh.key == IVec3::new(2, 0, 2)));
    assert_eq!(runtime.get(IVec3::ZERO), None);
    let cell = IVec3::new(33, 1, 33);
    let before = runtime.stats().built_meshes;
    let edit = runtime.try_edit(cell, 5)?;
    settle(&mut runtime, &[edit]);
    assert_eq!(runtime.stats().built_meshes - before, 1);
    let before = runtime.stats().built_meshes;
    let boundary = runtime.try_edit(IVec3::new(32, 1, 33), 6)?;
    settle(&mut runtime, &[boundary]);
    assert_eq!(runtime.stats().built_meshes - before, 2);
    for value in 2..34 {
        let edit = runtime.try_edit(cell, value)?;
        for left in [0, 1, 0, 1] {
            runtime.set_interest(window(left))?;
        }
        settle(&mut runtime, &[edit]);
        assert_eq!(runtime.get(cell), Some(value));
    }
    close(&mut runtime);
    if let Some(directory) = std::env::var_os("PEACH_PERFORMANCE_DIR") {
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory)?;
        let commit = std::env::var("GITHUB_SHA").unwrap_or_else(|_| "unversioned".into());
        fs::write(
            directory.join("voxel-streaming.json"),
            format!(
                "{{\"schema\":\"peach.voxel-streaming/1\",\"commit\":\"{commit}\",\"window_chunks\":25,\"rebuilt_chunks\":{rebuilt},\"reused_chunks\":10,\"interior_edit_rebuilds\":1,\"boundary_edit_rebuilds\":2,\"churn_edits_verified\":32}}\n"
            ),
        )?;
    }
    Ok(())
}

fn settle(runtime: &mut VoxelRuntime, requests: &[u64]) -> Vec<ChunkMesh> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut completed = BTreeSet::new();
    let mut meshes = Vec::new();
    loop {
        let batch = runtime.poll();
        assert!(batch.errors.is_empty(), "{:?}", batch.errors);
        assert!(batch.meshes.len() <= 1);
        completed.extend(batch.completed.iter().map(|done| done.request()));
        meshes.extend(batch.meshes);
        if batch.stats.idle && requests.iter().all(|id| completed.contains(id)) {
            return meshes;
        }
        assert!(
            Instant::now() < deadline,
            "runtime did not settle: {:?}",
            batch.stats
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn failure(runtime: &mut VoxelRuntime) -> RuntimeError {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(error) = runtime.poll().errors.into_iter().next() {
            return error;
        }
        assert!(Instant::now() < deadline, "missing runtime failure");
        thread::sleep(Duration::from_millis(1));
    }
}

fn close(runtime: &mut VoxelRuntime) {
    let request = runtime.shutdown().unwrap();
    settle(runtime, &[request]);
    assert!(runtime.is_stopped());
}

#[test]
fn bounds_commands_residency_and_delivery_without_a_world_block_cap() -> io::Result<()> {
    let root = Scratch::new();
    let cfg = RuntimeConfig {
        max_pending: 1,
        ..config()
    };
    let mut runtime = VoxelRuntime::open(&root.0, cfg, |_| 0)?;
    assert_eq!(runtime.get(IVec3::ZERO), None);
    runtime.set_interest([IVec3::ZERO, IVec3::ZERO, IVec3::X])?;
    assert!(
        runtime
            .set_interest([IVec3::ZERO, IVec3::X, IVec3::Y])
            .is_err()
    );
    settle(&mut runtime, &[]);
    assert_eq!(runtime.get(IVec3::ZERO), Some(0));
    assert_eq!(runtime.resident_keys().count(), 2);
    let edit = runtime.try_edit(IVec3::ZERO, 7)?;
    assert!(!runtime.stats().idle);
    assert_eq!(
        runtime.flush().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    settle(&mut runtime, &[edit]);
    assert_eq!(runtime.get(IVec3::ZERO), Some(7));
    // Widely separated coordinates allocate only the requested pages.
    let min = IVec3::splat(i32::MIN.div_euclid(16));
    let max = IVec3::splat(i32::MAX.div_euclid(16));
    for key in [min, max, min, max] {
        runtime.set_interest([key])?;
        assert!(!runtime.stats().idle);
    }
    settle(&mut runtime, &[]);
    assert_eq!(runtime.get(IVec3::splat(i32::MAX)), Some(0));
    assert_eq!(runtime.get(IVec3::ZERO), None);
    assert_eq!(
        runtime.try_edit(IVec3::ZERO, 1).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(runtime.stats().resident_peak <= 2);
    assert_eq!(runtime.stats().pending_commands_peak, 1);
    assert!(runtime.stats().pending_meshes_peak <= 2);
    close(&mut runtime);
    // Shutdown confirmation releases the writer lock before this immediate open.
    let mut reopened = VoxelRuntime::open(&root.0, config(), |_| panic!("saved page regenerated"))?;
    reopened.set_interest([IVec3::ZERO])?;
    settle(&mut reopened, &[]);
    assert_eq!(reopened.get(IVec3::ZERO), Some(7));
    close(&mut reopened);
    Ok(())
}

#[test]
fn boundary_edits_reject_old_meshes_and_update_neighbor_snapshots() -> io::Result<()> {
    let root = Scratch::new();
    let mut runtime = VoxelRuntime::open(&root.0, config(), |cell| {
        u16::from(cell.y == 0 && cell.z == 0 && (15..=16).contains(&cell.x))
    })?;
    runtime.set_interest([IVec3::ZERO, IVec3::X])?;
    let meshes = settle(&mut runtime, &[]);
    assert_eq!(
        meshes.iter().map(|mesh| mesh.faces.len()).sum::<usize>(),
        10
    );
    let cell = IVec3::new(15, 0, 0);
    let requests = [
        runtime.try_edit(cell, 0)?,
        runtime.try_edit(cell, 2)?,
        runtime.try_edit(cell, 0)?,
    ];
    let meshes = settle(&mut runtime, &requests);
    assert_eq!(runtime.get(cell), Some(0));
    assert_eq!(runtime.get(cell + IVec3::X), Some(1));
    assert!(
        meshes
            .iter()
            .filter(|mesh| mesh.key == IVec3::ZERO)
            .all(|mesh| mesh.faces.is_empty())
    );
    assert_eq!(
        meshes
            .iter()
            .rev()
            .find(|mesh| mesh.key == IVec3::X)
            .unwrap()
            .faces
            .len(),
        6
    );
    close(&mut runtime);
    Ok(())
}

#[test]
fn load_failure_can_be_retried_and_excavated_air_survives_reopen() -> io::Result<()> {
    let root = Scratch::new();
    let page = root.0.join("0_0_0.pvx");
    fs::write(&page, b"corrupt")?;
    let mut runtime = VoxelRuntime::open(&root.0, config(), |cell| u16::from(cell == IVec3::ZERO))?;
    runtime.set_interest([IVec3::ZERO])?;
    assert_eq!(failure(&mut runtime).key, Some(IVec3::ZERO));
    assert_eq!(runtime.get(IVec3::ZERO), None);
    fs::remove_file(&page)?;
    runtime.retry()?;
    settle(&mut runtime, &[]);
    assert_eq!(runtime.get(IVec3::ZERO), Some(1));
    let request = runtime.try_edit(IVec3::ZERO, 0)?;
    settle(&mut runtime, &[request]);
    assert_eq!(runtime.get(IVec3::ZERO), Some(0));
    close(&mut runtime);
    let mut reopened = VoxelRuntime::open(&root.0, config(), |_| panic!("air page regenerated"))?;
    reopened.set_interest([IVec3::ZERO])?;
    settle(&mut reopened, &[]);
    assert_eq!(reopened.get(IVec3::ZERO), Some(0));
    assert_eq!(reopened.cells_in_chunk(IVec3::ZERO).count(), 0);
    close(&mut reopened);
    Ok(())
}

#[test]
fn failed_shutdown_retains_edits_and_allows_a_save_retry() -> io::Result<()> {
    let root = Scratch::new();
    let mut runtime = VoxelRuntime::open(&root.0, config(), |_| 0)?;
    runtime.set_interest([IVec3::ZERO])?;
    settle(&mut runtime, &[]);
    let edit = runtime.try_edit(IVec3::ZERO, 9)?;
    settle(&mut runtime, &[edit]);
    let staging = root.0.join("0_0_0.pending");
    fs::create_dir(&staging)?;
    let shutdown = runtime.shutdown()?;
    assert_eq!(failure(&mut runtime).request, Some(shutdown));
    assert!(!runtime.is_stopped());
    assert_eq!(runtime.get(IVec3::ZERO), Some(9));
    fs::remove_dir(&staging)?;
    close(&mut runtime);
    let mut reopened = VoxelRuntime::open(&root.0, config(), |_| panic!("edit was lost"))?;
    reopened.set_interest([IVec3::ZERO])?;
    settle(&mut reopened, &[]);
    assert_eq!(reopened.get(IVec3::ZERO), Some(9));
    close(&mut reopened);
    Ok(())
}

#[test]
fn invalid_budgets_addresses_and_worker_failure_are_explicit() -> io::Result<()> {
    let root = Scratch::new();
    for cfg in [
        RuntimeConfig {
            max_resident: 0,
            ..config()
        },
        RuntimeConfig {
            max_pending: 0,
            ..config()
        },
        RuntimeConfig {
            max_meshes_per_poll: 3,
            ..config()
        },
    ] {
        assert!(VoxelRuntime::open(&root.0, cfg, |_| 0).is_err());
    }
    let mut runtime = VoxelRuntime::open(&root.0, config(), |_| panic!("generator failed"))?;
    assert!(runtime.set_interest([IVec3::splat(i32::MAX)]).is_err());
    runtime.set_interest([IVec3::ZERO])?;
    assert!(failure(&mut runtime).message.contains("panicked"));
    assert!(runtime.is_stopped());
    assert_eq!(runtime.get(IVec3::ZERO), None);
    assert_eq!(
        runtime.flush().unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
    let not_a_directory = root.0.join("file");
    fs::write(&not_a_directory, b"file")?;
    let mut broken = VoxelRuntime::open(not_a_directory, config(), |_| 0)?;
    failure(&mut broken);
    assert!(broken.is_stopped());
    Ok(())
}
