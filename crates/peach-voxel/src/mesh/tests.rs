use super::*;
use std::{fs, hint::black_box, path::PathBuf, time::Instant};

// The previous mesher is retained only in tests as an independent correctness
// oracle and an A/B CPU baseline in the same process and build profile.
fn reference(world: &VoxelWorld, key: IVec3) -> ChunkMesh {
    let mut mesh = ChunkMesh {
        key,
        faces: Vec::new(),
        stamp: None,
    };
    let Some(chunk) = world.chunks.get(&key.to_array()) else {
        return mesh;
    };
    for (index, &block) in chunk.blocks.iter().enumerate() {
        if block == 0 {
            continue;
        }
        let i = index as i32;
        let cell = IVec3::new(i % 16, i / 16 % 16, i / 256);
        for normal in NEIGHBORS {
            let adjacent = (cell + normal).to_array();
            let delta = IVec3::from_array(adjacent.map(|axis| axis.div_euclid(CHUNK_SIZE)));
            let neighbor = if delta == IVec3::ZERO {
                Some(chunk)
            } else {
                world.chunks.get(&(key + delta).to_array())
            };
            let [x, y, z] = adjacent.map(|axis| axis.rem_euclid(CHUNK_SIZE) as usize);
            if neighbor.is_some_and(|n| n.blocks[x + y * 16 + z * 256] != 0) {
                continue;
            }
            let n = normal.as_vec3();
            let u = if normal.x == 0 { Vec3::X } else { Vec3::Y } * 0.5;
            let v = n.cross(u);
            let p = cell.as_vec3() + (Vec3::ONE + n) * 0.5;
            mesh.faces.push(Face {
                corners: [p - u - v, p + u - v, p + u + v, p - u + v],
                normal,
                block,
            });
        }
    }
    mesh
}

fn fixture(kind: usize, key: IVec3) -> VoxelWorld {
    let mut world = VoxelWorld::default();
    for offset in std::iter::once(IVec3::ZERO).chain(NEIGHBORS) {
        for i in 0..4096 {
            let cell = (key + offset) * CHUNK_SIZE + local(i);
            let value = match kind {
                0 => u16::from(offset == IVec3::ZERO),
                1 => 1,
                2 => u16::from(offset == IVec3::ZERO && (cell.x ^ cell.y ^ cell.z) & 1 == 0),
                _ => ((cell.x * 31 + cell.y * 17 + cell.z * 7).rem_euclid(9)).min(6) as u16,
            };
            if value != 0 {
                world.set(cell, value);
            }
        }
    }
    world
}

fn sample(world: &VoxelWorld, key: IVec3, build: fn(&VoxelWorld, IVec3) -> ChunkMesh) -> f64 {
    let start = Instant::now();
    for _ in 0..8 {
        black_box(build(black_box(world), black_box(key)));
    }
    start.elapsed().as_secs_f64() * 1000. / 8.
}

#[test]
fn edit_invalidation_touches_only_faces_at_chunk_boundaries() {
    for cell in [IVec3::splat(1), IVec3::splat(-2)] {
        assert_eq!(affected_chunks(cell).count(), 1);
    }
    assert_eq!(affected_chunks(IVec3::new(0, 1, 1)).count(), 2);
    assert_eq!(affected_chunks(IVec3::new(-1, -2, -2)).count(), 2);
    for cell in [
        IVec3::ZERO,
        IVec3::splat(15),
        IVec3::splat(i32::MIN),
        IVec3::splat(i32::MAX),
    ] {
        assert_eq!(affected_chunks(cell).count(), 4);
    }
}

#[test]
fn cached_neighbors_match_reference_faces_and_record_paired_cpu_samples() {
    let key = IVec3::new(-1, 1, -1);
    let mut cases = Vec::new();
    for (kind, name) in ["solid", "enclosed", "checkerboard", "mixed_seams"]
        .into_iter()
        .enumerate()
    {
        let world = fixture(kind, key);
        let expected = reference(&world, key);
        assert_eq!(world.mesh_chunk(key).faces, expected.faces, "{name}");
        let mut before = Vec::new();
        let mut after = Vec::new();
        // Alternate order to reduce cache and scheduling bias. No timing
        // threshold gates correctness, since shared runners have variable load.
        for index in 0..7 {
            if index % 2 == 0 {
                before.push(sample(&world, key, reference));
                after.push(sample(&world, key, VoxelWorld::mesh_chunk));
            } else {
                after.push(sample(&world, key, VoxelWorld::mesh_chunk));
                before.push(sample(&world, key, reference));
            }
        }
        before.sort_by(f64::total_cmp);
        after.sort_by(f64::total_cmp);
        let (old, new) = (before[3], after[3]);
        cases.push(format!(
            "{{\"name\":\"{name}\",\"faces\":{},\"reference_ms\":{old:.6},\"optimized_ms\":{new:.6},\"speedup\":{:.6}}}",
            expected.faces.len(), old / new,
        ));
    }
    if let Some(root) = std::env::var_os("PEACH_PERFORMANCE_DIR") {
        let root = PathBuf::from(root);
        fs::create_dir_all(&root).unwrap();
        let commit = std::env::var("GITHUB_SHA").unwrap_or_else(|_| "unversioned".into());
        let profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        fs::write(root.join("voxel-meshing.json"), format!(
            "{{\"schema\":\"peach.voxel-meshing/1\",\"commit\":\"{commit}\",\"profile\":\"{profile}\",\"mode\":\"paired-cpu-reference\",\"faces_identical\":true,\"samples\":7,\"meshes_per_sample\":8,\"cases\":[{}]}}\n",
            cases.join(","),
        )).unwrap();
    }
}
