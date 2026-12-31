use super::{
    CHUNK_SIZE, CHUNK_VOLUME, Chunk, ChunkMesh, VoxelWorld, address,
    mesh::{NEIGHBORS, affected_chunks, local},
    storage::{PAGE_SIZE, decode_page, encode_page, invalid, validate_key},
};
use glam::IVec3;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
struct Resident {
    dirty: bool,
    // Unique identity for this residency and its sampled neighborhood. A job
    // holds a strong reference so even a later load of identical data is new.
    stamp: Arc<()>,
}

/// Owns just the center and up to six face neighbors. Can run on a worker.
pub struct MeshJob {
    snapshot: VoxelWorld,
    key: IVec3,
    stamp: Option<Arc<()>>,
}

impl MeshJob {
    pub fn build(self) -> ChunkMesh {
        let mut mesh = self.snapshot.mesh_chunk(self.key);
        mesh.stamp = self.stamp;
        mesh
    }
}

impl VoxelWorld {
    /// A bounded center-and-six-neighbors snapshot for background meshing.
    /// Hosts must reject results whose source world has changed since capture.
    pub fn mesh_job(&self, key: IVec3) -> MeshJob {
        let mut snapshot = Self::default();
        for offset in std::iter::once(IVec3::ZERO).chain(NEIGHBORS) {
            let id = (key + offset).to_array();
            if let Some(chunk) = self.chunks.get(&id) {
                snapshot.chunks.insert(id, chunk.clone());
            }
        }
        MeshJob {
            snapshot,
            key,
            stamp: None,
        }
    }
}

/// Single-writer, on-demand disk pages. Call flush before closing the stream.
/// Each dirty page is saved independently. Use a VoxelWorld snapshot for an
/// atomic multi-chunk checkpoint.
pub struct VoxelStream {
    root: PathBuf,
    _lock: File,
    resident: BTreeMap<[i32; 3], Resident>,
    world: VoxelWorld,
}

impl VoxelStream {
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let root = root.as_ref().canonicalize()?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("writer.lock"))?;
        lock.try_lock().map_err(io::Error::other)?;
        Ok(Self {
            root,
            _lock: lock,
            resident: BTreeMap::new(),
            world: VoxelWorld::default(),
        })
    }

    pub fn resident_count(&self) -> usize {
        self.resident.len()
    }

    pub(super) fn snapshot_chunk(&self, key: IVec3) -> Option<Chunk> {
        self.world.chunks.get(&key.to_array()).cloned()
    }

    fn path(&self, key: IVec3) -> PathBuf {
        self.root.join(format!("{}_{}_{}.pvx", key.x, key.y, key.z))
    }

    pub fn load(&mut self, key: IVec3) -> io::Result<()> {
        self.load_with(key, |_| 0)
    }

    /// Only missing pages are generated. Supply the same deterministic generator
    /// for every load, since unmodified generated pages are discarded on eviction.
    pub fn load_with(
        &mut self,
        key: IVec3,
        mut generate: impl FnMut(IVec3) -> u16,
    ) -> io::Result<()> {
        validate_key(key)?;
        if self.resident.contains_key(&key.to_array()) {
            return Ok(());
        }
        let chunk = match File::open(self.path(key)) {
            Ok(file) => {
                let mut data = Vec::with_capacity(PAGE_SIZE + 1);
                file.take(PAGE_SIZE as u64 + 1).read_to_end(&mut data)?;
                decode_page(key, &data)?
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let mut blocks = Box::new([0; CHUNK_VOLUME]);
                let mut occupied = 0;
                for (i, block) in blocks.iter_mut().enumerate() {
                    *block = generate(key * CHUNK_SIZE + local(i));
                    occupied += usize::from(*block != 0);
                }
                Chunk {
                    blocks: blocks.into(),
                    occupied,
                }
            }
            Err(e) => return Err(e),
        };
        if chunk.occupied != 0 {
            self.world.chunks.insert(key.to_array(), chunk);
        }
        self.resident.insert(key.to_array(), Resident::default());
        self.invalidate_neighbors(key);
        Ok(())
    }

    /// None means unknown terrain. Only Some(0) represents air.
    pub fn get(&self, cell: IVec3) -> Option<u16> {
        self.resident
            .get(&address(cell).0)
            .map(|_| self.world.get(cell))
    }

    pub fn set(&mut self, cell: IVec3, block: u16) -> io::Result<()> {
        let (key, _) = address(cell);
        let page = self
            .resident
            .get_mut(&key)
            .ok_or_else(|| invalid("chunk is not resident"))?;
        if self.world.apply(cell, block) {
            page.dirty = true;
            page.stamp = Arc::new(());
            for neighbor in affected_chunks(cell).skip(1) {
                if let Some(page) = self.resident.get_mut(&neighbor.to_array()) {
                    page.stamp = Arc::new(());
                }
            }
        }
        Ok(())
    }

    fn invalidate_neighbors(&mut self, key: IVec3) {
        for offset in NEIGHBORS {
            if let Some(page) = self.resident.get_mut(&(key + offset).to_array()) {
                page.stamp = Arc::new(());
            }
        }
    }

    pub fn mesh_job(&self, key: IVec3) -> Option<MeshJob> {
        let page = self.resident.get(&key.to_array())?;
        let mut job = self.world.mesh_job(key);
        job.stamp = Some(page.stamp.clone());
        Some(job)
    }

    /// Check immediately before publishing or uploading an asynchronously built mesh.
    pub fn mesh_is_current(&self, mesh: &ChunkMesh) -> bool {
        let Some(stamp) = &mesh.stamp else {
            return false;
        };
        self.resident
            .get(&mesh.key.to_array())
            .is_some_and(|page| Arc::ptr_eq(stamp, &page.stamp))
    }

    fn save(&mut self, key: IVec3) -> io::Result<()> {
        let path = self.path(key);
        let Some(page) = self.resident.get_mut(&key.to_array()) else {
            return Ok(());
        };
        if page.dirty {
            let data = encode_page(key, self.world.chunks.get(&key.to_array()));
            let staging = path.with_extension("pending");
            let mut file = File::create(&staging)?;
            file.write_all(&data)?;
            file.sync_all()?;
            drop(file);
            fs::rename(staging, path)?;
            page.dirty = false;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        let keys: Vec<_> = self.resident.keys().copied().collect();
        for key in keys {
            self.save(IVec3::from_array(key))?;
        }
        Ok(())
    }

    /// A failed write leaves the page resident and dirty so it can be retried.
    pub fn unload(&mut self, key: IVec3) -> io::Result<()> {
        self.save(key)?;
        if self.resident.remove(&key.to_array()).is_some() {
            self.world.chunks.remove(&key.to_array());
            self.invalidate_neighbors(key);
        }
        Ok(())
    }
}
