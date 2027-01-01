"""Validate engine rendering and editor preview state without game samples."""
import json
from check_frames import HEIGHT, ROOT, expect_rgb, read


def report(name):
    return json.loads((ROOT / f"{name}.json").read_text(encoding="utf-8-sig"))


def rgba(name):
    return (ROOT / f"{name}.rgba").read_bytes()


def controls(name):
    return {c["id"]: c for c in report(name)["layout"]["controls"]}


def typography():
    headings = {}
    for name in ("settings", "settings-touch", "settings-large", "settings-touch-large"):
        x, y, w, h = controls(name)["settings"]["bounds"]
        data = rgba(name)
        width = report(name)["layout"]["width"]
        reds = [data[(row*width+col)*4] for row in range(round(2*y), round(2*(y+h)))
                for col in range(round(2*x), round(2*(x+w)))]
        solid = sum(v >= 245 for v in reds)
        edge = sum(45 < v < 230 for v in reds)
        assert solid > 300 and edge > 100 and len(set(reds)) > 40, name
        headings[name] = {"solid": solid, "edge": edge}
    for name in ("settings", "settings-touch"):
        assert headings[name+"-large"]["solid"] > headings[name]["solid"] * 1.25
    assert headings["settings"] == headings["settings-touch"]
    assert headings["settings-large"] == headings["settings-touch-large"]
    assert rgba("text-coverage") == rgba("text-repeat")
    assert report("text-coverage")["stats"]["glyph_uploads"] == report("text-repeat")["stats"]["glyph_uploads"] > 0
    assert "𰻞" in controls("text-coverage")["objective"]["label"]
    return headings


def interface():
    for width in (1280, 1600):
        chart = read(f"swatches-{width}", width)
        for i, color in enumerate([(0,0,0),(32,32,32),(128,128,128),(255,255,255),(24,54,58),(255,147,111)]):
            expect_rgb(chart, width*(2*i+1)//12, HEIGHT//2, color, f"chart {i}")
    a,b = rgba("editor-desktop"), rgba("editor-touch")
    close = total = 0
    for y in range(260,480,4):
        for x in range(360,920,4):
            i,j=(y*1280+x)*4,(y*1600+x+160)*4
            close += max(abs(a[i+k]-b[j+k]) for k in range(3)) <= 3
            total += 1
    assert close/total > .98, "world projection differs between desktop and touch"
    assert "stick" in controls("editor-touch") and "stick" not in controls("editor-desktop")
    for name in ("settings","settings-touch"):
        assert {"quality","motion","scale","frame-rate","reset","resume","exit"} <= controls(name).keys()
        assert controls(name)["frame-rate"]["label"] == "帧率\n120"
        assert controls(name+"-60")["frame-rate"]["label"] == "帧率\n60"
        assert report(name)["layout"]["frame_rate_fps"] == 120
        assert report(name+"-60")["layout"]["frame_rate_fps"] == 60
    for name in ("preview-low-1280","preview-low-1600"):
        assert report(name)["layout"]["low_quality"]
    return {"common_crop_ratio":close/total}


def preview():
    assert {"ui/material", "ui/save"} <= controls("preview-spawn").keys()
    assert controls("preview-spawn")["ui/material"]["label"] == "Q  青石"
    assert controls("preview-touch")["ui/material"]["label"] == "青石"
    assert controls("preview-touch")["ui/save"]["label"] == "未保存"
    assert "左键" not in controls("preview-touch")["objective"]["label"]
    assert controls("preview-touch")["primary"]["label"] == "拆除"
    assert controls("preview-touch")["secondary"]["label"] == "放置"
    before = rgba("preview-before-depth")
    placed = rgba("preview-placed-depth")
    assert before == rgba("preview-removed-depth"), "removal left a stale surface"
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


def engine_updates():
    before,after = rgba("engine-light-on"),rgba("engine-light-off")
    assert sum(a != b for a,b in zip(before[::4],after[::4])) > 1000, "dynamic light and emitter did not change"
    assert after == rgba("engine-light-repeat") == rgba("engine-light-rebuilt")
    on,off,repeat = [report("engine-light-"+name)["stats"] for name in ("on","off","repeat")]
    assert on["static_uploads"] == off["static_uploads"] == repeat["static_uploads"] == 1
    assert off["dynamic_uploads"] == on["dynamic_uploads"]+1 == repeat["dynamic_uploads"]
    return {"static_uploads":1,"dynamic_instance_updates":1,"device_recovery":True}


def high_refresh():
    names = ["refresh-start", "refresh-half", "refresh-next"]
    frames = [rgba(name) for name in names]
    assert frames[0] != frames[1] != frames[2], "120 Hz animation repeated a 60 Hz frame"
    assert frames[2] == rgba("refresh-held"), "paused effect time kept advancing"
    for name in names:
        assert report(name)["stats"]["static_uploads"] == 1
    times = [report(name)["time_s"] for name in names]
    assert abs(times[1] - (times[0]+times[2])/2) < .000001
    return {"render_fps":120, "simulation_hz":60, "intermediate_effect_frame":True}


def incremental():
    before, removed, restored = [report('chunk-'+name)['stats'] for name in ('before','removed','restored')]
    assert before['part_count']==removed['part_count']==restored['part_count']==3
    assert removed['part_uploads']-before['part_uploads']==2, 'boundary edit uploaded unrelated chunks'
    assert restored['part_uploads']-removed['part_uploads']==2
    assert before['static_uploads']==removed['static_uploads']==restored['static_uploads']==1
    assert rgba('chunk-before-depth')==rgba('chunk-restored-depth')
    assert rgba('chunk-before-depth')!=rgba('chunk-removed-depth')
    assert rgba('chunk-restored')==rgba('chunk-rebuilt'), 'device recreation changed chunk meshes'
    assert report('objects-light-on')['lights'] and not report('objects-light-off')['lights']
    assert rgba('objects-light-on')!=rgba('objects-light-off'), 'scene light did not affect the actual model frame'
    assert rgba('objects-light-on-depth')==rgba('objects-light-off-depth')
    return {'boundary_uploads':2,'full_scene_uploads':1,'scene_model_and_light':True,'device_recovery':True}


def mesh_parts():
    names = ('before', 'rewritten', 'shrunk', 'grown', 'outside', 'translated',
             'hidden', 'restored', 'removed', 'readded', 'turned', 'returned', 'no-caster')
    stats = {name: report('parts-'+name)['stats'] for name in names}
    for name in names:
        frame = 'parts-'+name
        assert rgba(frame) == rgba(frame+'-reference'), (name, 'parts differ from unculled models')
        assert rgba(frame+'-depth') == rgba(frame+'-reference-depth'), (name, 'stale or missing depth')
        assert stats[name]['static_uploads'] == 1
    before = stats['before']
    assert before['part_count'] == 4
    assert before['part_buffer_allocations'] == 12 and before['part_buffer_reuses'] == 0
    assert before['part_draws'] == [1, 2, 2, 1], before
    assert before['part_culled'] == [2, 1, 1, 2], before
    for name, allocations, reuses in [('rewritten', 12, 2), ('shrunk', 12, 4),
                                     ('grown', 14, 4), ('outside', 14, 6),
                                     ('translated', 14, 6), ('hidden', 14, 6),
                                     ('restored', 14, 8), ('removed', 14, 8),
                                     ('readded', 17, 8)]:
        assert stats[name]['part_buffer_allocations'] == allocations, (name, stats[name])
        assert stats[name]['part_buffer_reuses'] == reuses, (name, stats[name])
    assert stats['outside']['part_draws'][3] == 0 and stats['outside']['part_culled'][3] == 3
    assert stats['translated']['part_draws'][3] == 1
    assert stats['hidden']['part_draws'][3] == 0
    assert stats['removed']['part_count'] == 3 and stats['readded']['part_count'] == 4
    for name in ('translated', 'hidden'):
        assert stats[name]['part_uploads'] == stats['outside']['part_uploads']
    assert stats['turned']['part_draws'] == [0, 0, 0, 0]
    assert stats['turned']['part_culled'] == [3, 0, 0, 3]
    assert stats['returned']['part_uploads'] == stats['readded']['part_uploads']
    assert stats['returned']['part_bytes'] == stats['readded']['part_bytes']
    for name in ('restored', 'readded', 'returned'):
        assert rgba('parts-before') == rgba('parts-'+name)
    assert rgba('parts-returned-depth') == rgba('parts-no-caster-depth')
    shadow_pixels = sum(a != b for a, b in zip(rgba('parts-returned')[::4], rgba('parts-no-caster')[::4]))
    assert shadow_pixels > 50, ('offscreen caster lost its visible shadow', shadow_pixels)
    return {'reference_frames': len(names), 'main_draws_before_culling': 3, 'main_draws_after_culling': 1,
            'same_capacity_update_allocations': 0, 'growth_allocations': 2,
            'offscreen_shadow_pixels': shadow_pixels, 'device_recovery': True}


def texture_axes():
    names = ('texture-y', 'texture-x', 'texture-z', 'texture-restored', 'texture-rebuilt')
    depth = rgba('texture-y-depth')
    for name in names:
        assert rgba(name+'-depth') == depth, 'texture rotation changed geometry'
        assert report(name)['stats']['part_uploads'] == 1
        assert report(name)['stats']['part_buffer_allocations'] == 3
    assert rgba('texture-y') != rgba('texture-x') != rgba('texture-z')
    assert rgba('texture-y') != rgba('texture-z')
    assert rgba('texture-restored') == rgba('texture-y')
    assert rgba('texture-rebuilt') == rgba('texture-x')
    a, b = report('texture-y')['stats'], report('texture-restored')['stats']
    assert a['part_bytes'] == b['part_bytes']
    assert b['dynamic_uploads'] == a['dynamic_uploads'] + 3
    return {'axes': 3, 'geometry_unchanged': True, 'mesh_reuploads': 0, 'device_recovery': True}


def texture_orientations():
    comparisons = {}
    for side in ('front', 'back'):
        name = 'rotation-' + side
        actual, expected = rgba(name), rgba(name+'-reference')
        depth, reference = rgba(name+'-depth'), rgba(name+'-reference-depth')
        foreground = [i for i in range(0, len(depth), 4) if depth[i] < 255]
        assert len(foreground) > 10000, (side, 'rotation fixture missing')
        # Rasterization of the independently tessellated reference may round
        # shared edges differently; compare interior pixels with a small budget.
        mismatch = sum(max(abs(actual[i+k]-expected[i+k]) for k in range(3)) > 3 for i in foreground)
        ratio = mismatch / len(foreground)
        assert ratio < .005, (side, 'incorrect face, rotation or mirrored UV', ratio)
        depth_edges = sum(abs(a-b) > 1 for a,b in zip(depth[::4],reference[::4]))
        assert depth_edges / len(foreground) < .0002, (side, 'reference silhouette differs', depth_edges)
        comparisons[side] = {'pixels':len(foreground),'different_ratio':ratio,'depth_edge_pixels':depth_edges}
    assert rgba('rotation-restored') == rgba('rotation-back') == rgba('rotation-rebuilt')
    assert rgba('rotation-reset') != rgba('rotation-back')
    for name in ('rotation-front','rotation-back','rotation-reset','rotation-restored'):
        stats = report(name)['stats']
        assert stats['part_uploads'] == 24 and stats['part_buffer_allocations'] == 72
    assert report('rotation-restored')['stats']['part_bytes'] == report('rotation-front')['stats']['part_bytes']
    return {'orientations':24,'opposite_views':comparisons,'mesh_reuploads':0,'device_recovery':True}


def main():
    frames=[]
    for path in sorted(ROOT.glob("*.rgba")):
        name=path.stem.removesuffix("-depth")
        data=report(name)
        read(path.stem,data["layout"]["width"])
        if name==path.stem:frames.append(data)
    outcome={"status":"running","frames":len(frames)}
    stage="layout"
    try:
        assert frames, "missing preview frames"
        for frame in frames:
            ui=frame["layout"]
            assert ui["font"]=="source-han-sans-sc/2.005" and ui["fallback"]=="noto-emoji/3.002"
            assert not ui["missing_glyphs"] and not ui["overlaps"], (frame["name"],ui)
            for control in ui["controls"]:
                x,y,w,h=control["bounds"]
                if control["interactive"]:
                    assert min(w,h)>=48 and min(x,y)>=0, control
                    assert x+w<=ui["logical"][0]+.001 and y+h<=ui["logical"][1]+.001, control
                if control["id"]=="reticle":
                    assert abs(x+w/2-ui["logical"][0]/2)<=.5
                    assert abs(y+h/2-ui["logical"][1]/2)<=.5
        for stage,check in [("text",typography),("interface",interface),("preview",preview),("material_packs",material_packs),("engine_updates",engine_updates),("high_refresh",high_refresh),("incremental",incremental),("mesh_parts",mesh_parts),("texture_axes",texture_axes)]:
            outcome[stage]=check()
        stage = 'texture_orientations'
        outcome[stage] = texture_orientations()
        outcome.update(status="passed",commit=frames[0]["commit"])
    except Exception as error:
        outcome.update(status="failed",first_difference={"stage":stage,"error":str(error)})
        raise
    finally:
        (ROOT/"verification.json").write_text(json.dumps(outcome,indent=2),encoding="utf-8")
        (ROOT/"timings.json").write_text(json.dumps([{"name":f["name"],**f["stats"]} for f in frames],indent=2),encoding="utf-8")


if __name__=="__main__":
    main()
