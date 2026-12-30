use super::{INITIAL_MATERIALS, MAX_PLAYERS, Room, in_bounds, invalid, valid_name};
use glam::IVec3;
use peach_save::SaveStore;
use std::{
    fs::{self, File},
    io,
    path::Path,
};

const FORMAT: u32 = 1;
const SLOT: &str = "room";

pub(crate) struct Storage {
    store: SaveStore,
    // The save library serializes individual writes. Also keep a lease for
    // the whole room lifetime so two servers cannot fork the same history.
    _lease: File,
}

impl Storage {
    pub fn open(directory: &Path) -> io::Result<(Self, Room)> {
        fs::create_dir_all(directory)?;
        let lease = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(directory.join("room.lock"))?;
        lease.try_lock()?;
        let disk = Self {
            store: SaveStore::new(directory),
            _lease: lease,
        };
        let room = match disk.store.load(SLOT) {
            Ok(save) => {
                // Replaying an older backup could duplicate an acknowledged
                // material transfer, so recovery must be an explicit decision.
                if save.recovered || save.version != FORMAT || save.data.len() > 65_536 {
                    return Err(invalid("room requires an intact, supported primary save"));
                }
                let mut room: Room = serde_json::from_slice(&save.data)?;
                room.restore(save.sequence)?;
                if serde_json::to_vec(&room)? != save.data {
                    return Err(invalid("noncanonical room save"));
                }
                room
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let room = Room::default();
                disk.save(&room)?;
                room
            }
            Err(e) => return Err(e),
        };
        Ok((disk, room))
    }

    pub fn save(&self, room: &Room) -> io::Result<()> {
        self.store.save(SLOT, FORMAT, &serde_json::to_vec(room)?)?;
        Ok(())
    }
}

impl Room {
    fn restore(&mut self, sequence: u64) -> io::Result<()> {
        let view = &self.snapshot;
        let count = self.slots.len();
        if count > MAX_PLAYERS
            || !self.slots.keys().eq(view.players.keys())
            || !self.slots.keys().eq(view.materials.keys())
        {
            return Err(invalid("inconsistent player keys"));
        }
        let mut commands = 0_u64;
        for (name, slot) in &self.slots {
            let cell = view.players[name];
            if !valid_name(name) || !in_bounds(cell) || view.blocks.contains_key(&cell) {
                return Err(invalid("invalid player in save"));
            }
            commands = commands
                .checked_add(slot.sequence)
                .ok_or_else(|| invalid("sequence overflow"))?;
        }
        // The first save is the empty room. Joins allocate one slot and
        // every consumed command (including a rejection) adds one save.
        let blocks = view.blocks.len() as u64;
        let stock: usize = view.materials.values().map(|&n| usize::from(n)).sum();
        if commands.checked_add(count as u64 + 1) != Some(sequence)
            || view.version > commands
            || view.version < blocks
            || !(view.version - blocks).is_multiple_of(2)
            || stock + view.blocks.len() != count * usize::from(INITIAL_MATERIALS)
        {
            return Err(invalid("inconsistent edit history or inventory"));
        }
        for (&cell, &block) in &view.blocks {
            if block == 0 || cell == [0; 3] || !in_bounds(cell) {
                return Err(invalid("invalid occupied cell"));
            }
            self.world.set(IVec3::from_array(cell), block);
        }
        Ok(())
    }
}
