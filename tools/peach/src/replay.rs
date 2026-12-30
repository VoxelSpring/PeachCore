use super::{LAMP, source};
use peach_client::{Game, Material, Result};
use peach_core::{Action, Button, Clock, HZ};
use range::{RangeGame, calibration};
use range_rules::{Impact, Surface};
use serde_json::{Value, json};
use sprout::Valley;
use std::time::Duration;

pub fn at(tick: u64) -> Duration {
    Duration::from_nanos((tick * 1_000_000_000).div_ceil(u64::from(HZ)))
}

pub fn lamp_snapshot(game: &Valley) -> Value {
    let lamp = game.lamp();
    let drawn = game.dynamic().iter().find(|o| o.key == lamp.key);
    json!({"object_key":lamp.key, "action_received":lamp.action_received,
        "hit_m": lamp.hit_m, "blocked_m":lamp.blocked_m, "lit":lamp.lit,
        "command_count":lamp.command_count, "toggle_count":lamp.toggle_count,
        "draw_lit": drawn.map(|o|o.body.material==Material::Unlit),
        "light":game.lights().iter().any(|l| l.key==lamp.key),
        "prompt":game.overlay().interact, "cues":game.sounds().iter().map(|cue|format!("{cue:?}")).collect::<Vec<_>>()})
}

fn number(value: &Value) -> Result<f32> {
    let v = value.as_f64().ok_or("expected a camera coordinate")? as f32;
    if !v.is_finite() {
        return Err("non-finite camera coordinate".into());
    }
    Ok(v)
}

fn tick_index(row: &Value) -> Result<u64> {
    Ok(row["tick"]
        .as_u64()
        .filter(|&i| i < 3600)
        .ok_or("expected tick in 0..3600")?)
}

/// Replay ordered edges through the same clock used by the window host.
pub fn lamp(case: &Value) -> Result<Value> {
    if case["schema"] != "peach.case/1"
        || case["scene"] != "taoxi/w1"
        || case["object_key"] != LAMP
        || case["initial"]["lit"] != true
    {
        return Err("expected peach.case/1, taoxi/w1 and the initially lit taoxi/lamp/west".into());
    }
    let mut world = Valley::default();
    let view = &case["camera"];
    let mut camera = world.camera();
    let coords = view["eye_m"].as_array().ok_or("missing eye_m")?;
    if coords.len() != 3 {
        return Err("expected three eye_m coordinates".into());
    }
    for (i, point) in coords.iter().enumerate() {
        camera.eye[i] = number(point)?;
    }
    camera.yaw = number(&view["yaw_rad"])?;
    camera.pitch = number(&view["pitch_rad"])?;
    world.set_view(camera);
    world.freeze_time(true);
    let mut clock = Clock::default();
    let mut end = 0;
    for event in case["actions"].as_array().ok_or("missing actions")? {
        let i = tick_index(event)?;
        end = end.max(i);
        if event["action"] != "interact" {
            return Err(format!("tick {i}: unsupported lamp action").into());
        }
        let down = event["down"].as_bool().ok_or("missing down boolean")?;
        clock.push(at(i), Action::Key(Button::Interact, down));
    }
    let expected = case["expect"]
        .as_array()
        .filter(|rows| !rows.is_empty())
        .ok_or("missing expectations")?;
    for row in expected {
        end = end.max(tick_index(row)?);
    }
    let mut difference = None;
    let mut trace = Vec::new();
    for i in 0..=end {
        clock.advance(at(i + 1), |step| world.tick(step));
        let mut state = lamp_snapshot(&world);
        state["tick"] = json!(i);
        for row in expected.iter().filter(|e| e["tick"] == i) {
            for (field, value) in row.as_object().ok_or("invalid expectation")? {
                let actual = state
                    .get(field)
                    .ok_or_else(|| format!("unknown field {field}"))?;
                if actual != value && difference.is_none() {
                    let stage = match field.as_str() {
                        "action_received" | "command_count" => "input",
                        "hit_m" | "blocked_m" => "query",
                        "draw_lit" | "prompt" | "light" => "render",
                        _ => "rules",
                    };
                    difference = Some(
                        json!({"tick":i,"object_key":LAMP,"stage":stage,"field":field,"expected":value,"actual":actual}),
                    );
                }
            }
        }
        trace.push(state);
    }
    Ok(
        json!({"schema":"peach.result/1","case":case["case"],"commit":source(),
        "status":if difference.is_some(){"failed"}else{"passed"},"first_difference":difference,"trace":trace}),
    )
}

pub fn impact(value: Option<Impact>) -> Value {
    let Some(hit) = value else {
        return Value::Null;
    };
    let object = match hit.surface {
        Surface::Wall(0) => "range/cover",
        Surface::Wall(_) => "range/hall",
        Surface::Target(_) => "range/target",
    };
    json!({"object_key":object,"distance_m":hit.hit.distance,"point_m":hit.hit.point.to_array(),"normal":hit.hit.normal.to_array()})
}

fn range_step(game: &RangeGame, tick: u64) -> Value {
    let events = game.events();
    let cues = events
        .sounds
        .iter()
        .map(|e| json!({"tick":e.tick,"ordinal":e.ordinal,"kind":format!("{:?}",e.kind)}))
        .collect::<Vec<_>>();
    json!({"tick":tick,"events":cues,"shot":events.shot.map(|shot|impact(shot.impact)),"ammo":game.training().rounds(),
        "phase":format!("{:?}",game.training().phase()),"eye_m":game.camera().eye.to_array(),
        "target_m":game.training().target_center().map(|p|p.to_array()), "hits":game.training().score().hits})
}

fn fire(fps: u64, burst: bool) -> Vec<Value> {
    let mut game = RangeGame::default();
    let mut clock = Clock::default();
    if burst {
        clock.push(at(0), Action::Key(Button::SwitchWeapon, true));
    }
    clock.push(at(0), Action::Key(Button::Primary, true));
    let mut trace = Vec::new();
    for n in 1..=fps {
        clock.advance(Duration::from_nanos(n * 1_000_000_000 / fps), |step| {
            let i = step.number;
            game.tick(step);
            trace.push(range_step(&game, i));
        });
    }
    trace
}

pub fn train(mut observe: impl FnMut(&RangeGame, u64) -> Result<()>) -> Result<Value> {
    let mut clock = Clock::default();
    let mut game = RangeGame::default();
    let mut trace = Vec::new();
    for i in 0..=194 {
        for action in calibration(i, &game) {
            clock.push(at(i), action);
        }
        if i == 194 {
            clock.push(at(i), Action::Key(Button::Retry, true));
        }
        clock.advance(at(i + 1), |step| game.tick(step));
        observe(&game, i)?;
        if !game.events().sounds.is_empty() || i == 194 {
            let mut row = range_step(&game, i);
            let score = game.training().score();
            row["shots"] = json!(score.shots);
            row["elapsed_ticks"] = json!(score.elapsed_ticks);
            row["accuracy_percent"] = json!(score.accuracy_percent());
            row["retried"] = json!(game.events().retried);
            trace.push(row);
        }
    }
    Ok(Value::Array(trace))
}

pub fn range() -> Result<Value> {
    let mut runs = Vec::new();
    for burst in [false, true] {
        let reference = fire(60, burst);
        for fps in [30, 60, 120] {
            let steps = fire(fps, burst);
            let shots: Vec<_> = steps.iter().filter(|s| !s["shot"].is_null()).collect();
            let count = if burst { 3 } else { 10 };
            if let Some(delta) = first_difference(&json!(reference), &json!(steps), "/trace") {
                return Ok(
                    json!({"status":"failed","fps":fps,"burst":burst,"first_difference":delta}),
                );
            }
            if steps.len() != 60
                || shots.len() != count
                || steps[59]["ammo"] != 30 - count
                || !shots
                    .iter()
                    .enumerate()
                    .all(|(i, s)| s["tick"] == i * 6 && s["shot"]["object_key"] == "range/cover")
            {
                return Ok(json!({"status":"failed","fps":fps,"burst":burst,"trace":steps}));
            }
            runs.push(json!({"fps":fps,"burst":burst,"steps":steps.len(),"shots":shots,"ammo":steps[59]["ammo"]}));
        }
    }
    let trace = train(|_, _| Ok(()))?;
    let last = trace.as_array().unwrap().iter().find(|s| s["tick"] == 193);
    let ok = last.is_some_and(|s| {
        s["hits"] == 4
            && s["shots"] == 5
            && s["accuracy_percent"] == 80
            && s["elapsed_ticks"] == 194
            && s["ammo"] == 27
    }) && trace
        .as_array()
        .unwrap()
        .last()
        .is_some_and(|s| s["retried"] == true && s["ammo"] == 30 && s["shots"] == 0);
    Ok(
        json!({"schema":"peach.result/1","case":"range.calibrate","commit":source(),
        "status":if ok{"passed"}else{"failed"},"cadences":runs,"calibration":trace}),
    )
}

/// First difference by array index or lexically ordered object key (JSON Pointer).
pub fn first_difference(a: &Value, b: &Value, path: &str) -> Option<Value> {
    if a == b {
        return None;
    }
    match (a, b) {
        (Value::Array(left), Value::Array(right)) => {
            for (i, (x, y)) in left.iter().zip(right).enumerate() {
                if let Some(delta) = first_difference(x, y, &format!("{path}/{i}")) {
                    return Some(delta);
                }
            }
            return Some(
                json!({"path":path,"expected_length":left.len(),"actual_length":right.len()}),
            );
        }
        (Value::Object(left), Value::Object(right)) => {
            for key in left
                .keys()
                .chain(right.keys())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let ptr = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
                match (left.get(key), right.get(key)) {
                    (Some(x), Some(y)) => {
                        if let Some(delta) = first_difference(x, y, &ptr) {
                            return Some(delta);
                        }
                    }
                    (x, y) => {
                        return Some(
                            json!({"path":ptr,"missing":if x.is_none(){"expected"}else{"actual"},"expected":x,"actual":y}),
                        );
                    }
                }
            }
        }
        _ => {}
    }
    Some(json!({"path":path,"expected":a,"actual":b}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamp_case_keeps_first_failure_and_diagnoses_bad_fields() {
        let mut case: Value = serde_json::from_str(crate::LAMP_CASE).unwrap();
        let pass = lamp(&case).unwrap();
        assert_eq!(pass["status"], "passed");
        assert_eq!(pass["trace"][29]["command_count"], 1);
        case["expect"][0]["draw_lit"] = json!(true);
        let failure = lamp(&case).unwrap();
        assert_eq!(failure["first_difference"]["stage"], "render");
        assert_eq!(failure["first_difference"]["tick"], 0);
        case["expect"][0]["bogus"] = Value::Null;
        assert!(lamp(&case).is_err());
    }

    #[test]
    fn diff_distinguishes_missing_fields_from_explicit_null() {
        let delta = first_difference(&json!([{"a/b":null}]), &json!([{}]), "").unwrap();
        assert_eq!(delta["path"], "/0/a~1b");
        assert_eq!(delta["missing"], "actual");
    }
}
