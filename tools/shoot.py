#!/usr/bin/env python3

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

def main():
    job = json.load(open(sys.argv[1]))
    exe = job.get("exe", "target/release/cubify")
    out = job.get("out", "shots")
    os.makedirs(out, exist_ok=True)
    link = tempfile.mkdtemp(prefix="cubify_link_")
    os.makedirs(os.path.join(link, "in"))
    os.makedirs(os.path.join(link, "out"))
    xvfb = None
    env = dict(os.environ)
    if not env.get("DISPLAY"):
        xvfb = subprocess.Popen(["Xvfb", ":97", "-screen", "0", "1600x1000x24"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        env["DISPLAY"] = ":97"
        time.sleep(1.5)
    log = open(os.path.join(out, "cubify.log"), "w")
    app = subprocess.Popen([exe, "--link", link], stdout=log, stderr=subprocess.STDOUT, env=env)
    n = [0]

    def send(body, wait=180):
        n[0] += 1
        cid = "%04d" % n[0]
        tmp = os.path.join(link, "in", cid + ".tmp")
        with open(tmp, "w") as f:
            json.dump(body, f)
        os.rename(tmp, os.path.join(link, "in", cid + ".json"))
        ans = os.path.join(link, "out", cid + ".json")
        t0 = time.time()
        while time.time() - t0 < wait:
            if app.poll() is not None:
                raise SystemExit("Cubify stopped (exit %s), see %s" % (app.returncode, log.name))
            if os.path.exists(ans):
                time.sleep(0.05)
                with open(ans) as f:
                    return json.load(f), cid
            time.sleep(0.05)
        raise SystemExit("no answer to %s" % body)

    results = []
    try:
        send({"cmd": "hello"})
        for st in job["steps"]:
            body = {k: v for k, v in st.items() if k != "out"}
            r, cid = send(body)
            ok = r.get("ok")
            print(("OK   " if ok else "FAIL ") + body.get("cmd", "?") + ("" if ok else "  " + str(r.get("error"))), flush=True)
            if st.get("out") and ok:
                imgs = r.get("images") or []
                if imgs:
                    shutil.copy(os.path.join(link, "out", imgs[0]), os.path.join(out, st["out"]))
                    print("     -> " + os.path.join(out, st["out"]), flush=True)
            results.append({"cmd": body, "ok": ok, "error": r.get("error"), "result": r.get("result")})
    finally:
        json.dump(results, open(os.path.join(out, "results.json"), "w"), indent=1)
        app.terminate()
        try:
            app.wait(5)
        except Exception:
            app.kill()
        if xvfb:
            xvfb.terminate()
        shutil.rmtree(link, ignore_errors=True)

if __name__ == "__main__":
    main()
