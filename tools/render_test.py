#!/usr/bin/env python3

import json
import os
import subprocess
import sys
import time

exe, model, stencil, out = sys.argv[1:5]
shots = os.path.join(out, "shots")
link = os.path.join(out, "link")
os.makedirs(shots, exist_ok=True)
os.makedirs(os.path.join(link, "in"), exist_ok=True)
os.makedirs(os.path.join(link, "out"), exist_ok=True)

log = open(os.path.join(out, "cubify.log"), "w")
app = subprocess.Popen([exe, "--link", link], stdout=log, stderr=subprocess.STDOUT)
report = {"steps": []}
n = 0

def send(body, wait=60):
    global n
    n += 1
    cid = "%04d" % n
    tmp = os.path.join(link, "in", cid + ".tmp")
    with open(tmp, "w") as f:
        json.dump(body, f)
    os.rename(tmp, os.path.join(link, "in", cid + ".json"))
    ans = os.path.join(link, "out", cid + ".json")
    t0 = time.time()
    while time.time() - t0 < wait:
        if app.poll() is not None:
            raise SystemExit("Cubify stopped (exit %s)" % app.returncode)
        if os.path.exists(ans):
            time.sleep(0.05)
            with open(ans) as f:
                return json.load(f)
        time.sleep(0.1)
    raise SystemExit("no answer to %s" % body)

def shot(name, settle=2.0):
    time.sleep(settle)
    path = os.path.join(shots, "%02d_%s.png" % (len(report["steps"]), name))
    subprocess.run(["import", "-window", "root", path], check=False)
    return path

def step(name, body, picture=True):
    r = send(body)
    entry = {"step": name, "cmd": body, "ok": r.get("ok"), "error": r.get("error"), "result": r.get("result"), "ms": r.get("ms")}
    if picture:
        entry["screen"] = shot(name)
    report["steps"].append(entry)
    print(("OK  " if r.get("ok") else "FAIL") + " %-22s %s" % (name, r.get("error") or ""), flush=True)
    return r

try:
    send({"cmd": "hello"}, wait=180)
    r = step("open", {"cmd": "open", "paths": [model], "frame": True})
    name = r["result"]["models"][0]["name"]
    step("view", {"cmd": "frame"})
    step("snapshot_view", {"cmd": "snapshot", "width": 800, "height": 600}, picture=False)
    step("edit", {"cmd": "edit", "model": name}, picture=False)
    step("shape_tab", {"cmd": "tab", "name": "Shape"})
    step("shape_select_all", {"cmd": "shape", "select": "All"})
    step("shape_subdivide", {"cmd": "shape", "tool": "Subdivide"})
    step("shape_undo", {"cmd": "shape", "undo": True})
    step("shape_none", {"cmd": "shape", "select": "None"}, picture=False)
    r = step("tp_checklist", {"cmd": "check", "model": name}, picture=False)
    print("     checklist:", json.dumps(r.get("result")), flush=True)
    step("uv_tab", {"cmd": "tab", "name": "UV"})
    step("uv_unwrap", {"cmd": "uv", "op": "Unwrap"})
    step("paint_tab", {"cmd": "tab", "name": "Paint"})
    step("paint_flat", {"cmd": "paint", "tool": "Paint", "color": [0.9, 0.1, 0.1, 1.0], "radius": 6, "uv": [[0.1, 0.1], [0.4, 0.3], [0.2, 0.45]]})
    step("paint_model", {"cmd": "paint", "tool": "Paint", "color": [0.1, 0.2, 0.9, 1.0], "new_layer": "Blue", "radius_3d": 5, "world": [[-6, 60, 12], [0, 62, 12], [6, 64, 12]]})
    step("project_tab", {"cmd": "tab", "name": "Project"})
    step("project_stamp", {"cmd": "project", "picture": stencil, "center": [0.5, 0.45], "size": 0.35, "stamp": True})
    step("snapshot_after_paint", {"cmd": "snapshot", "width": 800, "height": 600}, picture=False)
    step("sculpt_tab", {"cmd": "tab", "name": "Sculpt"})
    step("sculpt_draw", {"cmd": "sculpt", "brush": "Draw", "radius": 6, "strength": 1.0, "world": [[0, 50, 12], [0, 52, 12], [0, 54, 12]]})
    step("sculpt_inflate", {"cmd": "sculpt", "brush": "Inflate", "radius": 8, "strength": 1.0, "world": [[0, 90, 9]]})
    step("rig_tab", {"cmd": "tab", "name": "Rig"})
    step("rig_auto", {"cmd": "rig", "auto": True, "joint": "armL1"})
    step("rig_pose", {"cmd": "rig", "pose": {"joint": "armL1", "rot": [0, 0, -60]}})
    step("rig_pose_leg", {"cmd": "rig", "pose": {"joint": "legR1", "rot": [40, 0, 0]}})
    step("snapshot_final", {"cmd": "snapshot", "width": 800, "height": 600}, picture=False)
    step("rig_rest", {"cmd": "rig", "clear_pose": True}, picture=False)
    step("stand", {"cmd": "stand", "model": name, "at": [300, 0, -200], "yaw": 35, "actor_camera": True})
    step("stand_paint_tab", {"cmd": "tab", "name": "Paint"})
    step("stand_big_view", {"cmd": "stand", "big_view": True})
    step("stand_shape_tab", {"cmd": "tab", "name": "Shape"})
    step("stand_shape_all", {"cmd": "shape", "select": "All"})
    step("stand_off", {"cmd": "stand", "off": True, "actor_camera": False, "big_view": False})
    def keys(name, *seq):
        for k in seq:
            subprocess.run(["xdotool"] + k.split(), check=False)
            time.sleep(0.2)
        entry = {"step": name, "keys": list(seq), "ok": True, "screen": shot(name, 1.5)}
        cam = send({"cmd": "camera"}).get("result") or {}
        ses = (send({"cmd": "shape"}).get("result") or {}).get("session") or {}
        hlp = send({"cmd": "help"}).get("result") or {}
        entry["state"] = {"yaw": cam.get("yaw"), "pitch": cam.get("pitch"), "ortho": cam.get("ortho"), "mode": ses.get("select_mode"), "help": hlp.get("open")}
        report["steps"].append(entry)
        print("KEYS %-22s %-60s -> %s" % (name, " / ".join(seq), entry["state"]), flush=True)

    def pad(k):
        return ["keydown " + k, "sleep 0.4", "keyup " + k]

    subprocess.run(["xdotool", "search", "--name", "Cubify", "windowfocus"], check=False)
    subprocess.run(["xdotool", "mousemove", "700", "480"], check=False)
    step("keys_shape_tab", {"cmd": "tab", "name": "Shape"}, picture=False)
    keys("keys_numpad7_top", *pad("KP_7"))
    keys("keys_numpad1_front", *pad("KP_1"))
    keys("keys_numpad3_right", *pad("KP_3"))
    keys("keys_numpad5_persp", *pad("KP_5"))
    keys("keys_numpad6_orbit", *pad("KP_6"), *pad("KP_8"))
    keys("keys_row2_edge", "key 2")
    keys("keys_row3_face", "key 3")
    keys("keys_row1_vertex", "key 1")
    keys("keys_f1_help", "key F1")
    step("help_icons", {"cmd": "help", "page": "icons"})
    for gp in [1, 3, 14, 17]:
        r = step("help_guide_%d" % gp, {"cmd": "help", "page": "guide", "guide_page": gp})
        print("     guide:", json.dumps(r.get("result")), flush=True)
    step("help_close", {"cmd": "help", "open": False})
    step("back_to_view", {"cmd": "tab", "name": "View"})
    for ext in ["glb", "gltf", "dae", "obj", "ply"]:
        p = os.path.join(out, "roundtrip." + ext)
        step("export_" + ext, {"cmd": "export", "path": p, "model": name}, picture=False)
        req = {"cmd": "import", "path": p}
        if ext == "glb":
            req["fit"] = 163
        r = step("import_" + ext, req, picture=(ext == "glb"))
        print("     import:", json.dumps(r.get("result")), flush=True)
    # building from nothing, as an AI assistant would
    step("new_model", {"cmd": "new_model", "name": "built"})
    step("build_view", {"cmd": "camera", "target": [0, 40, 0], "yaw": 35, "pitch": 25, "distance": 420})
    step("build_cube", {"cmd": "add_mesh", "kind": "cube", "size": 60, "at": [0, 30, 0]})
    step("build_cylinder", {"cmd": "add_mesh", "kind": "cylinder", "size": 40, "segments": 16, "at": [90, 20, 0]})
    step("build_torus", {"cmd": "add_mesh", "kind": "torus", "size": 70, "segments": 24, "at": [-90, 10, 0]})
    step("build_none", {"cmd": "shape", "select": "None"}, picture=False)
    for q in [[0, 90, -40], [60, 90, -40], [30, 140, -40]]:
        step("build_point", {"cmd": "add_point", "at": q}, picture=False)
    r = step("build_fill", {"cmd": "shape", "tool": "Fill"})
    print("     fill:", json.dumps(r.get("result", {}).get("message")), flush=True)
    step("build_cursor", {"cmd": "cursor", "set": [0, 0, 80]})
    step("build_sphere_at_cursor", {"cmd": "add_mesh", "kind": "uv_sphere", "size": 40, "segments": 16})
    step("build_axis_top", {"cmd": "view_axis", "axis": "y"})
    step("build_axis_front", {"cmd": "view_axis", "axis": "z"})
    r = step("build_check", {"cmd": "check", "model": "built.bmd"}, picture=False)
    print("     built:", json.dumps(r.get("result")), flush=True)
    step("build_stop", {"cmd": "edit", "stop": True}, picture=False)
    step("back_to_view_2", {"cmd": "tab", "name": "View"}, picture=False)
    r = step("import_match", {"cmd": "import", "path": os.path.join(out, "roundtrip.glb"), "fit": 50, "vanilla": model, "vanilla_model": name.split("/")[-1].split(":")[-1]}, picture=True)
    print("     match:", json.dumps(r.get("result", {}).get("matched")), flush=True)
except SystemExit as e:
    report["error"] = str(e)
    print("STOPPED:", e, flush=True)
finally:
    report["exit"] = app.poll()
    app.terminate()
    try:
        app.wait(10)
    except Exception:
        app.kill()
    for f in sorted(os.listdir(os.path.join(link, "out"))):
        if f.endswith(".png"):
            os.replace(os.path.join(link, "out", f), os.path.join(shots, "snap_" + f))
    with open(os.path.join(out, "report.json"), "w") as f:
        json.dump(report, f, indent=1)
    bad = [s["step"] for s in report["steps"] if not s.get("ok")]
    print("failed steps:", bad or "none")
    sys.exit(1 if report.get("error") or bad else 0)
