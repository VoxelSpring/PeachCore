use super::*;
use crate::Results;
use crate::ui::Widget;
use crate::ui::WidgetIcon;
use font::{
    Face::{Body, Bold},
    GlyphAtlas,
};

#[test]
fn custom_layout_and_pixels_share_safe_bounds_modal_priority_and_ids() {
    let mut hud = Hud {
        safe_insets: [12., 8., 4., 2.],
        ..Hud::default()
    };
    let size = Hud::extent(1280, 720);
    let widgets = [
        Widget::button("bag", "背包"),
        Widget::button("bag", "重复"),
        Widget::slider("vol\"ume", "音量", 0.25).place([1., 1.], [-8., -8.], [160., 48.]),
        Widget::label("info", format!("库存 {}", 3)).place([0.; 2], [16., 130.], [128., 48.]),
    ];
    let report = hud.layout_with_widgets_json(1280, 720, &widgets);
    assert!(
        report.contains(r#""id":"ui/bag","role":"button","label":"背包","bounds":[28,80,144,48]"#)
    );
    assert!(report.contains(r#""id":"ui/vol\"ume""#));
    assert!(report.contains(r#""value":0.25"#));
    assert!(!report.contains("重复"));
    assert_eq!(
        hud.control(Vec2::new(100., 104.), size, &widgets),
        Control::Click("bag")
    );
    assert_eq!(
        hud.control(Vec2::new(548., 326.), size, &widgets),
        Control::Drag("vol\"ume")
    );
    let mut atlas = GlyphAtlas::default();
    let items = hud.instances(size, 2., &mut atlas, &widgets);
    assert!(items.iter().any(|i| i.center == [100., 104., 0., 3.]));
    assert!(items.iter().any(|i| i.center == [514., 337., 0., 3.]));
    hud.paused = true;
    assert_eq!(
        hud.layout_with_widgets_json(1280, 720, &widgets),
        hud.layout_json(1280, 720)
    );
    assert_eq!(
        hud.control(Vec2::new(100., 104.), size, &widgets),
        Control::Ignore
    );
}

#[test]
fn illustrated_tiles_keep_input_bounds_and_report_selection_and_secondary_text() {
    let hud = Hud::default();
    let size = Hud::extent(1280, 720);
    let plain = Widget::button("tile", "青石").place([0.; 2], [160., 130.], [96., 88.]);
    let styled = plain
        .clone()
        .icon(WidgetIcon::Cube {
            top: [190, 205, 211],
            left: [95, 123, 135],
            right: [133, 159, 169],
        })
        .detail("0 / 999")
        .selected(true)
        .muted(true)
        .shortcut("Q");
    let point = Vec2::new(208., 174.);
    assert_eq!(hud.control(point, size, &[plain]), Control::Click("tile"));
    assert_eq!(
        hud.control(point, size, std::slice::from_ref(&styled)),
        Control::Click("tile")
    );
    let report = hud.layout_with_widgets_json(1280, 720, std::slice::from_ref(&styled));
    assert!(report.contains(r#""label":"青石""#));
    assert!(report.contains(r#""selected":true,"muted":true,"icon":"cube","detail":"0 / 999""#));
    assert!(report.contains(r#""missing_glyphs":[]"#));
    let missing = Widget::button("missing", "青石").detail("\u{10ffff}");
    assert!(
        hud.layout_with_widgets_json(1280, 720, &[missing])
            .contains(&format!(r#""missing_glyphs":["{}"]"#, '\u{10ffff}'))
    );
}

#[test]
fn icon_faces_are_bounded_hud_geometry_in_compact_and_wide_tiles() {
    let hud = Hud::default();
    let size = Hud::extent(1280, 720);
    let faces = [[194, 213, 221], [82, 116, 133], [128, 161, 178]];
    for dimensions in [[48., 48.], [96., 88.], [270., 64.]] {
        let tile = Widget::button("tile", "青石")
            .icon(WidgetIcon::Cube {
                top: faces[0],
                left: faces[1],
                right: faces[2],
            })
            .detail("999")
            .place([0.; 2], [160., 130.], dimensions);
        let (center, bounds) = tile.bounds(Vec2::ZERO, size);
        let instances = hud.instances(size, 2., &mut GlyphAtlas::default(), &[tile]);
        for color in faces {
            let face = instances
                .iter()
                .filter(|i| i.color == crate::gpu::linear(color, 1.))
                .collect::<Vec<_>>();
            assert!(!face.is_empty());
            for strip in face {
                assert_eq!(strip.center[3], 3.);
                let offset = (Vec2::new(strip.center[0], strip.center[1]) - center).abs();
                assert!(
                    (offset + Vec2::new(strip.size[0], strip.size[1]) * 0.5)
                        .cmple(bounds * 0.5)
                        .all()
                );
            }
        }
        assert!(instances.len() < 512);
    }
}

#[test]
fn pointer_panels_hide_world_reticle_and_recapture_hint_without_hiding_widgets() {
    let mut hud = Hud {
        first_person: true,
        cursor_free: true,
        pointer_ui: true,
        ..Hud::default()
    };
    let widgets = [Widget::button("panel", "背包").place([0.5; 2], [0.; 2], [160., 80.])];
    let size = Hud::extent(1280, 720);
    let report = hud.layout_with_widgets_json(1280, 720, &widgets);
    assert!(!report.contains(r#""id":"reticle""#));
    assert!(!report.contains(r#""id":"capture""#));
    assert!(report.contains(r#""id":"ui/panel""#));
    assert_eq!(
        hud.control(size * 0.5, size, &widgets),
        Control::Click("panel")
    );
    hud.pointer_ui = false;
    let resumed = hud.layout_with_widgets_json(1280, 720, &widgets);
    assert!(resumed.contains(r#""id":"reticle""#));
    assert!(resumed.contains(r#""id":"capture""#));
    hud.touch = true;
    hud.pointer_ui = true;
    let touch = hud.layout_with_widgets_json(1280, 720, &widgets);
    assert!(!touch.contains(r#""id":"stick""#));
    assert!(!touch.contains(r#""id":"primary""#));
    assert!(touch.contains(r#""id":"menu""#));
}

#[test]
fn settings_capture_taps_and_slider_stays_in_bounds() {
    for (w, h) in [(1280, 720), (1600, 720), (320, 640)] {
        let extent = Hud::extent(w, h);
        let mut ui = Hud {
            paused: true,
            ..Hud::default()
        };
        assert_eq!(ui.control(Vec2::ZERO, extent, &[]), Control::Ignore);
        assert_eq!(
            ui.control(extent * 0.5 + Vec2::new(56., 59.), extent, &[]),
            Control::Menu
        );
        ui.slider(-10., extent);
        assert_eq!(ui.sensitivity, 0.5);
        ui.slider(extent.x + 10., extent);
        assert_eq!(ui.sensitivity, 1.5);
        assert!(
            ui.instances(extent, w as f32 / extent.x, &mut GlyphAtlas::default(), &[])
                .len()
                <= 64
        );
    }
}

#[test]
fn interaction_replaces_the_prompt_and_follows_visibility() {
    let extent = Hud::extent(1280, 720);
    let mut ui = Hud::default();
    let action = extent - Vec2::new(80., 66.);
    assert_eq!(ui.control(action, extent, &[]), Control::Look);
    for verb in ["熄灭", "点亮"] {
        ui.overlay.interact = Some(verb);
        assert!(ui.layout_json(1280, 720).contains(&format!("F  {verb}")));
        ui.touch = true;
        assert_eq!(
            ui.control(action, extent, &[]),
            Control::Action(Button::Interact)
        );
        ui.paused = true;
        assert_eq!(ui.control(action, extent, &[]), Control::Ignore);
        assert!(!ui.layout_json(1280, 720).contains(verb));
        ui.paused = false;
        ui.touch = false;
    }
    ui.overlay.interact = None;
    ui.touch = true;
    assert_eq!(ui.control(action, extent, &[]), Control::Look);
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
                        assert_eq!(ui.control(node.center, size, &[]), action);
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
    for action in [
        Control::Quality,
        Control::Motion,
        Control::Scale,
        Control::FrameRate,
    ] {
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
    assert_eq!(restored.frame_rate, FrameRate::Fps60);
    assert!(!restored.paused);
    for broken in [
        "",
        "peach.settings/1 NaN false false 1",
        "peach.settings/1 1 false false 0",
        "peach.settings/2 1 false false 1",
        "peach.settings/1 1 false false 1 extra",
        "peach.settings/2 1 false false 1 90",
        "peach.settings/2 1 false false 1 120 extra",
    ] {
        assert!(!restored.apply_settings(broken));
        assert_eq!(record, restored.encode_settings());
    }
    assert!(restored.apply_settings("peach.settings/1 1.25 true false 1.125"));
    assert_eq!(restored.frame_rate, FrameRate::Fps120);
    assert_eq!(restored.sensitivity, 1.25);
    restored.paused = true;
    restored.select(Control::FrameRate);
    restored.adjust(false);
    assert_eq!(restored.frame_rate, FrameRate::Fps60);
    restored.adjust(true);
    assert_eq!(restored.frame_rate, FrameRate::Fps120);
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
    let mut atlas = GlyphAtlas::default();
    let ordinary = ui.instances(size, 2., &mut atlas, &[]).len();
    ui.overlay.hit_marker = true;
    assert!(ui.instances(size, 2., &mut atlas, &[]).len() > ordinary);
    assert!(atlas.uploads.is_empty());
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
    assert_eq!(ui.control(Vec2::ZERO, size, &[]), Control::Ignore);
    ui.overlay.results = Some(Results::default());
    assert!(ui.layout_json(1280, 720).contains("未射击"));
}

#[test]
fn font_diagnostics_and_calibration_chart_are_unambiguous() {
    for c in "桃溪 · 设置 / 灵敏度 100% / 30 发 / ×12 换弹 启动轨道 熄灭 点击开始".chars()
    {
        assert!(font::supports(c), "{c}");
    }
    let mut ui = Hud::default();
    ui.overlay.interact = Some("\"\n雪🦀𪚥");
    let report = ui.layout_json(1280, 720);
    assert!(report.contains(r#"\"\n雪"#));
    assert!(report.contains(r#""missing_glyphs":["𪚥"]"#));
    assert!(report.contains(r#""font":"source-han-sans-sc/2.005""#));
    assert!(report.contains(r#""fallback":"noto-emoji/3.002""#));
    let mut atlas = GlyphAtlas::default();
    let fallback = atlas.mask(Body, '𪚥', 32).unwrap();
    assert_eq!(fallback.origin, atlas.mask(Body, '□', 32).unwrap().origin);
    // A thin outline may cover only parts of pixels. Check the ink and hollow center.
    let square = &atlas.uploads[0];
    assert!(square.coverage.iter().filter(|&&v| v > 100).count() > 50);
    assert_eq!(
        square.coverage[((square.height / 2) * square.width + square.width / 2) as usize],
        0
    );
    ui.color_chart = true;
    let size = Hud::extent(1280, 720);
    let swatches = ui.instances(size, 2., &mut atlas, &[]);
    assert!(atlas.uploads.is_empty());
    assert_eq!(swatches.len(), SWATCHES.len());
    for (item, rgb) in swatches.iter().zip(SWATCHES) {
        assert_eq!(item.color, crate::gpu::linear(rgb, 1.));
    }
}

#[test]
fn player_text_uses_the_full_cjk_face_and_emoji_fallback() {
    for c in '\u{4e00}'..='\u{9fff}' {
        assert!(font::supports(c), "{c}");
    }
    let mut atlas = GlyphAtlas::default();
    let sample = String::from("王喆龘龍𠮷𰻞麵櫻桃溪한글カナABC🍑😀🦀");
    let mut origins = std::collections::HashSet::new();
    for c in sample.chars() {
        assert!(font::supports(c), "{c}");
        let glyph = atlas.mask(Body, c, 32).unwrap();
        assert!(origins.insert(glyph.origin), "{c}");
        assert!(
            atlas
                .uploads
                .last()
                .unwrap()
                .coverage
                .iter()
                .any(|&v| v > 100),
            "{c}"
        );
    }
}

#[test]
fn changing_player_text_recycles_atlas_cells_without_overwriting_visible_glyphs() {
    let mut atlas = GlyphAtlas::default();
    let mut last = None;
    for page in 0..12 {
        atlas.begin_frame();
        let anchor = atlas.mask(Body, '桃', 32).unwrap().origin;
        if let Some(previous) = last {
            assert_eq!(anchor, previous);
        }
        last = Some(anchor);
        let mut cells = std::collections::HashSet::from([anchor]);
        for index in 0..32 {
            let c = char::from_u32(0x4e00 + page * 32 + index).unwrap();
            assert!(cells.insert(atlas.mask(Body, c, 32).unwrap().origin));
        }
    }
}

#[test]
fn font_metrics_keep_numbers_stable_and_wrap_at_readable_boundaries() {
    for weight in [Body, Bold] {
        for digit in '0'..='9' {
            assert_eq!(weight.advance(digit), weight.advance('0'));
        }
        assert!(weight.width("III") < weight.width("WWW"));
        assert_eq!(weight.width("11.11"), weight.width("88.88"));
    }
    assert_eq!(font::wrap("桃溪西侧桥灯", 4.), ("桃溪西侧", "桥灯"));
    assert_eq!(
        font::wrap("Peach Core", Body.width("Peach C")),
        ("Peach", "Core")
    );
    assert_eq!(font::wrap("画质\n高", 8.), ("画质", "高"));
}

#[test]
fn atlas_caches_antialiased_masks_by_face_and_physical_size() {
    let mut atlas = GlyphAtlas::default();
    let body = atlas.mask(Body, '敏', 32).unwrap();
    let bold = atlas.mask(Bold, '敏', 32).unwrap();
    let larger = atlas.mask(Body, '敏', 40).unwrap();
    assert_ne!(body.origin, bold.origin);
    assert_ne!(body.origin, larger.origin);
    assert!(larger.size.y > body.size.y);
    let ink = |i: usize| {
        atlas.uploads[i]
            .coverage
            .iter()
            .map(|&v| u32::from(v))
            .sum::<u32>()
    };
    assert!(ink(1) > ink(0));
    assert!(
        atlas.uploads[0]
            .coverage
            .iter()
            .filter(|&&v| (1..255).contains(&v))
            .count()
            > 30
    );
    atlas.begin_frame();
    assert_eq!(body.origin, atlas.mask(Body, '敏', 32).unwrap().origin);
    assert!(atlas.uploads.is_empty());
}

#[test]
fn menus_snap_to_device_pixels_and_reuse_each_visible_glyph() {
    let mut atlas = GlyphAtlas::default();
    for (w, h) in [(320, 640), (960, 540), (1280, 720), (1920, 1080)] {
        let size = Hud::extent(w, h);
        let density = w as f32 / size.x;
        for ui_scale in SCALES {
            let ui = Hud {
                paused: true,
                ui_scale,
                ..Hud::default()
            };
            let visible = ui
                .layout(size)
                .iter()
                .flat_map(|node| node.label.chars())
                .filter(|c| !c.is_whitespace())
                .count();
            let items = ui.instances(size, density, &mut atlas, &[]);
            let glyphs = items.iter().filter(|g| g.center[3] == 11.);
            assert_eq!(glyphs.clone().count(), visible);
            for glyph in glyphs {
                for axis in 0..2 {
                    let start = (glyph.center[axis] - glyph.size[axis] * 0.5) * density;
                    assert!((start - start.round()).abs() < 0.001);
                }
            }
            assert!(ui.instances(size, density, &mut atlas, &[]) == items);
            assert!(atlas.uploads.is_empty());
        }
    }
}
