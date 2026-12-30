//! A level slice of a shared building room. Network I/O never runs in tick().
use crate::scene::PALETTE;
use glam::{IVec3, Vec3};
use peach_client::{
    Cuboid, Game, Material, Overlay, Result,
    ui::{UiEvent, Widget},
};
use peach_core::{Button, Camera, Tick};
use peach_net::{Client, Command, Report, Status};
use serde_json::{Value, json};
use std::{
    io,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
};

pub fn join(name: &str, addr: &str) -> Result<Value> {
    let game = RoomView::connect(name, addr)?;
    peach_client::run(game)?;
    Ok(json!({"status":"closed"}))
}

struct RoomView {
    name: String,
    state: Report,
    requests: SyncSender<Option<Command>>,
    replies: Receiver<io::Result<Report>>,
    waiting: bool,
    closed: bool,
    heading: IVec3,
    material: usize,
    controls: [Widget; 4],
    scene: Vec<Cuboid>,
    revision: u64,
}

fn tile(center: Vec3, size: Vec3, color: [u8; 3], material: Material) -> Cuboid {
    Cuboid {
        center,
        size,
        color,
        material,
    }
}

impl RoomView {
    fn connect(name: &str, addr: &str) -> Result<Self> {
        let mut client = Client::connect(addr, name)?;
        let state = client.latest().clone();
        if !state.snapshot.players.contains_key(name) {
            return Err("missing player in room".into());
        }
        let (requests, work) = mpsc::sync_channel(1);
        let (results, replies) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("peach-peer".into())
            .spawn(move || {
                while let Ok(action) = work.recv() {
                    let response = match action {
                        Some(command) => client
                            .submit(client.latest().sequence + 1, command)
                            .cloned(),
                        None => match client.sync() {
                            Ok(_) => Ok(client.latest().clone()),
                            Err(e) => Err(e),
                        },
                    };
                    let failed = response.is_err();
                    if results.send(response).is_err() || failed {
                        break;
                    }
                }
            })?;
        let mut room = Self {
            name: name.into(),
            state,
            requests,
            replies,
            waiting: false,
            closed: false,
            heading: IVec3::NEG_Z,
            material: 0,
            revision: 0,
            scene: Vec::new(),
            controls: [
                Widget::label("player", "").place([0., 0.], [16., 16.], [316., 48.]),
                Widget::button("turn", "转向").place([0., 0.], [16., 72.], [92., 48.]),
                Widget::button("material", "青石").place([0., 0.], [116., 72.], [106., 48.]),
                Widget::label("status", "WASD 移动 · Q/E 换层").place(
                    [0., 0.],
                    [16., 128.],
                    [220., 48.],
                ),
            ],
        };
        room.refresh();
        Ok(room)
    }

    fn position(&self) -> IVec3 {
        IVec3::from_array(self.state.snapshot.players[&self.name])
    }

    fn refresh(&mut self) {
        let pos = self.position();
        let view = &self.state.snapshot;
        let stock = view.materials.get(&self.name).copied().unwrap_or(0);
        self.controls[0].text = format!("{}  ·  Y {}  ·  余量 {stock}", self.name, pos.y).into();
        self.controls[2].text = PALETTE[self.material].0.into();
        self.scene.clear();
        // Use camera-relative coordinates so a layer switch never hides the player.
        for z in -8_i32..=8 {
            for x in -12_i32..=12 {
                let cell = pos + IVec3::new(x, 0, z);
                if !(-512..=512).contains(&cell.x) || !(-512..=512).contains(&cell.z) {
                    continue;
                }
                let center = Vec3::new(x as f32, 0., z as f32);
                let color = if cell == IVec3::ZERO {
                    [248, 194, 139]
                } else {
                    [152, 187, 154]
                };
                self.scene.push(tile(
                    center - Vec3::Y * 0.08,
                    Vec3::new(0.975, 0.15, 0.975),
                    color,
                    Material::Matte,
                ));
                let block = view.block(cell.to_array());
                if block != 0 {
                    let (_, rgb, mat) = PALETTE[(block as usize - 1) % PALETTE.len()];
                    self.scene.push(tile(
                        center + Vec3::Y * 0.4,
                        Vec3::new(0.96, 0.8, 0.96),
                        rgb,
                        mat,
                    ));
                }
            }
        }
        for (name, &coords) in &view.players {
            let offset = IVec3::from_array(coords).as_vec3() - pos.as_vec3();
            if offset.y != 0. || offset.x.abs() > 12. || offset.z.abs() > 8. {
                continue;
            }
            let own = *name == self.name;
            let color = if own { [249, 103, 57] } else { [43, 98, 180] };
            let width = if own { 0.57 } else { 0.73 };
            self.scene.push(tile(
                offset + Vec3::Y * 0.33,
                Vec3::new(width, 0.66, width),
                color,
                Material::Matte,
            ));
            if own {
                self.scene.push(tile(
                    offset + Vec3::Y * 0.73,
                    Vec3::new(0.39, 0.18, 0.39),
                    [255, 225, 174],
                    Material::Unlit,
                ));
            }
        }
        let target = self.heading.as_vec3() + Vec3::Y * if self.occupied() { 0.83 } else { 0.03 };
        for side in [-0.45, 0.45] {
            for (axis, size) in [
                (Vec3::Z, Vec3::new(0.94, 0.04, 0.05)),
                (Vec3::X, Vec3::new(0.05, 0.04, 0.94)),
            ] {
                self.scene.push(tile(
                    target + axis * side,
                    size,
                    [255, 235, 122],
                    Material::Unlit,
                ));
            }
        }
        self.revision += 1;
    }

    fn occupied(&self) -> bool {
        self.state
            .snapshot
            .block((self.position() + self.heading).to_array())
            != 0
    }

    fn submit(&mut self, action: Option<Command>) {
        if !self.waiting && !self.closed {
            if self.requests.try_send(action).is_ok() {
                self.waiting = true;
            } else {
                self.disconnect();
            }
        }
    }
    fn disconnect(&mut self) {
        self.closed = true;
        self.controls[3].text = "已断线 · 请重新加入".into();
    }
    fn receive(&mut self) {
        if !self.waiting || self.closed {
            return;
        }
        let report = match self.replies.try_recv() {
            Ok(Ok(report)) if report.snapshot.players.contains_key(&self.name) => report,
            Err(TryRecvError::Empty) => return,
            _ => {
                self.disconnect();
                return;
            }
        };
        self.waiting = false;
        if report.status != Status::Synced {
            self.controls[3].text = match report.status {
                Status::Applied => "已同步",
                Status::Conflict => "方块已变化 · 请重试",
                _ => "位置或材料不允许",
            }
            .into();
        }
        let changed = report.snapshot != self.state.snapshot;
        self.state = report;
        if changed {
            self.refresh();
        }
    }
}

impl Game for RoomView {
    fn title(&self) -> &'static str {
        "PeachCore · 共同建造"
    }
    fn scenery(&self) -> &[Cuboid] {
        &self.scene
    }
    fn geometry_revision(&self) -> u64 {
        self.revision
    }
    fn widgets(&self) -> &[Widget] {
        &self.controls
    }
    fn camera(&self) -> Camera {
        Camera {
            eye: Vec3::new(0., 10., 5.),
            yaw: 0.,
            pitch: -2.0_f32.atan(),
            vertical_fov: 1.0,
        }
    }
    fn reset_view(&mut self) {
        self.heading = IVec3::NEG_Z;
        self.refresh();
    }
    fn overlay(&self) -> Overlay {
        Overlay {
            interact: (!self.closed).then_some(if self.occupied() { "拆除" } else { "放置" }),
            ..Overlay::default()
        }
    }
    fn ui_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Click("turn") => self.heading = IVec3::new(-self.heading.z, 0, self.heading.x),
            UiEvent::Click("material") => self.material = (self.material + 1) % PALETTE.len(),
            _ => return,
        }
        self.refresh();
    }
    fn tick(&mut self, step: Tick<'_>) {
        // Bind an edit to the displayed revision before consuming newer snapshots.
        let action = step.input.pressed(Button::Interact).then(|| Command::Edit {
            version: self.state.snapshot.version,
            cell: (self.position() + self.heading).to_array(),
            block: if self.occupied() {
                0
            } else {
                self.material as u16 + 1
            },
        });
        self.receive();
        if self.closed {
            return;
        }
        if let Some(edit) = action {
            if self.waiting {
                self.controls[3].text = "等待服务器 · 请重试".into();
            } else {
                self.submit(Some(edit));
            }
            return;
        }
        if self.waiting {
            return;
        }
        let input = step.input;
        let m = input.movement();
        let vertical = input.axis(Button::Up, Button::Down);
        let delta = if vertical != 0. {
            IVec3::Y * vertical as i32
        } else if m.x.abs() > m.y.abs() && m.x.abs() > 0.4 {
            IVec3::X * m.x.signum() as i32
        } else if m.y.abs() > 0.4 {
            IVec3::NEG_Z * m.y.signum() as i32
        } else {
            IVec3::ZERO
        };
        let edge = [
            Button::Forward,
            Button::Back,
            Button::Right,
            Button::Left,
            Button::Up,
            Button::Down,
        ]
        .iter()
        .any(|key| input.pressed(*key));
        if delta != IVec3::ZERO && (edge || step.number.is_multiple_of(10)) {
            if delta.y == 0 && delta != self.heading {
                self.heading = delta;
                self.refresh();
            }
            self.submit(Some(Command::Step(delta.to_array())));
        } else if step.number.is_multiple_of(6) {
            self.submit(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peach_core::Input;
    #[test]
    fn two_windows_see_committed_geometry_and_materials() {
        let server = peach_net::Server::bind("127.0.0.1:0").unwrap();
        let addr = server.addr().to_string();
        let mut a = RoomView::connect("alice", &addr).unwrap();
        let mut b = RoomView::connect("bob", &addr).unwrap();
        let mut input = Input::default();
        input.edges.push((Button::Interact, true));
        a.tick(Tick {
            number: 1,
            input: &input,
        });
        let wait = |view: &mut RoomView| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while view.waiting && !view.closed && std::time::Instant::now() < end {
                view.receive();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(!view.closed && !view.waiting);
        };
        wait(&mut a);
        let old = b.geometry_revision();
        b.submit(None);
        wait(&mut b);
        assert!(a.occupied() && b.occupied());
        assert_eq!(a.state.snapshot, b.state.snapshot);
        assert_eq!(b.geometry_revision(), old + 1);
        b.tick(Tick {
            number: 1,
            input: &input,
        });
        wait(&mut b);
        assert!(!b.occupied());
        assert_eq!(b.state.snapshot.materials["bob"], 33);
    }
}
