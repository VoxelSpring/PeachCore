use glam::{IVec3, Vec3};
use peach_voxel::{VoxelStream, VoxelWorld};
use std::{fs, io, path::PathBuf};

fn scratch(name: &str) -> io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("peach-voxel-{name}-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir)?;
    Ok(dir)
}

#[test]
fn snapshots_preserve_edits_and_reject_truncation_and_damage() -> io::Result<()> {
    let mut world = VoxelWorld::default();
    let empty = world.to_bytes();
    assert_eq!(VoxelWorld::from_bytes(&empty)?.chunk_count(), 0);
    let mut edit = world.begin_edit();
    edit.set(IVec3::splat(i32::MIN), u16::MAX);
    edit.set(IVec3::splat(i32::MAX), 8);
    world.commit(edit).unwrap();
    let stale = world.begin_edit();
    world.set(-IVec3::X, 9);
    let mut bytes = world.to_bytes();
    let mut restored = VoxelWorld::from_bytes(&bytes)?;
    assert_eq!(restored.to_bytes(), bytes);
    assert_eq!(restored.get(IVec3::splat(i32::MIN)), u16::MAX);
    assert_eq!(restored.version(), 2);
    assert!(restored.commit(stale).is_err());
    for end in [0, 3, 8, 15, 18, bytes.len() - 1] {
        assert!(VoxelWorld::from_bytes(&bytes[..end]).is_err());
    }
    bytes[30] ^= 1;
    assert!(VoxelWorld::from_bytes(&bytes).is_err());
    Ok(())
}

#[test]
fn seam_and_extreme_cells_use_outward_local_faces() {
    let mut world = VoxelWorld::default();
    for x in [i32::MIN, -1, 0, i32::MAX] {
        world.set(IVec3::new(x, 0, 0), 2);
    }
    let mut total = 0;
    for key in world.chunk_keys() {
        let mesh = world.mesh_chunk(key);
        total += mesh.faces.len();
        for face in mesh.faces {
            let [a, b, c, d] = face.corners;
            assert_eq!((b - a).cross(c - a), face.normal.as_vec3());
            assert_eq!((c - a).cross(d - a), face.normal.as_vec3());
            assert!(
                face.corners
                    .iter()
                    .all(|p| p.cmpge(Vec3::ZERO).all() && p.cmple(Vec3::splat(16.)).all())
            );
        }
    }
    assert_eq!(total, 22);
    world.set(IVec3::ZERO, 0);
    assert_eq!(world.mesh_chunk(-IVec3::X).faces.len(), 6);
}

#[test]
fn stream_preserves_excavation_and_rejects_stale_jobs() -> io::Result<()> {
    let root = scratch("residency")?;
    let mut stream = VoxelStream::open(&root)?;
    let left = -IVec3::X;
    let right = IVec3::ZERO;
    stream.load_with(left, |cell| u16::from(cell == left))?;
    assert_eq!(stream.get(right), None);
    assert!(stream.set(right, 1).is_err());
    let absent = stream.mesh_job(left).unwrap();
    stream.load(right)?;
    assert_eq!(stream.get(right), Some(0));
    assert!(!stream.mesh_is_current(&absent.build()));
    let old = stream.mesh_job(left).unwrap();
    stream.set(right, 3)?;
    let current = stream.mesh_job(left).unwrap().build();
    assert_eq!(current.faces.len(), 5);
    assert!(stream.mesh_is_current(&current));
    assert!(!stream.mesh_is_current(&old.build()));
    // An interior edit cannot change a different chunks border faces.
    stream.set(IVec3::ONE, 4)?;
    assert!(stream.mesh_is_current(&current));
    stream.set(IVec3::ONE, 0)?;
    assert!(stream.mesh_is_current(&current));
    stream.unload(right)?;
    assert_eq!(stream.mesh_job(left).unwrap().build().faces.len(), 6);
    stream.load(right)?;
    assert!(!stream.mesh_is_current(&current));
    assert_eq!(stream.get(right), Some(3));
    stream.set(left, 0)?;
    stream.flush()?;
    stream.set(right, 5)?;
    stream.unload(right)?;
    drop(stream);
    let mut reopened = VoxelStream::open(&root)?;
    reopened.load_with(left, |_| panic!("excavated page was regenerated"))?;
    reopened.load(right)?;
    assert_eq!(reopened.get(left), Some(0));
    assert_eq!(reopened.get(right), Some(5));
    drop(reopened);
    fs::remove_dir_all(root)
}

#[test]
fn failed_save_keeps_dirty_page_and_invalid_read_never_generates_terrain() -> io::Result<()> {
    let root = scratch("errors")?;
    let mut stream = VoxelStream::open(&root)?;
    let key = IVec3::ZERO;
    stream.load(key)?;
    stream.set(key, 1)?;
    fs::create_dir(root.join("0_0_0.pending"))?;
    assert!(stream.unload(key).is_err());
    assert_eq!(stream.get(key), Some(1));
    fs::remove_dir(root.join("0_0_0.pending"))?;
    stream.unload(key)?;
    fs::copy(root.join("0_0_0.pvx"), root.join("1_0_0.pvx"))?;
    assert!(stream.load(IVec3::X).is_err());
    fs::write(root.join("0_0_0.pvx"), b"broken")?;
    assert!(stream.load_with(key, |_| panic!("corrupt page")).is_err());
    assert_eq!(stream.resident_count(), 0);
    drop(stream);
    fs::remove_dir_all(root)
}
