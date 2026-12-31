"""Verify the W1–W3 DX12 readbacks and retain evidence even on failure."""
import json
from statistics import mean

from check_frames import HEIGHT, ROOT, expect_rgb, read, verify, write_png


def report(name):
    return json.loads((ROOT / f"{name}.json").read_text(encoding="utf-8-sig"))


def rgba(name):
    return (ROOT / f"{name}.rgba").read_bytes()


def controls(name):
    return {c["id"]: c for c in report(name)["layout"]["controls"]}


def typography():
    # Headings are centered on an opaque, single-color panel. Count both the
    # solid strokes and the partial coverage at their edges after compositing.
    headings = {}
    for name in ("settings", "settings-touch", "settings-large", "settings-touch-large",
                 "range-results", "range-results-touch"):
        heading = "settings" if name.startswith("settings") else "results"
        x, y, w, h = controls(name)[heading]["bounds"]
        data = rgba(name)
        width = report(name)["layout"]["width"]
        reds = [data[(row * width + col) * 4] for row in range(round(2*y), round(2*(y+h)))
                for col in range(round(2*x), round(2*(x+w)))]
        solid = sum(v >= 245 for v in reds)
        edge = sum(45 < v < 230 for v in reds)
        assert solid > 300 and edge > 100 and len(set(reds)) > 40, (name, solid, edge)
        headings[name] = {"solid": solid, "edge": edge}
    for name in ("settings", "settings-touch"):
        assert headings[name + "-large"]["solid"] > headings[name]["solid"] * 1.25
    assert headings["settings"] == headings["settings-touch"]
    assert headings["settings-large"] == headings["settings-touch-large"]
    assert headings["range-results"] == headings["range-results-touch"]
    for first, repeat in [("lamp-after", "lamp-held"), ("water-paused", "water-paused-repeat")]:
        assert report(first)["stats"]["glyph_uploads"] == report(repeat)["stats"]["glyph_uploads"] > 0
    assert report("lamp-rebuilt")["stats"]["glyph_uploads"] > 0
    assert controls("player-text")["objective"]["label"] == "王喆的招牌 · 龘龍𰻞麵\n𠮷野 桜 한글 Hello 🍑"
    frame = rgba("player-text")
    for y in (48, 82):
        assert sum(frame[(row*1280+x)*4] > 220 for row in range(y, y+28)
                   for x in range(58, 515)) > 300, "missing line of player text"
    return headings


def delta(on, off, bounds):
    """Mean brightness change in a 1280×720 reference rectangle, in sRGB codes."""
    x0, y0, x1, y1 = bounds
    return mean(on[p] - off[p] for y in range(y0, y1) for x in range(x0, x1)
                for p in range((y * 1280 + x) * 4, (y * 1280 + x) * 4 + 3))


def bridge():
    states = report("state")["trace"]
    assert len(states) == 33
    for n, row in enumerate(states):
        lit = n in (0, 32)
        assert row["object_key"] == "taoxi/lamp/west"
        assert row["lit"] == row["draw_lit"] == row["light"] == lit, row
        assert abs(row["hit_m"] - 2.33) < 1e-5 and row["blocked_m"] is None, row
        assert row["prompt"] == ("熄灭" if lit else "点亮"), row
        assert row["command_count"] == row["toggle_count"] == (n > 0) + (n == 32), row
        assert row["action_received"] == (n in (1, 32)), row
        assert row["cues"] == {1: ["Off"], 32: ["On"]}.get(n, []), row
    for name, verb in [("lamp-before", "熄灭"), ("lamp-after", "点亮"),
                       ("lamp-touch-on", "熄灭"), ("lamp-touch-off", "点亮")]:
        prompt = controls(name)["interact"]
        assert prompt["label"].endswith(verb)
        assert prompt["interactive"] == ("touch" in name)
    on, off = rgba("lamp-before"), rgba("lamp-after")
    assert on == rgba("lamp-restored"), "restored lamp changed unrelated pixels"
    assert off == rgba("lamp-held") == rgba("lamp-rebuilt"), "off state changed across redraw or rebuild"
    before, after, held, rebuilt = [report(f"lamp-{n}")["stats"] for n in ("before", "after", "held", "rebuilt")]
    assert before["static_uploads"] == after["static_uploads"] == held["static_uploads"] == 1
    assert before["static_bytes"] == after["static_bytes"] == held["static_bytes"] > 0
    assert after["dynamic_uploads"] == before["dynamic_uploads"] + 1 == held["dynamic_uploads"]
    assert rebuilt["frame"] == rebuilt["static_uploads"] == 1
    diff = bytearray(len(on))
    for p in range(0, len(on), 4):
        diff[p:p+3] = bytes(min(255, abs(on[c] - off[c]) * 3) for c in range(p, p+3))
        diff[p+3] = 255
    write_png("lamp-diff", diff, 1280)
    wide_on, wide_off = rgba("bridge-on"), rgba("bridge-off")
    # Fixed B camera. Keep the reticle and the text below it out of both patches.
    result = {"wick": delta(on, off, (607, 310, 672, 343)),
              "rail": delta(on, off, (750, 446, 793, 464)),
              "east_control": delta(wide_on, wide_off, (815, 311, 828, 333)),
              "west_control": delta(wide_on, wide_off, (452, 311, 465, 333)),
              "static_reuploads": after["static_uploads"] - before["static_uploads"],
              "instance_update_bytes": after["dynamic_bytes"] - before["dynamic_bytes"]}
    print("W1", result)
    assert result["wick"] > 24 and result["rail"] > 4, result
    assert result["west_control"] > 12 and abs(result["east_control"]) < 0.1, result
    assert wide_on[:1280 * 4 * 160] == wide_off[:1280 * 4 * 160], "sky changed with lamp"
    assert abs(delta(on, rgba("paper-plum"), (606, 307, 670, 340))) > 2, "lamp paper unchanged"
    return result


def view_name(view, quality, mode, width):
    if view == "A" and quality == "high" and (mode, width) in [("desktop", 1280), ("touch", 1600)]:
        return mode
    return f"valley-{view}-{quality}-{mode}-{width}"


def valley():
    crops = {}
    for width in [1280, 1600]:
        chart = read(f"swatches-{width}", width)
        for i, color in enumerate([(0, 0, 0), (32, 32, 32), (128, 128, 128), (255, 255, 255),
                                   (24, 54, 58), (255, 147, 111)]):
            expect_rgb(chart, width * (2*i + 1) // 12, HEIGHT // 2, color, f"chart {i}")
    for view in "ABCD":
        for quality in ["high", "low"]:
            for mode in ["desktop", "touch"]:
                names = [view_name(view, quality, mode, w) for w in (1280, 1600)]
                for name in names:
                    data = report(name)
                    assert data["layout"]["touch"] == (mode == "touch")
                    assert data["layout"]["low_quality"] == (quality == "low")
                    assert ("interact" in controls(name)) == (view == "B"), name
                    assert ("stick" in controls(name)) == (mode == "touch")
                    if mode == "desktop":
                        assert len(set(rgba(name + "-depth")[::4])) > 8, name
                a, b = map(rgba, names)
                # Same world projection, centered crop away from touch controls.
                close = 0
                total = 0
                for y in range(12, 708, 8):
                    for x in range(300, 980, 8):
                        i, j = (y*1280+x)*4, (y*1600+x+160)*4
                        close += max(abs(a[i+k] - b[j+k]) for k in range(3)) <= 3
                        total += 1
                crops[f"{view}-{quality}-{mode}"] = close / total
                assert close / total > 0.98, (names, close / total)
    assert rgba("water-0") != rgba("water-30") != rgba("water-60")
    assert rgba("water-paused") == rgba("water-paused-repeat")
    assert rgba("water-60") == rgba("water-resumed") != rgba("water-strafe")
    assert [report(f"water-{step}")["time_s"] for step in [0, 30, 60]] == [0, 0.5, 1]
    for name in ["settings", "settings-touch"]:
        nodes = controls(name)
        assert nodes["sensitivity"]["focused"]
        assert {"quality", "motion", "scale", "reset", "resume", "exit"} <= nodes.keys()
    print(f"W2 worst common crop within 3/255: {min(crops.values()):.3%}")
    return crops


def shooting():
    trace = report("range-steps")
    shots = [s for s in trace if s["shot"]]
    assert [s["tick"] for s in shots] == [0, 60, 181, 187, 193]
    assert shots[0]["shot"]["object_key"] == "range/cover"
    assert abs(shots[0]["shot"]["distance_m"] - 4) < 1e-5
    assert all(s["shot"]["object_key"] == "range/target" for s in shots[1:])
    assert (shots[-1]["ammo"], shots[-1]["hits"], shots[-1]["accuracy_percent"], shots[-1]["elapsed_ticks"]) == (27, 4, 80, 194)
    assert trace[-1]["retried"] and trace[-1]["ammo"] == 30
    assert rgba("range-spawn") == rgba("range-retry")
    assert rgba("range-cover") != rgba("range-spawn")
    assert rgba("range-aim") != rgba("range-hit")
    assert "换弹" in controls("range-reload")["ammo"]["label"]
    assert {"primary", "secondary", "jump", "reload", "switch"} <= controls("range-aim-touch").keys()
    for name in ("range-results", "range-results-touch"):
        result = controls(name)
        assert "80%" in result["accuracy"]["label"] and result["retry"]["focused"]
    result = report("range-replay")
    assert result["status"] == "passed" and result["calibration"] == trace
    assert len(result["cadences"]) == 6
    for row in result["cadences"]:
        assert row["steps"] == 60 and row["ammo"] == (27 if row["burst"] else 20)
        assert [s["tick"] for s in row["shots"]] == list(range(0, 18 if row["burst"] else 60, 6))
    print("W3 calibrated five shots in 194 ticks, retry restored initial frame")
    return shots[-1]


def sandbox():
    assert {"ui/material", "ui/save"} <= controls("sandbox-spawn").keys()
    assert controls("sandbox-spawn")["ui/material"]["label"] == "Q  青石"
    assert controls("sandbox-touch")["ui/material"]["label"] == "青石"
    assert controls("sandbox-touch")["ui/save"]["label"] == "未保存"
    assert "左键" not in controls("sandbox-touch")["objective"]["label"]
    assert controls("sandbox-touch")["primary"]["label"] == "拆除"
    assert controls("sandbox-touch")["secondary"]["label"] == "放置"
    before = rgba("sandbox-before-depth")
    placed = rgba("sandbox-placed-depth")
    assert before == rgba("sandbox-removed-depth"), "removal left a stale surface"
    nearer = sum(a > b for a, b in zip(before[::4], placed[::4]))
    assert nearer > 500, "placed block missing from depth buffer"
    return {"nearer_pixels": nearer}


def material_packs():
    legacy = rgba("pack-legacy")
    assert legacy == rgba("pack-restored"), "disabling the pack did not restore the original frame"
    assert rgba("pack-candy") == rgba("pack-repeat"), "unchanged pack changed across redraw"
    assert rgba("pack-custom") == rgba("pack-rebuilt"), "device recreation lost the custom pack"
    depth = rgba("pack-legacy-depth")
    images = [legacy]
    for i, pack in enumerate(["classic", "ink", "candy"], 1):
        name = f"pack-{pack}"
        assert rgba(name + "-depth") == depth, "pack replacement changed world depth"
        frame = rgba(name)
        # Ignore widgets and compare only the world below them.
        assert sum(a != b for a, b in zip(frame[1280*200*4::4], images[-1][1280*200*4::4])) > 5000, name
        images.append(frame)
        info = report(name)
        assert info["material_pack"]["id"] == pack
        assert info["stats"]["material_uploads"] == i
        assert info["stats"]["static_uploads"] == 1, "pack replacement reuploaded geometry"
    assert report("pack-repeat")["stats"]["material_uploads"] == 3
    assert report("pack-custom")["stats"]["material_uploads"] == 4
    assert rgba("pack-custom") != rgba("pack-candy"), "same-id custom texture was not uploaded"
    assert report("pack-rebuilt")["stats"]["material_uploads"] == 1
    return {"packs": 3, "geometry_uploads": 1, "same_id_replacement": True, "device_recovery": True}


def main():
    frames = []
    for path in sorted(ROOT.glob("*.rgba")):
        name = path.stem.removesuffix("-depth")
        data = report(name)
        layout = data["layout"]
        read(path.stem, layout["width"])
        if name == path.stem:
            frames.append(data)
    outcome = {"status": "running", "frames": len(frames)}
    stage = "W2 layout"
    try:
        for frame in frames:
            ui = frame["layout"]
            assert ui["font"] == "source-han-sans-sc/2.005" and ui["fallback"] == "noto-emoji/3.002", frame["name"]
            assert not ui["missing_glyphs"] and not ui["overlaps"], (frame["name"], ui)
            for control in ui["controls"]:
                x, y, w, h = control["bounds"]
                if control["interactive"]:
                    assert min(w, h) >= 48 and min(x, y) >= 0, control
                    assert x+w <= ui["logical"][0]+0.001 and y+h <= ui["logical"][1]+0.001, control
                if control["id"] == "reticle":
                    assert abs(x+w/2-ui["logical"][0]/2) <= 0.5
                    assert abs(y+h/2-ui["logical"][1]/2) <= 0.5
        stage = "baseline"
        verify()
        for stage, check in [("text", typography), ("W1", bridge), ("W2", valley), ("W3", shooting), ("sandbox", sandbox), ("material_packs", material_packs)]:
            outcome[stage] = check()
        outcome.update(status="passed", commit=frames[0]["commit"])
    except Exception as error:
        outcome.update(status="failed", first_difference={"stage": stage, "error": str(error)})
        raise
    finally:
        (ROOT / "verification.json").write_text(json.dumps(outcome, indent=2), encoding="utf-8")
        (ROOT / "timings.json").write_text(json.dumps([
            {"name": f["name"], **f["stats"]} for f in frames], indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
