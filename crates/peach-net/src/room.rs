use crate::{Cell, Command, PROTOCOL, Report, Request, Snapshot, Status, invalid};
use glam::IVec3;
use peach_voxel::VoxelWorld;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io};

mod storage;
pub(super) use storage::Storage;

const MAX_PLAYERS: usize = 32;
const INITIAL_MATERIALS: u16 = 32;

// The room is advanced by a single owner. Validation, the voxel write,
// material transfer and acknowledgement cannot interleave with another edit.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Room {
    // Derived spatial index. Its build history can differ from the room's
    // authoritative edit sequence after a restart.
    #[serde(skip)]
    world: VoxelWorld,
    snapshot: Snapshot,
    slots: BTreeMap<String, Slot>,
}

#[derive(Default, Serialize, Deserialize)]
struct Slot {
    #[serde(skip)]
    connection: u64,
    sequence: u64,
}

fn in_bounds(cell: Cell) -> bool {
    cell.into_iter().all(|n| (-512..=512).contains(&n))
}

fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len()) && !name.chars().any(char::is_control) && name.trim() == name
}

impl Room {
    pub fn handle(
        &mut self,
        id: u64,
        user: &mut Option<String>,
        request: Request,
    ) -> io::Result<(Report, bool)> {
        let mut changed = false;
        if let Request::Join { protocol, ref name } = request {
            if user.is_some() || protocol != PROTOCOL || !valid_name(name) {
                return Err(invalid("invalid join"));
            }
            if !self.slots.contains_key(name) {
                if self.slots.len() >= MAX_PLAYERS {
                    return Err(invalid("room full"));
                }
                self.snapshot.players.insert(name.clone(), [0; 3]);
                self.snapshot
                    .materials
                    .insert(name.clone(), INITIAL_MATERIALS);
                changed = true;
            }
            self.slots.entry(name.clone()).or_default().connection = id;
            *user = Some(name.clone());
        }
        let name = user.as_deref().ok_or_else(|| invalid("join first"))?;
        let slot = self
            .slots
            .get_mut(name)
            .ok_or_else(|| invalid("unknown player"))?;
        if slot.connection != id {
            return Err(invalid("connection superseded"));
        }
        let status = match request {
            Request::Join { .. } | Request::Sync => Status::Synced,
            Request::Act { sequence, command } => {
                if sequence <= slot.sequence {
                    Status::Duplicate
                } else if sequence != slot.sequence + 1 {
                    Status::OutOfOrder
                } else {
                    // A refused action consumes its sequence too. Its retry
                    // must not suddenly take effect in a different world.
                    slot.sequence = sequence;
                    changed = true;
                    self.apply(name, command)
                }
            }
        };
        Ok((
            Report {
                status,
                sequence: self.slots[name].sequence,
                snapshot: self.snapshot.clone(),
            },
            changed,
        ))
    }

    fn apply(&mut self, name: &str, command: Command) -> Status {
        let view = &mut self.snapshot;
        let pos = IVec3::from_array(view.players[name]);
        match command {
            Command::Step(delta) => {
                if !in_bounds(delta) || IVec3::from_array(delta).length_squared() != 1 {
                    return Status::Rejected;
                }
                let to = pos + IVec3::from_array(delta);
                if !in_bounds(to.to_array()) || self.world.get(to) != 0 {
                    return Status::Rejected;
                }
                view.players.insert(name.to_owned(), to.to_array());
            }
            Command::Edit {
                version,
                cell,
                block,
            } => {
                if version != view.version {
                    return Status::Conflict;
                }
                // Reserve the spawn cell even when all players have left it.
                let at = IVec3::from_array(cell);
                if !in_bounds(cell)
                    || (at - pos).length_squared() > 16
                    || cell == [0; 3]
                    || view.players.values().any(|p| *p == cell)
                {
                    return Status::Rejected;
                }
                let old = self.world.get(at);
                let stock = view.materials.get_mut(name).expect("registered player");
                if block == 0 && old != 0 {
                    *stock += 1;
                    view.blocks.remove(&cell);
                } else if block != 0 && old == 0 && *stock > 0 {
                    *stock -= 1;
                    view.blocks.insert(cell, block);
                } else {
                    return Status::Rejected;
                }
                self.world.set(at, block);
                view.version += 1;
            }
        }
        Status::Applied
    }
}
