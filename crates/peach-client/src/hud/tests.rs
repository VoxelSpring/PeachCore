use super::*;
use crate::Results;

#[test]
fn settings_capture_taps_and_slider_stays_in_bounds() {
    for (w, h) in [(1280, 720), (1600, 720), (320, 640)] {
        let extent = Hud::extent(w, h);
        let mut ui = Hud {
            paused: true,
            ..Hud::default()
        };
        assert_eq!(ui.control(Vec2::ZERO, extent), Control::Ignore);
        assert_eq!(
            ui.control(extent * 0.5 + Vec2::new(56., 59.), extent),
            Control::Menu
        );
        ui.slider(-10., extent);
        assert_eq!(ui.sensitivity, 0.5);
        ui.slider(extent.x + 10., extent);
        assert_eq!(ui.sensitivity, 1.5);
        assert!(ui.instances(extent).len() <= 2048);
    }
}

#[test]
fn interaction_replaces_the_prompt_and_follows_visibility() {
    let extent = Hud::extent(1280, 720);
    let mut ui = Hud::default();
    let action = extent - Vec2::new(80., 66.);
    assert_eq!(ui.control(action, extent), Control::Look);
    for verb in ["熄灭", "点亮"] {
        ui.overlay.interact = Some(verb);
        assert!(ui.layout_json(1280, 720).contains(&format!("F  {verb}")));
        ui.touch = true;
        assert_eq!(
            ui.control(action, extent),
            Control::Action(Button::Interact)
        );
        ui.paused = true;
        assert_eq!(ui.control(action, extent), Control::Ignore);
        assert!(!ui.layout_json(1280, 720).contains(verb));
        ui.paused = false;
        ui.touch = false;
    }
    ui.overlay.interact = None;
    ui.touch = true;
    assert_eq!(ui.control(action, extent), Control::Look);
}

#[test]
fn safe_hotspots_match_the_painted_layout_and_never_overlap() {
    let mut ui = Hud {
        touch: true,
        ui_scale: 1.25,
        ..Hud::default()
    };
    for (w, h) in [
        (320, 640),
        (1024, 768),
        (1280, 720),
        (1600, 720),
        (1920, 1080),
    ] {
        let size = Hud::extent(w, h);
        for insets in [[0.; 4], [18., 8., 10., 12.]] {
            ui.safe_insets = insets;
            let area = ui.area(size);
            for mode in 0..4 {
                ui.paused = mode == 2;
                ui.first_person = mode != 0;
                ui.overlay = Overlay {
                    interact: (mode == 0).then_some("点亮"),
                    objective: "绕过掩体 命中固定靶",
                    weapon: "三连发",
                    ammo: Some(30),
                    results: (mode == 3).then_some(Results::default()),
                    ..Overlay::default()
                };
                let report = ui.layout_json(w, h);
                assert!(report.contains(r#""overlaps":[]"#), "{report}");
                assert!(report.contains(r#""missing_glyphs":[]"#), "{report}");
                for node in ui.layout(size) {
                    if node.kind == layout::Kind::Reticle {
                        assert_eq!(node.center, size * 0.5);
                    }
                    if let Some(action) = node.action {
                        assert_eq!(ui.control(node.center, size), action);
                        assert!(node.size.min_element() >= 48.);
                        assert!((node.center - node.size * 0.5).cmpge(area.min).all());
                        assert!((node.center + node.size * 0.5).cmple(area.max).all());
                    }
                }
            }
        }
    }
}

#[test]
fn keyboard_settings_round_trip_and_reject_damaged_records_atomically() {
    let mut ui = Hud {
        paused: true,
        ..Hud::default()
    };
    assert_eq!(ui.focused(), Control::Slider);
    ui.adjust(true);
    for action in [Control::Quality, Control::Motion, Control::Scale] {
        ui.navigate(false);
        assert_eq!(ui.focused(), action);
        ui.activate(action);
    }
    ui.select(Control::Slider);
    ui.navigate(true);
    assert_eq!(ui.focused(), Control::Exit);
    ui.reset_focus();
    assert_eq!(ui.focused(), Control::Slider);
    let record = ui.encode_settings();
    let mut restored = Hud::default();
    assert!(restored.apply_settings(&record));
    assert_eq!(record, restored.encode_settings());
    assert!(restored.low_quality && restored.reduced_motion);
    assert!(restored.ui_scale > 1. && restored.sensitivity > 1.);
    assert!(!restored.paused);
    for broken in [
        "",
        "peach.settings/1 NaN false false 1",
        "peach.settings/1 1 false false 0",
        "peach.settings/2 1 false false 1",
        "peach.settings/1 1 false false 1 extra",
    ] {
        assert!(!restored.apply_settings(broken));
        assert_eq!(record, restored.encode_settings());
    }
}

#[test]
fn ammo_reload_feedback_and_calibration_results_use_game_values() {
    let mut ui = Hud {
        first_person: true,
        overlay: Overlay {
            objective: "命中移动靶",
            progress: Some((2, 3)),
            ammo: Some(27),
            weapon: "自动",
            ..Overlay::default()
        },
        ..Hud::default()
    };
    let size = Hud::extent(1280, 720);
    let report = ui.layout_json(1280, 720);
    assert!(report.contains("2/3") && report.contains("27 / 30"));
    let ordinary = ui.instances(size).len();
    ui.overlay.hit_marker = true;
    assert!(ui.instances(size).len() > ordinary);
    ui.overlay.reload_left = 45;
    ui.overlay.reload_total = 90;
    assert!(ui.layout_json(1280, 720).contains("换弹"));
    ui.overlay.results = Some(Results {
        hits: 4,
        shots: 5,
        elapsed_ticks: 194,
    });
    assert_eq!(ui.focused(), Control::Action(Button::Retry));
    let report = ui.layout_json(1280, 720);
    for expected in ["命中 4", "发射 5", "80%", "3.23 秒", "重试"] {
        assert!(report.contains(expected), "{report}");
    }
    assert_eq!(ui.control(Vec2::ZERO, size), Control::Ignore);
    ui.overlay.results = Some(Results::default());
    assert!(ui.layout_json(1280, 720).contains("未射击"));
}

#[test]
fn font_diagnostics_and_calibration_chart_are_unambiguous() {
    for c in "桃溪 · 设置 / 灵敏度 100% / 30 发 / ×12 换弹 启动轨道 熄灭 点击开始".chars()
    {
        assert!(font::glyph(c).is_some(), "{c}");
    }
    let mut ui = Hud::default();
    ui.overlay.interact = Some("\"\n雪");
    let report = ui.layout_json(1280, 720);
    assert!(report.contains(r#"\"\n雪"#));
    assert!(report.contains(r#""missing_glyphs":["\"","雪"]"#));
    ui.color_chart = true;
    let size = Hud::extent(1280, 720);
    let swatches = ui.instances(size);
    assert_eq!(swatches.len(), SWATCHES.len());
    for (item, rgb) in swatches.iter().zip(SWATCHES) {
        assert_eq!(item.color, crate::gpu::linear(rgb, 1.));
    }
}
