# 骨骼动画

在初始化时创建骨架、绑定网格、逐顶点权重和动画片段。每步用模拟时间采样，再把结果写到同一个模型。游戏通过 `Game::models()` 返回这个模型，窗口和离屏捕获都能看到变化。

下面的旗面左边缘固定，右边缘绕纵轴缓慢往复。每个关节的平移用米表示，旋转用单位四元数表示。父关节的索引必须小于子关节。空轨道使用绑定姿势。

```rust
use glam::{Quat, Vec3};
use peach_client::{Material, Mesh, Model, Result};
use peach_client::animation::{Clip, Joint, Keyframe, Skeleton, Skin, Transform};

fn flag() -> Result<(Model, Skin, Clip)> {
    let mut mesh = Mesh::default();
    mesh.quad([Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y],
              [215, 80, 60], Material::Matte);
    let rig = Skeleton::new(vec![
        Joint { parent: None, bind: Transform::IDENTITY },
        Joint { parent: Some(0), bind: Transform::IDENTITY },
    ])?;
    let weights = vec![vec![(0, 1.)], vec![(1, 1.)], vec![(1, 1.)], vec![(0, 1.)]];
    let skin = Skin::new(rig, mesh.clone(), weights)?;
    let key = |time, angle| Keyframe {
        time,
        local: Transform { rotation: Quat::from_rotation_y(angle), ..Transform::IDENTITY },
    };
    let clip = Clip::new(vec![vec![], vec![key(0., -0.3), key(1., 0.3), key(2., -0.3)]])?;
    Ok((Model::new("outpost/flag", mesh), skin, clip))
}

fn animate(model: &mut Model, skin: &Skin, clip: &Clip, seconds: f32) -> Result<()> {
    let pose = clip.sample(skin.skeleton(), seconds, true)?;
    skin.apply(&pose, model)
}
```

- `Pose::blend` 在父关节坐标系中混合姿势。使用相同关节顺序的两个片段，混合权重取 0 到 1。
- `Skeleton::globals` 返回模型空间矩阵。挂接武器时还需叠加模型在世界中的平移。
- `Skin::apply` 从初始网格计算位置和法线，校验通过才替换顶点。权重会先归一化。非法关节、无效法线或退化三角形会返回错误。
- 蒙皮期间保持模型键、顶点数量和索引不变。手动变形调用 `Model::update_vertices`，直接修改网格字段不会触发上传。原先使用结构体字面量的代码需改用 `Model::new`。
- 改变拓扑或增删模型时递增 `Game::geometry_revision()`。渲染器会重新上传场景，网格校验失败时保留上一次有效几何体，修正后需再次递增版本。仅变更姿势时无需递增。

当前采用 CPU 线性混合蒙皮，只支持平移和旋转。骨架和片段由代码提供。参见[采样、混合、失败回滚和 Windows 离屏测试](tests/animation.rs)。
