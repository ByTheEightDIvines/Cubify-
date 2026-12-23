#!/usr/bin/env python3
"""Makes the web viewer's example models (page/models/*.glb). All drawn here from nothing: no game files, so they can be
put on a public site. Needs numpy and Pillow. To show a model of your own instead, put its .glb / .bmd / .arc in
page/models/ and name it in page/models/models.json."""
import io, json, math, os, struct
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "page", "models")
R = np.random.default_rng(7)


# ---- pictures (128 px, the size a GameCube game would use) ----
def noise(n, scales, seed):
    r = np.random.default_rng(seed); a = np.zeros((n, n))
    for s, k in scales:
        g = r.random((s, s)); g = np.tile(g, (3, 3))
        im = Image.fromarray((g * 255).astype("uint8")).resize((n * 3, n * 3), Image.BICUBIC).crop((n, n, 2 * n, 2 * n))
        a += (np.asarray(im) / 255.0 - .5) * k
    return a


def tint(v, lo, hi):
    v = np.clip(v, 0, 1)[..., None]
    return Image.fromarray((np.array(lo) * (1 - v) + np.array(hi) * v).astype("uint8"))


def wood(lo, hi, boards, seed, n=128):
    y, x = np.mgrid[0:n, 0:n]; w = n // boards; b = np.minimum(x // w, boards - 1)
    shade = np.random.default_rng(seed).random(boards)[b] * .3
    wob = noise(n, [(4, 6)], seed)
    grain = np.sin((x % w + wob) * 2.1 + shade * 40) * .10 + noise(n, [(32, .25), (8, .25)], seed + 1)
    v = .5 + shade - .15 + grain; e = np.minimum(x % w, w - 1 - x % w)
    return tint(np.where(e == 0, v * .25, np.where(e == 1, v * .7, v)), lo, hi)


def metal(lo, hi, seed, n=64):
    im = tint(.5 + noise(n, [(4, .5), (16, .35), (32, .2)], seed), lo, hi); d = ImageDraw.Draw(im)
    d.line((0, 1, n, 1), fill=tuple(min(255, c + 25) for c in hi)); d.line((0, n - 2, n, n - 2), fill=tuple(c // 2 for c in lo))
    return im


def stone(lo, hi, rows, seed, n=128):
    r = np.random.default_rng(seed); im = Image.new("RGB", (n, n), tuple(c // 2 for c in lo)); d = ImageDraw.Draw(im); h = n // rows
    for k in range(rows):
        cuts = sorted(((np.arange(4) + r.uniform(-.2, .2, 4)) * n / 4 + (k % 2) * n / 8).astype(int))
        for i, a in enumerate(cuts):
            b = cuts[(i + 1) % 4] + (n if i == 3 else 0); t = r.random(); c = tuple(int(p + (q - p) * t) for p, q in zip(lo, hi))
            for o in (-n, 0):
                d.rounded_rectangle((a + o + 1, k * h + 1, b + o - 2, (k + 1) * h - 2), 5, fill=c)
                d.line((a + o + 5, k * h + 2, b + o - 6, k * h + 2), fill=tuple(min(255, p + 28) for p in c))
    a = np.asarray(im).astype(float) + noise(n, [(16, 26), (48, 26)], seed)[..., None]
    return Image.fromarray(np.clip(a, 0, 255).astype("uint8"))


def straw(lo, hi, seed, n=128):
    r = np.random.default_rng(seed); im = Image.new("RGB", (n, n), lo); d = ImageDraw.Draw(im)
    for row in range(-1, 5):
        for _ in range(420):
            x, y, l, t = r.integers(0, n), row * 32 + r.integers(-3, 4), r.integers(24, 40), r.random(); c = tuple(int(p + (q - p) * t) for p, q in zip(lo, hi)); k = r.integers(-3, 4)
            for o in (-n, 0, n): d.line((x + o, y, x + o + k, y + l), fill=c)
        for x in range(n):
            d.line((x, row * 32 + 30 + (x * 7 % 5) // 2, x, row * 32 + 33), fill=tuple(int(c * .55) for c in lo))
    return im


def plaster(lo, hi, seed, n=128):
    return tint(.6 + noise(n, [(4, .5), (12, .4), (48, .25)], seed), lo, hi)


def glow(n=64):
    y, x = np.mgrid[0:n, 0:n] / (n - 1) - .5
    im = tint(1.05 - np.hypot(x, y * .8) * 1.5, (196, 96, 20), (255, 244, 176)); return im


def window(n=64):
    im = tint(.9 - np.mgrid[0:n, 0:n][0] / n * .5, (222, 140, 48), (255, 226, 140)); d = ImageDraw.Draw(im); c = (70, 44, 26)
    d.rectangle((0, 0, n - 1, n - 1), outline=c, width=5); d.line((n // 2, 0, n // 2, n), fill=c, width=4); d.line((0, n // 2, n, n // 2), fill=c, width=4)
    return im


# ---- shapes ----
class Model:
    def __init__(self): self.p = {}

    def face(self, mat, pts, uv, col=None, glow=False):
        """A flat polygon, its points counter-clockwise from outside. Shade is baked into the points, as the games do."""
        a = np.array(pts, float); nrm = np.cross(a[1] - a[0], a[2] - a[0]); l = np.linalg.norm(nrm)
        if l < 1e-9: nrm = np.cross(a[2] - a[0], a[3] - a[0]); l = np.linalg.norm(nrm)
        nrm = nrm / l; k = .56 if glow else .30 + .17 * max(0, nrm @ np.array([.45, .8, .40])) + .05 * max(0, nrm[1])   # half: Cubify's materials double the shade, as the game's do
        g = self.p.setdefault(mat, dict(p=[], n=[], u=[], c=[], i=[])); b = len(g["p"])
        for q, t in zip(a, uv):
            g["p"].append(q); g["n"].append(nrm); g["u"].append(t); s = k * (col(q) if col else 1); g["c"].append([s, s * (.98 if not glow else 1), s * (.96 if not glow else 1), 1])
        for j in range(1, len(a) - 1): g["i"] += [b, b + j, b + j + 1]

    def box(self, mat, lo, hi, per=50., turn=0., at=(0, 0, 0), skip="", col=None, along="y"):
        (x0, y0, z0), (x1, y1, z1) = lo, hi; c, s = math.cos(turn), math.sin(turn)
        m = lambda q: (q[0] * c + q[2] * s + at[0], q[1] + at[1], -q[0] * s + q[2] * c + at[2])
        F = {"f": [(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], "b": [(x1, y0, z0), (x0, y0, z0), (x0, y1, z0), (x1, y1, z0)],
             "r": [(x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x1, y1, z1)], "l": [(x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0)],
             "t": [(x0, y1, z1), (x1, y1, z1), (x1, y1, z0), (x0, y1, z0)], "d": [(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)]}
        for k, q in F.items():
            if k in skip: continue
            ax = {"f": (0, 1), "b": (0, 1), "r": (2, 1), "l": (2, 1), "t": (0, 2), "d": (0, 2)}[k]
            uv = [(v[ax[0]] / per, -v[ax[1]] / per) for v in q]
            if along == "x": uv = [(b, a) for a, b in uv]
            self.face(mat, [m(v) for v in q], uv, col)

    def ring(self, mat, pro, seg, per=(1, 50.), at=(0, 0, 0), col=None, glow=False, off=0.):
        """A profile [(radius, height)] turned round the upright axis."""
        for (r0, y0), (r1, y1) in zip(pro, pro[1:]):
            for i in range(seg):
                a, b = (i + off) / seg * math.tau, (i + 1 + off) / seg * math.tau
                P = lambda r, t, y: (math.sin(t) * r + at[0], y + at[1], math.cos(t) * r + at[2])
                q = [P(r0, a, y0), P(r0, b, y0), P(r1, b, y1), P(r1, a, y1)]; u = [(i / seg * per[0], -y0 / per[1]), ((i + 1) / seg * per[0], -y0 / per[1]), ((i + 1) / seg * per[0], -y1 / per[1]), (i / seg * per[0], -y1 / per[1])]
                if r0 < 1e-6: q, u = [q[0], q[2], q[3]], [u[0], u[2], u[3]]
                elif r1 < 1e-6: q, u = q[:3], u[:3]
                self.face(mat, q, u, col, glow)

    def save(self, name, pics):
        blob = bytearray(); views, acc, mats, prims, imgs = [], [], [], [], []
        def put(b, target=None):
            while len(blob) % 4: blob.append(0)
            views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(b), **({"target": target} if target else {})}); blob.extend(b); return len(views) - 1
        def arr(a, t, ty="f4"):
            a = np.array(a, ty); e = {"bufferView": put(a.tobytes(), 34963 if ty == "u4" else 34962), "componentType": 5125 if ty == "u4" else 5126, "count": len(a), "type": t}
            if t == "VEC3": e["min"], e["max"] = a.min(0).tolist(), a.max(0).tolist()
            acc.append(e); return len(acc) - 1
        for k, (mat, g) in enumerate(self.p.items()):
            b = io.BytesIO(); pics[mat].save(b, "PNG"); imgs.append({"bufferView": put(b.getvalue()), "mimeType": "image/png", "name": mat})
            mats.append({"name": mat, "pbrMetallicRoughness": {"baseColorTexture": {"index": k}, "metallicFactor": 0}})
            u = np.array(g["u"], float); u -= np.floor(u.min(0))
            prims.append({"attributes": {"POSITION": arr(g["p"], "VEC3"), "NORMAL": arr(g["n"], "VEC3"), "TEXCOORD_0": arr(u, "VEC2"), "COLOR_0": arr(np.clip(g["c"], 0, 1), "VEC4")}, "indices": arr(g["i"], "SCALAR", "u4"), "material": k})
        while len(blob) % 4: blob.append(0)
        j = {"asset": {"version": "2.0", "generator": "Cubify demo_models.py"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0, "name": name}], "meshes": [{"name": name, "primitives": prims}],
             "materials": mats, "textures": [{"source": k, "sampler": 0} for k in range(len(imgs))], "samplers": [{"wrapS": 10497, "wrapT": 10497}], "images": imgs, "accessors": acc, "bufferViews": views, "buffers": [{"byteLength": len(blob)}]}
        t = json.dumps(j, separators=(",", ":")).encode(); t += b" " * (-len(t) % 4)
        with open(os.path.join(OUT, name + ".glb"), "wb") as f:
            f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(t) + len(blob)) + struct.pack("<I4s", len(t), b"JSON") + t + struct.pack("<I4s", len(blob), b"BIN\0") + blob)
        print(name, sum(len(g["i"]) // 3 for g in self.p.values()), "triangles", os.path.getsize(os.path.join(OUT, name + ".glb")), "bytes")


low = lambda h, k=.45: (lambda q: k + (1 - k) * min(1, max(0, q[1] / h)))   # darker near the ground


def chest():
    m = Model(); W, D, H = 60, 38, 46; shade = low(30, .6)
    m.box("chest_wood", (-W, 4, -D), (W, H, D), 60, col=shade, skip="td")
    for x in (-W, W - 14):                                             # corner posts and feet
        for z in (-D, D - 14):
            m.box("chest_iron", (x - 2.5 + (x > 0) * 0, 0, z - 2.5), (x + 16.5, H, z + 16.5), 32, col=shade)
    for y0, y1 in ((4, 12), (H - 8, H + 1)): m.box("chest_iron", (-W - 2, y0, -D - 2), (W + 2, y1, D + 2), 32, skip="d", col=shade)
    n = 10; y = H + 2                                                   # the round lid
    def arc(r, grow=0): return [(math.cos(math.pi * i / n) * (D + grow), y + math.sin(math.pi * i / n) * r) for i in range(n + 1)]
    def lid(mat, x0, x1, r, grow, per):
        a = arc(r, grow); L = 0
        for (z0, y0), (z1, y1) in zip(a, a[1:]):
            l = math.hypot(z1 - z0, y1 - y0); m.face(mat, [(x0, y0, z0), (x1, y0, z0), (x1, y1, z1), (x0, y1, z1)], [(L / per, x0 / per), (L / per, x1 / per), ((L + l) / per, x1 / per), ((L + l) / per, x0 / per)]); L += l
        for x, s in ((x1, 1), (x0, -1)):
            for (z0, y0), (z1, y1) in zip(a, a[1:]):
                q = [(x, y, 0), (x, y0, z0), (x, y1, z1)]; u = [(0, 0), (z0 / per, -y0 / per), (z1 / per, -y1 / per)]
                m.face(mat, q if s > 0 else q[::-1], u if s > 0 else u[::-1])
    lid("chest_wood", -W, W, 32, 0, 60)
    for x in (-W - 2, -7, W - 12): lid("chest_iron", x, x + 14, 35, 2.5, 32)
    m.box("chest_gold", (-13, H - 16, D), (13, H + 11, D + 6), 26)      # the lock
    m.box("chest_dark", (-3, H - 9, D + 6), (3, H + 1, D + 6.6), 20); m.ring("chest_gold", [(9, 0), (9, 5), (0, 5)], 10, (2, 20), (0, H + 9, D + 2))
    for s in (-1, 1):                                                   # side handles
        m.box("chest_gold", (-2, H - 20, -12), (3, H - 15, 12), 20, at=(s * (W + 4), 0, 0))
        for z in (-12, 9): m.box("chest_gold", (-4, H - 20, z), (2, H - 9, z + 3), 20, at=(s * (W + 3), 0, 0))
    for x in (-40, -25, 25, 40): m.ring("chest_gold", [(2.6, 0), (0, 2.2)], 6, (1, 10), (x, H + 1, D + 0))
    m.save("treasure_chest", dict(chest_wood=wood((70, 30, 14), (190, 104, 48), 4, 3), chest_iron=metal((52, 54, 66), (128, 132, 150), 5), chest_gold=metal((150, 92, 20), (250, 210, 96), 9), chest_dark=metal((14, 10, 10), (34, 26, 24), 2)))


def lantern():
    m = Model()
    m.ring("lantern_brass", [(0, 0), (34, 0), (36, 5), (30, 12), (27, 18), (24, 20)][::1], 12, (4, 32))
    m.ring("lantern_glow", [(20, 20), (25, 34), (25, 62), (20, 76)], 12, (6, -56), (0, 0, 0), glow=True)
    for i in range(6):
        t = i / 6 * math.tau; m.box("lantern_iron", (-1.8, 18, 24), (1.8, 80, 28), 24, turn=t)
    for y in (30, 64): m.ring("lantern_iron", [(27, y), (28.5, y + 1.5), (27, y + 3)], 12, (4, 20))
    m.ring("lantern_brass", [(30, 76), (33, 80), (30, 84), (22, 92), (12, 100), (12, 108), (15, 111), (8, 116), (0, 117)], 12, (4, 32))
    n = 14                                                              # the handle
    pts = [(math.cos(math.pi * i / n) * 31, 84 + math.sin(math.pi * i / n) * 58) for i in range(n + 1)]
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        dx, dy = x1 - x0, y1 - y0; l = math.hypot(dx, dy); nx, ny = -dy / l * 1.8, dx / l * 1.8
        c0 = [(x0 + nx, y0 + ny, 0), (x0, y0, 1.8), (x0 - nx, y0 - ny, 0), (x0, y0, -1.8)]; c1 = [(x1 + nx, y1 + ny, 0), (x1, y1, 1.8), (x1 - nx, y1 - ny, 0), (x1, y1, -1.8)]
        for k in range(4): m.face("lantern_iron", [c0[k], c1[k], c1[(k + 1) % 4], c0[(k + 1) % 4]][::-1], [(0, 0), (.2, 0), (.2, .2), (0, .2)])
    m.ring("lantern_wood", [(0, 137), (4.2, 137), (4.2, 147), (0, 147)], 8, (1, 24))
    m.save("lantern", dict(lantern_brass=metal((120, 70, 22), (236, 184, 84), 11), lantern_iron=metal((40, 38, 44), (98, 94, 104), 12), lantern_glow=glow(), lantern_wood=wood((60, 32, 16), (150, 92, 48), 4, 13, 64)))


def cottage():
    m = Model(); W, D, H, T = 190, 140, 170, 330; sh = low(120, .55)
    m.box("cottage_stone", (-W - 8, 0, -D - 8), (W + 8, 46, D + 8), 90, skip="d", col=sh)
    m.box("cottage_plaster", (-W, 46, -D), (W, H, D), 130, skip="td")
    ov, ey = 34, 0
    for s in (1, -1):                                                   # gable ends
        x = s * W; q = [(x, H, D), (x, H, -D), (x, T, 0)]; q = q if s > 0 else [q[1], q[0], q[2]]
        m.face("cottage_plaster", q, [(v[2] / 130, -v[1] / 130) for v in q])
    for z in (-D, D):                                                   # timbers
        for x in (-W, -W / 3 - 8, W / 3 - 8, W - 16): m.box("cottage_timber", (x - (x < -W + 1) * 4, 46, z - 5), (x + 16 + (x > W - 17) * 4, H, z + 5), 60)
        m.box("cottage_timber", (-W - 5, H - 14, z - 6), (W + 5, H + 2, z + 6), 60, along="x")
    for x in (-W, W):
        m.box("cottage_timber", (x - 5, H - 14, -D), (x + 5, H + 2, D), 60, along="x"); m.box("cottage_timber", (x - 5, H, -8), (x + 5, T - 22, 8), 60)
        for z in (-D - 4, D - 12): m.box("cottage_timber", (x - 5, 46, z), (x + 5, H, z + 16), 60)
    sl = (T - H) / D; X = W + ov; z1 = D + ov; y1 = T + 8 - sl * z1 ; th = 24      # thatch, sagging a little at the eaves
    for s in (1, -1):
        prof = [(0, T + 14), (z1 * .5, T + 14 - sl * z1 * .52), (z1, y1 + 10)]
        for (a, ya), (b, yb) in zip(prof, prof[1:]):
            for i in range(6):
                xa, xb = -X + 2 * X * i / 6, -X + 2 * X * (i + 1) / 6; q = [(xa, yb, s * b), (xb, yb, s * b), (xb, ya, s * a), (xa, ya, s * a)]; q = q if s > 0 else [q[1], q[0], q[3], q[2]]
                k = lambda v: math.hypot(v[2], v[1] - T) / 110
                m.face("cottage_thatch", q, [(v[0] / 110, k(v)) for v in q]); q2 = [(v[0], v[1] - th, v[2]) for v in q][::-1]; m.face("cottage_thatch", q2, [(v[0] / 110, k(v)) for v in q2], lambda _: .45)
            for x, e in ((X, 1), (-X, -1)):
                q = [(x, yb - th, s * b), (x, yb, s * b), (x, ya, s * a), (x, ya - th, s * a)]; q = q if s * e < 0 else q[::-1]; m.face("cottage_thatch", q, [(v[2] / 110, -v[1] / 110) for v in q], lambda _: .85)
        q = [(-X, prof[2][1] - th, s * z1), (X, prof[2][1] - th, s * z1), (X, prof[2][1], s * z1), (-X, prof[2][1], s * z1)]; q = q if s > 0 else [q[1], q[0], q[3], q[2]]
        m.face("cottage_thatch", q, [(v[0] / 110, -v[1] / 110) for v in q], lambda _: .8)
    for i in range(9):                                                  # ridge bundles
        x = -X + 2 * X * (i + .5) / 9; m.box("cottage_thatch", (x - 17, T + 2, -20), (x + 17, T + 24, 20), 90)
    m.box("cottage_door", (-34, 0, D + 4), (34, 126, D + 14), 68); m.box("cottage_timber", (-44, 0, D + 2), (-32, 134, D + 18), 60); m.box("cottage_timber", (32, 0, D + 2), (44, 134, D + 18), 60); m.box("cottage_timber", (-50, 126, D + 2), (50, 140, D + 20), 60, along="x")
    m.ring("cottage_iron", [(4, 0), (4, 4), (0, 5)], 8, (1, 10), (22, 62, D + 14)); m.box("cottage_iron", (18, 58, D + 14), (26, 68, D + 17), 30)
    m.box("cottage_stone", (-56, 0, D + 14), (56, 9, D + 54), 90, skip="d")
    def win(x, y, z, w, h, side=0):
        t = {0: 0, 1: math.pi / 2, 2: math.pi, 3: -math.pi / 2}[side]; c, s = math.cos(t), math.sin(t); f = lambda a, b, d: (a * c + d * s + x, b + y, -a * s + d * c + z)
        m.face("cottage_window", [f(-w, 0, 4), f(w, 0, 4), f(w, h, 4), f(-w, h, 4)], [(0, 1), (1, 1), (1, 0), (0, 0)], glow=True)
        for a0, a1, b0, b1, d in ((-w - 8, w + 8, -9, 0, 14), (-w - 6, w + 6, h, h + 8, 9), (-w - 7, -w, 0, h, 8), (w, w + 7, 0, h, 8)): m.box("cottage_timber", (a0, b0, 0), (a1, b1, d), 60, turn=t, at=(x, y, z))
        for e in (-1, 1): m.box("cottage_door", (e * (w + 7) - (26 if e < 0 else 0), -2, 1), (e * (w + 7) + (26 if e > 0 else 0), h + 2, 5), 52, turn=t, at=(x, y, z))
    for x in (-122, 122): win(x, 82, D, 22, 50)
    win(W, 82, 0, 24, 50, 1); win(-W, 82, 0, 24, 50, 3); win(0, 82, -D, 24, 50, 2)
    m.box("cottage_stone", (84, 200, -72), (134, 396, -22), 90, skip="d"); m.box("cottage_stone", (77, 384, -79), (141, 402, -15), 90); m.box("cottage_iron", (92, 402, -64), (126, 403, -30), 40)
    for a, b, r, h in ((-150, 176, 22, 50), (-108, 190, 18, 42)):       # barrels
        m.ring("cottage_barrel", [(r * .82, 0), (r, h * .3), (r, h * .7), (r * .82, h), (0, h)], 10, (3, 50), (a, 0, b), lambda q: .6 + .4 * min(1, q[1] / 30))
        for k in (.2, .75): m.ring("cottage_iron", [(r * .99, h * k), (r * 1.03, h * k + 2), (r * .99, h * k + 5)], 10, (3, 20), (a, 0, b))
    m.save("cottage", dict(cottage_stone=stone((104, 100, 96), (168, 162, 150), 4, 21), cottage_plaster=plaster((198, 176, 138), (244, 230, 198), 22), cottage_timber=wood((56, 32, 18), (132, 82, 46), 3, 23), cottage_thatch=straw((120, 88, 40), (226, 188, 104), 24),
        cottage_door=wood((46, 60, 58), (104, 134, 118), 4, 25), cottage_window=window(), cottage_iron=metal((36, 34, 38), (92, 88, 94), 26, 32), cottage_barrel=wood((84, 48, 24), (180, 118, 62), 8, 27)))


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True); chest(); lantern(); cottage()
    S = lambda name, d: {"name": name, "files": [f"{d}/{f}" for f in ("STG_00.arc", "R00_00.arc", "view.json")]}
    json.dump([S("River canyon", "C_CANYON"), S("Open field, day to night", "C_FIELD"), S("Village at night", "C_VILLAGE"), {"name": "Cottage", "files": ["cottage.glb"]},
               {"name": "Treasure chest", "files": ["treasure_chest.glb"]}, {"name": "Lantern", "files": ["lantern.glb"]}], open(os.path.join(OUT, "models.json"), "w"), indent=1)
