//! Deterministic four-way navigation on a finite, level XZ grid.

use crate::character::{Collider, sweep_capsule};
use glam::Vec3;
use std::{cmp::Reverse, collections::BinaryHeap};

pub type Cell = [u32; 2];

/// Each cost is paid when entering a cell. Zero blocks the cell. Obstacles and
/// terrain can change between searches, no previous route or search state is kept.
#[derive(Clone, Debug)]
pub struct NavGrid {
    width: u32,
    depth: u32,
    costs: Vec<u8>,
}

impl NavGrid {
    /// All cells start open at unit cost. Use try_new for untrusted dimensions.
    pub fn new(width: u32, depth: u32) -> Self {
        Self::try_new(width, depth).expect("invalid navigation dimensions")
    }

    /// Bound per-query scratch storage. Split larger maps into local grids.
    pub fn try_new(width: u32, depth: u32) -> Option<Self> {
        let count = width.checked_mul(depth)?;
        if !(1..=4_194_304).contains(&count) {
            return None;
        }
        Some(Self {
            width,
            depth,
            costs: vec![1; count as usize],
        })
    }

    fn index(&self, [x, z]: Cell) -> Option<usize> {
        if x >= self.width || z >= self.depth {
            return None;
        }
        Some((z * self.width + x) as usize)
    }

    fn cell(&self, index: usize) -> Cell {
        [index as u32 % self.width, index as u32 / self.width]
    }

    pub fn cost(&self, cell: Cell) -> Option<u8> {
        Some(self.costs[self.index(cell)?])
    }

    /// Returns false for out-of-bounds cells without changing any costs.
    pub fn set_cost(&mut self, cell: Cell, cost: u8) -> bool {
        let Some(index) = self.index(cell) else {
            return false;
        };
        self.costs[index] = cost;
        true
    }

    /// Opening a cell sets its entry cost to one.
    pub fn set_blocked(&mut self, cell: Cell, blocked: bool) -> bool {
        self.set_cost(cell, u8::from(!blocked))
    }

    /// Minimum-cost route, including both endpoints. Invalid, blocked or
    /// unreachable endpoints have no route. Ties prefer less distance to the
    /// goal, then smaller row-major index, independent of obstacle input order.
    pub fn path(&self, start: Cell, goal: Cell) -> Option<Vec<Cell>> {
        self.search(start, goal, |_, _| true)
    }

    /// Routes a standing character on an assumed continuous level floor.
    /// The origin is the feet position at `[0, 0]`. Sweep every edge so thin
    /// walls between cell centres and gaps too narrow for a capsule block it.
    /// Mark unsupported cells blocked on the grid before searching.
    pub fn character_path(
        &self,
        start: Cell,
        goal: Cell,
        origin: Vec3,
        spacing: f32,
        solids: &[Collider],
    ) -> Option<Vec<Vec3>> {
        let point = |[x, z]: Cell| origin + Vec3::new(x as f32, 0., z as f32) * spacing;
        if !spacing.is_finite()
            || spacing <= 0.
            || !origin.is_finite()
            || !point([self.width - 1, self.depth - 1]).is_finite()
            || self.index(start).is_none()
            || solids.iter().any(|solid| solid.overlaps(point(start)))
        {
            return None;
        }
        let route = self.search(start, goal, |from, to| {
            let feet = point(from);
            let delta = point(to) - feet;
            delta != Vec3::ZERO && sweep_capsule(feet, delta, solids).is_none()
        })?;
        Some(route.into_iter().map(point).collect())
    }

    fn search(
        &self,
        start: Cell,
        goal: Cell,
        allowed: impl Fn(Cell, Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        let first = self.index(start)?;
        let last = self.index(goal)?;
        if self.costs[first] == 0 || self.costs[last] == 0 {
            return None;
        }
        // Manhattan distance is admissible because every open step costs >= 1.
        // At most 2^22 cells * 255 per step, so g + h fits in u32.
        let heuristic = |[x, z]: Cell| x.abs_diff(goal[0]) + z.abs_diff(goal[1]);
        let mut best = vec![u32::MAX; self.costs.len()];
        let mut parent = vec![0; self.costs.len()];
        let mut open = BinaryHeap::new();
        best[first] = 0;
        let h = heuristic(start);
        open.push(Reverse((h, h, first)));
        while let Some(Reverse((total, estimate, index))) = open.pop() {
            if total - estimate != best[index] {
                continue;
            }
            if index == last {
                let mut route = vec![goal];
                let mut i = last;
                while i != first {
                    i = parent[i];
                    route.push(self.cell(i));
                }
                route.reverse();
                return Some(route);
            }
            let [x, z] = self.cell(index);
            for next in [
                [x.wrapping_sub(1), z],
                [x + 1, z],
                [x, z.wrapping_sub(1)],
                [x, z + 1],
            ] {
                let Some(i) = self.index(next) else { continue };
                let cost = self.costs[i];
                let distance = best[index] + u32::from(cost);
                if cost > 0 && distance < best[i] && allowed([x, z], next) {
                    best[i] = distance;
                    parent[i] = index;
                    let h = heuristic(next);
                    open.push(Reverse((distance + h, h, i)));
                }
            }
        }
        None
    }
}
