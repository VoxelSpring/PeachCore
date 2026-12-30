# 桃核音频

游戏可以保留原有的 `play(&[Cue])` 短音效入口。需要同时播放环境声、界面音和位置音效时，在客户端初始化一次 `Output`，游戏运行期间持有它。模拟层只产生事件，输出设备的状态不影响玩法。

```rust
use peach_audio::{Bus, Clip, Output, Playback};

let output = Output::open()?;
let water = Clip::load("sounds/water.wav")?;
let voice = output.mixer().play(&water, Playback {
    bus: Bus::Ambience,
    looping: true,
    position: Some([4., 0., -1.]),
    radius: 12.,
    ..Playback::default()
});

// 每次相机更新时传入世界坐标（米）和水平转角（弧度）。
output.mixer().set_listener([0., 1.6, 0.], 0.);
output.mixer().set_bus_gain(Bus::Ambience, 0.4);

// 离开场景时停止该声部。
if let Some(id) = voice {
    output.mixer().stop(id);
}
```

## 使用约定

- `Clip::from_wav(bytes)` 或 `Clip::load(path)` 一次性解码 RIFF WAVE 整数 PCM，支持单声道或立体声，8 位无符号或 16 位小端有符号。素材从内存共享，调用方丢弃原句柄后仍能播完。请在取得混音器锁之前加载文件。
- `Mixer::play` 最多同时播放 64 个声部，满额时返回 `None`。使用 `set_position` 更新声源，`stop` 停止单个声部，`stop_bus` 停止整组。可选总线为 `Effects`、`Ambience`、`Ui`。总音量、总线和声部增益均限制在 0 到 1。
- 位置音效按距离线性衰减到指定半径，按相机右向调整左右声道。建议为位置音效使用单声道素材。未设置位置时保留原声道平衡。
- `Mixer::default().render(&mut frames)` 可以在任何平台离线输出 48 kHz、双声道、每声道 16 位有符号整数的采样帧。每次调用会覆盖整个 `&mut [[i16; 2]]`，采样相位跨调用连续。可用该接口接入其他设备后端。
- 设备输出仅在 Windows 实现，其他目标的 `Output::open()` 返回 `Unsupported`。Windows 后台线程维护三块各 10 毫秒的缓冲，已经提交的声音会在调音或停止后继续播放至缓冲耗尽。保持锁的时间应尽量短。设备故障导致线程结束时 `is_running()` 返回 `false`，可重新打开。释放 `Output` 后线程自行停止并释放设备。
- 旧的 `play(&[Cue])` 使用独立的 Windows 短音效通道，后续调用可能截断它的尾音。要让内置音效也受总线和空间位置控制，可用 `Clip::from_cues(&[Cue::Fire, Cue::Wood])` 预先生成并缓存素材，再交给混音器播放。
