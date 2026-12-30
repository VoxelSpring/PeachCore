//! Rigid joint animation in model space. Time is in seconds, translations in meters.
//! Bind vertices stay immutable, so sampling the same pose twice cannot accumulate drift.
use crate::{Mesh, Model, Result};
use glam::{Mat4, Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
    };

    fn valid(self) -> bool {
        self.translation.is_finite() && self.rotation.is_normalized()
    }

    fn interpolate(self, other: Self, alpha: f32) -> Self {
        Self {
            translation: self.translation.lerp(other.translation, alpha),
            rotation: self.rotation.slerp(other.rotation, alpha).normalize(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Joint {
    /// Parent indices must precede their children. Roots have no parent.
    pub parent: Option<usize>,
    pub bind: Transform,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pose(Vec<Transform>);

impl Pose {
    pub fn new(locals: Vec<Transform>) -> Result<Self> {
        if locals.is_empty() || locals.iter().any(|local| !local.valid()) {
            return Err("pose requires finite translations and unit quaternions".into());
        }
        Ok(Self(locals))
    }

    pub fn locals(&self) -> &[Transform] {
        &self.0
    }

    /// Cross-fade in parent space, before resolving the joint hierarchy.
    pub fn blend(&self, other: &Self, alpha: f32) -> Result<Self> {
        if self.0.len() != other.0.len() || !(0.0..=1.0).contains(&alpha) {
            return Err("different pose sizes or blend weight outside [0,1]".into());
        }
        Self::new(
            self.0
                .iter()
                .zip(&other.0)
                .map(|(&a, &b)| a.interpolate(b, alpha))
                .collect(),
        )
    }
}

#[derive(Clone, Debug)]
pub struct Skeleton {
    joints: Vec<Joint>,
    inverse_bind: Vec<Mat4>,
}

impl Skeleton {
    pub fn new(joints: Vec<Joint>) -> Result<Self> {
        for (i, joint) in joints.iter().enumerate() {
            if joint.parent.is_some_and(|parent| parent >= i) || !joint.bind.valid() {
                return Err(format!("invalid parent or bind transform at joint {i}").into());
            }
        }
        if joints.is_empty() {
            return Err("empty skeleton".into());
        }
        let mut rig = Self {
            joints,
            inverse_bind: Vec::new(),
        };
        rig.inverse_bind = rig.globals(&rig.bind_pose())?;
        for matrix in &mut rig.inverse_bind {
            *matrix = matrix.inverse();
            if !matrix.is_finite() {
                return Err("invalid inverse bind matrix".into());
            }
        }
        Ok(rig)
    }

    pub fn bind_pose(&self) -> Pose {
        Pose(self.joints.iter().map(|joint| joint.bind).collect())
    }

    /// Model-space joint transforms, also useful for sockets such as a muzzle.
    pub fn globals(&self, pose: &Pose) -> Result<Vec<Mat4>> {
        if pose.0.len() != self.joints.len() {
            return Err("pose does not match joint count".into());
        }
        let mut matrices: Vec<Mat4> = Vec::with_capacity(self.joints.len());
        for (joint, local) in self.joints.iter().zip(&pose.0) {
            let matrix = Mat4::from_rotation_translation(local.rotation, local.translation);
            let world = joint.parent.map_or(matrix, |p| matrices[p] * matrix);
            if !world.is_finite() {
                return Err("non-finite global transform".into());
            }
            matrices.push(world);
        }
        Ok(matrices)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Keyframe {
    pub time: f32,
    pub local: Transform,
}

#[derive(Clone, Debug)]
pub struct Clip {
    tracks: Vec<Vec<Keyframe>>,
    duration: f32,
}

impl Clip {
    /// One track per joint. An empty track uses the joint's bind transform.
    pub fn new(tracks: Vec<Vec<Keyframe>>) -> Result<Self> {
        let mut duration = None::<f32>;
        for (i, track) in tracks.iter().enumerate() {
            let mut last = -1.0;
            for key in track {
                if !key.time.is_finite() || key.time < 0. || key.time <= last || !key.local.valid()
                {
                    return Err(format!("invalid keyframe or time ordering in track {i}").into());
                }
                last = key.time;
                duration = Some(duration.unwrap_or_default().max(last));
            }
        }
        Ok(Self {
            tracks,
            duration: duration.ok_or("clip has no keys")?,
        })
    }

    pub fn duration(&self) -> f32 {
        self.duration
    }

    /// Hold endpoints outside a track's keyed interval. Loop over the entire clip.
    pub fn sample(&self, rig: &Skeleton, seconds: f32, looping: bool) -> Result<Pose> {
        if !seconds.is_finite() || self.tracks.len() != rig.joints.len() {
            return Err("invalid sample time or track count".into());
        }
        let t = if looping && self.duration > 0. {
            seconds.rem_euclid(self.duration)
        } else {
            seconds
        };
        let mut pose = rig.bind_pose();
        for (local, track) in pose.0.iter_mut().zip(&self.tracks) {
            if track.is_empty() {
                continue;
            }
            let i = track.partition_point(|k| k.time <= t);
            *local = if i == 0 {
                track[0].local
            } else if i == track.len() {
                track[i - 1].local
            } else {
                let (a, b) = (track[i - 1], track[i]);
                a.local
                    .interpolate(b.local, (t - a.time) / (b.time - a.time))
            };
        }
        Pose::new(pose.0)
    }
}

/// Linear blend skinning. Each vertex carries one or more joint/weight pairs.
#[derive(Clone, Debug)]
pub struct Skin {
    rig: Skeleton,
    bind: Mesh,
    weights: Vec<Vec<(usize, f32)>>,
}

impl Skin {
    pub fn new(rig: Skeleton, bind: Mesh, mut weights: Vec<Vec<(usize, f32)>>) -> Result<Self> {
        bind.validate()?;
        if weights.len() != bind.vertices.len() {
            return Err("expected weights for every vertex".into());
        }
        for (i, influences) in weights.iter_mut().enumerate() {
            let sum: f32 = influences.iter().map(|(_, weight)| *weight).sum();
            if !sum.is_finite()
                || sum <= 0.
                || influences
                    .iter()
                    .any(|&(joint, w)| joint >= rig.joints.len() || w < 0.)
            {
                return Err(format!("invalid skin weights at vertex {i}").into());
            }
            for (_, weight) in influences {
                *weight /= sum;
            }
        }
        Ok(Self { rig, bind, weights })
    }

    pub fn skeleton(&self) -> &Skeleton {
        &self.rig
    }

    /// Keep the previous pose if the new one would produce invalid geometry.
    pub fn apply(&self, pose: &Pose, model: &mut Model) -> Result<()> {
        if model.mesh.indices != self.bind.indices {
            return Err("skin and model must share topology".into());
        }
        let mut palette = self.rig.globals(pose)?;
        for (global, inverse) in palette.iter_mut().zip(&self.rig.inverse_bind) {
            *global *= *inverse;
        }
        let mut vertices = self.bind.vertices.clone();
        for (v, influences) in vertices.iter_mut().zip(&self.weights) {
            let mut position = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            for &(joint, weight) in influences {
                position += palette[joint].transform_point3(v.position) * weight;
                normal += palette[joint].transform_vector3(v.normal) * weight;
            }
            v.position = position;
            v.normal = normal
                .try_normalize()
                .ok_or("skin produced a zero or invalid normal")?;
        }
        model.update_vertices(vertices)
    }
}
