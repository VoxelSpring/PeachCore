use glam::{Quat, Vec3};
use peach_client::animation::{Clip, Joint, Keyframe, Pose, Skeleton, Skin, Transform};
use peach_client::{Material, Mesh, Model, Result};
use std::f32::consts::FRAC_PI_2;

fn translated(translation: Vec3) -> Transform {
    Transform {
        translation,
        ..Transform::IDENTITY
    }
}

fn arm() -> Result<Skeleton> {
    Skeleton::new(vec![
        Joint {
            parent: None,
            bind: Transform::IDENTITY,
        },
        Joint {
            parent: Some(0),
            bind: translated(Vec3::X),
        },
    ])
}

fn triangle() -> Mesh {
    let mut mesh = Mesh::default();
    mesh.triangle(
        [Vec3::ZERO, Vec3::X, Vec3::Y],
        [245, 65, 40],
        Material::Unlit,
    );
    mesh
}

#[test]
fn sampling_and_crossfade_propagate_to_unkeyed_children() -> Result<()> {
    let rig = arm()?;
    let clip = Clip::new(vec![
        vec![
            Keyframe {
                time: 0.,
                local: Transform::IDENTITY,
            },
            Keyframe {
                time: 2.,
                local: Transform {
                    translation: Vec3::Y * 2.,
                    rotation: Quat::from_rotation_z(FRAC_PI_2),
                },
            },
        ],
        vec![],
    ])?;
    let middle = clip.sample(&rig, 3., true)?;
    assert_eq!(middle, clip.sample(&rig, -1., true)?);
    assert_eq!(clip.sample(&rig, 2., true)?, rig.bind_pose());
    let end = clip.sample(&rig, 3., false)?;
    let fade = rig.bind_pose().blend(&end, 0.5)?;
    for pose in [&middle, &fade] {
        let hand = rig.globals(pose)?[1].transform_point3(Vec3::ZERO);
        assert!(hand.distance(Vec3::Y + (Vec3::X + Vec3::Y).normalize()) < 1e-5);
    }
    assert!(clip.sample(&rig, f32::NAN, false).is_err());
    assert!(middle.blend(&end, 1.01).is_err());
    Ok(())
}

#[test]
fn skin_rotates_around_bind_joint_and_normalizes_weights_without_drift() -> Result<()> {
    let mut model = Model::new("arm", triangle());
    let skin = Skin::new(arm()?, model.mesh.clone(), vec![vec![(0, 2.), (1, 2.)]; 3])?;
    let pose = Pose::new(vec![
        Transform::IDENTITY,
        Transform {
            rotation: Quat::from_rotation_y(FRAC_PI_2),
            translation: Vec3::X,
        },
    ])?;
    skin.apply(&pose, &mut model)?;
    let v = model.mesh.vertices[0];
    assert!(v.position.distance((Vec3::X + Vec3::Z) * 0.5) < 1e-5);
    assert!(v.normal.distance((Vec3::X + Vec3::Z).normalize()) < 1e-5);
    assert!(model.mesh.vertices[1].position.distance(Vec3::X) < 1e-5);
    let once = model.mesh.clone();
    skin.apply(&pose, &mut model)?;
    assert_eq!(model.mesh, once);
    skin.apply(&skin.skeleton().bind_pose(), &mut model)?;
    assert_eq!(model.mesh, triangle());
    Ok(())
}

#[test]
fn rejects_cycles_duplicate_keys_bad_weights_and_collapsed_triangles() -> Result<()> {
    assert!(
        Skeleton::new(vec![Joint {
            parent: Some(0),
            bind: Transform::IDENTITY
        }])
        .is_err()
    );
    let key = Keyframe {
        time: 0.,
        local: Transform::IDENTITY,
    };
    assert!(Clip::new(vec![vec![key, key]]).is_err());
    assert!(Pose::new(vec![translated(Vec3::NAN)]).is_err());
    for influence in [(2, 1.), (0, f32::NAN), (1, -1.), (0, 0.)] {
        assert!(Skin::new(arm()?, triangle(), vec![vec![influence]; 3]).is_err());
    }
    let skin = Skin::new(
        arm()?,
        triangle(),
        vec![vec![(0, 1.)], vec![(1, 1.)], vec![(0, 1.)]],
    )?;
    let mut model = Model::new("arm", triangle());
    let collapsed = Pose::new(vec![Transform::IDENTITY; 2])?;
    assert!(skin.apply(&collapsed, &mut model).is_err());
    assert!(model.update_vertices(Vec::new()).is_err());
    assert_eq!(model.mesh, triangle());
    Ok(())
}

#[cfg(windows)]
#[test]
fn animated_vertices_reach_depth_and_color_without_reuploading_static_geometry() -> Result<()> {
    use peach_client::{Cuboid, Game, Hud, Offscreen};
    use peach_core::{Camera, Tick};

    struct Scene(Model, u64);
    impl Game for Scene {
        fn scenery(&self) -> &[Cuboid] {
            &[]
        }
        fn geometry_revision(&self) -> u64 {
            self.1
        }
        fn models(&self) -> &[Model] {
            std::slice::from_ref(&self.0)
        }
        fn camera(&self) -> Camera {
            Camera {
                eye: Vec3::new(0., 0.5, 3.),
                yaw: 0.,
                pitch: 0.,
                vertical_fov: 1.,
            }
        }
        fn tick(&mut self, _: Tick<'_>) {}
        fn reset_view(&mut self) {}
    }
    let mut scene = Scene(Model::new("arm", triangle()), 0);
    let skin = Skin::new(arm()?, triangle(), vec![vec![(1, 1.)]; 3])?;
    let hud = Hud::default();
    let camera = scene.camera();
    let mut gpu = Offscreen::new(&scene, 320, 180)?;
    let initial = gpu.frame(&scene, camera, &hud)?;
    let depth = gpu.depth_rgba()?;
    let uploads = gpu.stats().dynamic_uploads;
    let pose = Pose::new(vec![translated(Vec3::NEG_X), translated(Vec3::X)])?;
    skin.apply(&pose, &mut scene.0)?;
    let moved = gpu.frame(&scene, camera, &hud)?;
    assert!(initial != moved);
    assert!(depth != gpu.depth_rgba()?);
    skin.apply(&pose, &mut scene.0)?;
    assert!(moved == gpu.frame(&scene, camera, &hud)?);
    assert_eq!(gpu.stats().dynamic_uploads, uploads + 1);
    assert_eq!(gpu.stats().static_uploads, 1);

    // A bad topology edit must leave the posed model intact. A later revision
    // can replace it with a different vertex count and a new index range.
    scene.0.mesh = Mesh::default();
    scene.1 = 1;
    assert!(moved == gpu.frame(&scene, camera, &hud)?);
    assert_eq!(gpu.stats().static_uploads, 1);
    scene.0.mesh = triangle();
    scene.0.mesh.triangle(
        [Vec3::X, Vec3::X + Vec3::Y, Vec3::Y],
        [245, 65, 40],
        Material::Unlit,
    );
    scene.1 = 2;
    let replaced = gpu.frame(&scene, camera, &hud)?;
    assert!(replaced != moved && replaced != initial);
    assert!(depth != gpu.depth_rgba()?);
    assert!(replaced == gpu.frame(&scene, camera, &hud)?);
    assert_eq!(gpu.stats().static_uploads, 2);
    Ok(())
}
