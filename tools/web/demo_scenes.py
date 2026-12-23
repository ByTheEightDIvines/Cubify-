#!/usr/bin/env python3
"""Makes the web viewer's example scenes (page/models/<scene>/STG_00.arc + R00_00.arc): stages in the game's own kinds of
files, with light for every hour, sky, clouds, moving water (.btk), flickering lamps (.brk) and a turning mill (.bck).
Everything in them is drawn here from nothing: no game files, so they can be put on a public site.
Needs numpy and Pillow, and: cargo build --release -p cubify-formats --example scenepack"""
import io, json, math, os, struct, subprocess, sys, tempfile
import numpy as np
from PIL import Image, ImageDraw, ImageFilter
import demo_models as D

HERE = os.path.dirname(os.path.abspath(__file__)); OUT = os.path.join(HERE, "page", "models")
PACK = os.path.join(HERE, "..", "..", "target", "release", "examples", "scenepack")
rng = np.random.default_rng(3)
sm = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((np.asarray(x, float) - a) / (b - a), 0, 1))


def wave(x, z, seed=0, oct=4):
    """Smooth random hills, about -1..1."""
    r = np.random.default_rng(100 + seed); o = np.zeros(np.broadcast(x, z).shape); k = 0
    for i in range(oct):
        for _ in range(5):
            a, p = r.uniform(0, math.tau), r.uniform(0, math.tau); f = 2 ** i * r.uniform(.8, 1.25); o = o + .55 ** i * np.sin((x * math.cos(a) + z * math.sin(a)) * f + p); k += .55 ** i
    return o / k * 2.4


# ---- pictures ----
def rgba(im, a=None):
    im = im.convert("RGBA")
    if a is not None: im.putalpha(Image.fromarray(np.clip(a, 0, 255).astype("uint8")) if not isinstance(a, Image.Image) else a)
    return im


def turf(lo, hi, seed, n=128, blades=2600, ln=9):
    r = np.random.default_rng(seed); im = D.tint(.5 + D.noise(n, [(4, .5), (12, .4)], seed), lo, hi); d = ImageDraw.Draw(im)
    for _ in range(blades):
        x, y, t, k, l = r.integers(0, n), r.integers(0, n), r.random(), r.integers(-3, 4), r.integers(3, ln); c = tuple(int(p + (q - p) * t) for p, q in zip(lo, hi))
        for ox in (-n, 0, n):
            for oy in (-n, 0, n): d.line((x + ox, y + oy, x + ox + k, y + oy - l), fill=c)
    return im


def dirt(lo, hi, seed, n=128):
    r = np.random.default_rng(seed); im = D.tint(.5 + D.noise(n, [(5, .4), (16, .4), (48, .3)], seed), lo, hi); d = ImageDraw.Draw(im)
    for _ in range(70):
        x, y, s, t = r.integers(0, n), r.integers(0, n), r.integers(1, 4), r.random(); c = tuple(int(p + (q - p) * t) + 12 for p, q in zip(lo, hi))
        for ox in (-n, 0, n):
            for oy in (-n, 0, n): d.ellipse((x + ox - s, y + oy - s, x + ox + s, y + oy + s * .6), fill=c)
    return im


def cliff(lo, hi, seed, n=256):
    """Layered rock: bands with cracks, lit from above."""
    y, x = np.mgrid[0:n, 0:n]; w = D.noise(n, [(4, 22), (9, 12), (24, 5)], seed); b = (y + w) / n * 9; f = b - np.floor(b)
    sh = np.random.default_rng(seed).random(40)[np.floor(b).astype(int) % 9]
    v = .32 + .36 * sh + .20 * (1 - f) + D.noise(n, [(16, .3), (48, .3), (96, .15)], seed + 1); v[f > .93] *= .55
    c = D.noise(n, [(7, 1), (18, .7)], seed + 2); v = np.where(np.abs(c) < .012, v * .6, v)
    return D.tint(v, lo, hi)


def caustic(n, seed, k=26, w=.10):
    r = np.random.default_rng(seed); p = r.random((k, 2)); y, x = np.mgrid[0:n, 0:n] / n; d = []
    for q in p:
        dx, dy = np.abs(x - q[0]), np.abs(y - q[1]); d.append(np.hypot(np.minimum(dx, 1 - dx), np.minimum(dy, 1 - dy)))
    d = np.sort(np.array(d), 0); return np.clip(1 - (d[1] - d[0]) / w, 0, 1) ** 1.6 * np.clip(.62 + D.noise(n, [(5, 1.3), (11, .7)], seed + 7), 0, 1)


def water(lo, hi, seed, n=128):
    c = caustic(n, seed); v = .35 + D.noise(n, [(4, .5), (10, .4)], seed) + c * .42; return rgba(D.tint(v, lo, hi), 185 + 60 * c)


def glint(n, seed): c = caustic(n, seed, 20, .05) ** 1.5; return rgba(Image.new("RGB", (n, n), (235, 250, 255)), c * 150)


def falls(seed, n=128):
    y, x = np.mgrid[0:n, 0:n]; r = np.random.default_rng(seed); v = np.zeros((n, n))
    for _ in range(90):
        c, w, a, l, p = r.random() * n, r.uniform(.8, 3.2), r.uniform(.25, 1), r.uniform(.3, 1), r.random()
        dx = np.abs(x - c); dx = np.minimum(dx, n - dx); v = np.maximum(v, a * np.exp(-(dx / w) ** 2) * np.clip(1.4 * np.sin(math.pi * ((y / n / 1 + p) % 1)) ** l, 0, 1))
    return rgba(D.tint(.25 + v, (110, 170, 200), (250, 254, 255)), 90 + 165 * v)


def puff(n=64, soft=1.6):
    y, x = np.mgrid[0:n, 0:n] / (n - 1) * 2 - 1; d = np.clip(1 - np.hypot(x, y), 0, 1); return rgba(Image.new("RGB", (n, n), (255,) * 3), 255 * np.clip(d ** soft * (1 + D.noise(n, [(5, .9), (12, .5)], 5)), 0, 1))


def smoke(n=64): y = np.mgrid[0:n, 0:n][0] / n; return rgba(Image.new("RGB", (n, n), (255,) * 3), 255 * np.clip(.55 + D.noise(n, [(3, 1.1), (7, .8)], 8), 0, 1))


def clouds(n=256):
    a = D.noise(n, [(4, 1.1), (8, .75), (16, .5), (32, .3), (64, .16)], 17); return rgba(D.tint(.5 + a * .4, (150,) * 3, (255,) * 3), 255 * sm(.06, .55, a))


def needles(n=128):
    """A skirt of pine: ragged at the bottom."""
    r = np.random.default_rng(6); im = Image.new("RGBA", (n, n), (30, 62, 34, 0)); d = ImageDraw.Draw(im)
    for k in range(1500):
        t = (k / 1500) ** .8; x, y = r.integers(-6, n + 6), int((1 - t) * n * .80); l = r.integers(14, 30); g = r.uniform(.65, 1.25) * (1.15 - .45 * t); c = (int(40 * g), int(88 * g), int(44 * g), 255); q = r.integers(-9, 10)
        for o in (-n, 0, n): d.line((x + o, y, x + o + q, y + l), fill=c, width=2)
    return im


def leaves(lo, hi, seed, n=128):
    r = np.random.default_rng(seed); im = Image.new("RGBA", (n, n), (*lo, 0)); d = ImageDraw.Draw(im)
    for k in range(520):
        a, q = r.uniform(0, math.tau), math.sqrt(r.random()) * n * .43; x, y = n / 2 + math.cos(a) * q, n / 2 + math.sin(a) * q * .92; t = np.clip(k / 520 * .6 + r.uniform(0, .4) - (y / n - .5) * .5, 0, 1); s = r.uniform(3, 6.5)
        d.ellipse((x - s, y - s * .7, x + s, y + s * .7), fill=(*[int(p + (h - p) * t) for p, h in zip(lo, hi)], 255))
    return im


def tuft(lo, hi, seed, flower=None, n=64):
    r = np.random.default_rng(seed); im = Image.new("RGBA", (n, n), (*lo, 0)); d = ImageDraw.Draw(im)
    for k in range(46):
        x = n / 2 + r.normal() * n * .13; l = r.uniform(.45, .95) * n; b = (x - n / 2) * 1.5 + r.normal() * 5; t = r.random(); c = tuple(int(p + (h - p) * t) for p, h in zip(lo, hi))
        d.polygon([(x - 1.6, n), (x + 1.6, n), (x + b, n - l)], fill=(*c, 255))
    for _ in range(7 if flower else 0):
        x, y = r.uniform(.18, .82) * n, r.uniform(.1, .5) * n; d.ellipse((x - 4, y - 4, x + 4, y + 4), fill=(*flower, 255)); d.ellipse((x - 1.5, y - 1.5, x + 1.5, y + 1.5), fill=(250, 220, 90, 255))
    return im


flat = lambda c, n=8: Image.new("RGB", (n, n), c)
GRASS = lambda: turf((58, 96, 36), (142, 178, 70), 31); ROCK = lambda: cliff((92, 74, 60), (206, 180, 146), 32); SAND = lambda: dirt((150, 126, 88), (214, 190, 142), 33); PATH = lambda: dirt((120, 92, 60), (190, 156, 108), 34)


# ---- files ----
class Mat:
    def __init__(s, pic, alpha=0, scroll=False, add=False, scale=1, glow=(0, 0, 0), wrap=1, cull=0): s.__dict__.update(pic=pic, alpha=alpha, scroll=scroll, add=add, scale=scale, glow=glow, wrap=wrap, cull=cull)


class Bmd:
    """One model: its materials in order, one mesh each."""
    def __init__(s): s.m = {}

    def mat(s, name, *a, **k): s.m[name] = (Mat(*a, **k), dict(p=[], n=[], u=[], c=[], t=[], k=0)); return s

    def add(s, name, p, n, u, c, t):
        g = s.m[name][1]; p = np.asarray(p, float).reshape(-1, 3); c = np.asarray(c, float); c = np.broadcast_to(c, (len(p), c.shape[-1]))
        if c.shape[1] == 3: c = np.concatenate([c, np.ones((len(p), 1))], 1)
        g["p"].append(p); g["n"].append(np.broadcast_to(np.asarray(n, float), p.shape)); g["u"].append(np.asarray(u, float).reshape(-1, 2)); g["c"].append(c); g["t"].append(np.asarray(t, int).reshape(-1, 3) + g["k"]); g["k"] += len(p)

    def take(s, d, at=(0, 0, 0), turn=0., size=1., tint=1., names=None):
        """Everything of a demo_models.Model, placed."""
        c, q = math.cos(turn), math.sin(turn); M = np.array([[c, 0, q], [0, 1, 0], [-q, 0, c]])
        for mat, g in d.p.items():
            s.add((names or {}).get(mat, mat), np.array(g["p"]) @ M.T * size + at, np.array(g["n"]) @ M.T, g["u"], np.array(g["c"]) * [tint, tint, tint, 1], g["i"])

    def pack(s, path):
        T = lambda x: struct.pack("<I", len(x)) + x; b = b"M" + T(path.encode()); use = [(n, m, g) for n, (m, g) in s.m.items() if g["k"]]
        b += struct.pack("<I", len(use))
        for n, m, g in use: im = m.pic.convert("RGBA"); b += T(n.lower().encode()) + struct.pack("<IIB", *im.size, m.wrap) + T(im.tobytes())
        b += struct.pack("<I", len(use))
        for i, (n, m, g) in enumerate(use): b += T(n.encode()) + struct.pack("<IBBBBB3I", i, m.alpha, m.cull, m.scroll, m.add, m.scale, *m.glow)
        b += struct.pack("<I", len(use))
        for i, (n, m, g) in enumerate(use):
            p, nn, u, c, t = (np.concatenate(g[k]) for k in "pnuct"); v = np.zeros(len(p), [("f", "<f4", 8), ("c", "u1", 4)]); v["f"] = np.concatenate([p, nn, u], 1).round(4); v["c"] = np.clip(c * 255, 0, 255).round()
            # one point per different corner; it keeps the file small
            v, back = np.unique(v, return_inverse=True); t = back.reshape(-1)[t]; b += struct.pack("<II", i, len(v)) + v.tobytes() + struct.pack("<I", len(t)) + t.astype("<u4").tobytes()
        return b


def names(l):
    b, o = struct.pack(">HH", len(l), 0xFFFF), 4 + 4 * len(l); t = b""
    for n in l:
        h = 0
        for ch in n.encode(): h = (h * 3 + ch) & 0xFFFF
        b += struct.pack(">HH", h, o + len(t)); t += n.encode() + b"\0"
    return b + t


def block(tag, kind, head, parts):
    """An animation file: header, one block, its tables (parts: place of the offset in the head -> bytes)."""
    b = bytearray(head); 
    for at, x in parts:
        while len(b) % 4: b += b"\0"
        b[at:at + 4] = struct.pack(">I", len(b)); b += x
    while len(b) % 32: b += b"\0"
    b[:8] = tag + struct.pack(">I", len(b)); return b"J3D1" + kind + struct.pack(">II", len(b) + 32, 1) + b"SVR1" + b"\xff" * 12 + bytes(b)


def btk(length, tracks):
    """tracks: material -> (turns of the picture sideways, turns upwards) in one loop."""
    tr, tab = [0.], b""; one = struct.pack(">HHH", 1, 0, 0)
    for u, v in tracks.values():
        k = []
        for d in (u, v): k.append(struct.pack(">HHH", 2, len(tr), 0)); tr += [0, 0, d / length, length, d, d / length]
        z = one; tab += b"".join([z, one, k[0], z, one, k[1], z, one, one])
    n = len(tracks); h = bytearray(0x60); h[8:0x14] = struct.pack(">BBHHHHH", 2, 0, length, 3 * n, 1, 1, len(tr))
    return block(b"TTK1", b"btk1", h, [(0x14, tab), (0x18, struct.pack(f">{n}H", *range(n))), (0x1C, names(list(tracks))), (0x20, bytes(n)), (0x24, struct.pack(">3f", .5, .5, .5) * n), (0x28, struct.pack(">f", 1)), (0x2C, struct.pack(">h", 0)), (0x30, struct.pack(f">{len(tr)}f", *tr))])


def brk(length, tracks):
    """tracks: material -> [(frame, r, g, b)] of its glow."""
    ch = [[], [], [], [255]]; tab = b""
    for keys in tracks.values():
        for j in range(3):
            tab += struct.pack(">HHH", len(keys), len(ch[j]), 0)
            for k in keys: ch[j] += [k[0], k[1 + j], 0]
        tab += struct.pack(">HHH", 1, 0, 0) + b"\0\xff\xff\xff"
    n = len(tracks); h = bytearray(0x58); h[8:0x20] = struct.pack(">BBHHH8H", 2, 0, length, n, 0, *[len(c) for c in ch], 0, 0, 0, 0); S = lambda c: struct.pack(f">{len(c)}h", *map(int, c))
    return block(b"TRK1", b"brk1", h, [(0x20, tab), (0x24, b""), (0x28, struct.pack(f">{n}H", *range(n))), (0x2C, b""), (0x30, names(list(tracks))), (0x34, names([]))] + [(0x38 + 4 * j, S(ch[j])) for j in range(4)] + [(0x48 + 4 * j, b"\0\0") for j in range(4)])


def bck_spin(length, at):
    """A one-joint model turning once round its Z axis."""
    k = lambda n, i: struct.pack(">HHH", n, i, 0); tab = b"".join([k(1, 0), k(1, 0), k(1, 0), k(1, 0), k(1, 0), k(1, 1), k(1, 0), k(2, 1), k(1, 2)])
    h = bytearray(0x40); s = 32760 // length; h[8:0x14] = struct.pack(">BBHHHHH", 2, 1, length, 1, 1, 7, 3)
    return block(b"ANK1", b"bck1", h, [(0x14, tab), (0x18, struct.pack(">f", 1)), (0x1C, struct.pack(">7h", 0, 0, 0, s, length, 32767, s)), (0x20, struct.pack(">3f", *at))])


def bti(im):
    g = np.asarray(im.convert("L")); h, w = g.shape; b = b"".join(g[y:y + 4, x:x + 8].tobytes() for y in range(0, h, 4) for x in range(0, w, 8))
    return struct.pack(">BBHHBBBBHIBBBBBBbbBBhI", 1, 1, w, h, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0, 0, 32) + b


def dz(chunks):
    n = len(chunks); o = 4 + 12 * n; h, body = struct.pack(">I", n), b""
    for tag, count, data in chunks:
        while (o + len(body)) % 4: body += b"\xff"
        h += tag.encode() + struct.pack(">II", count, o + len(body)); body += data
    return h + body


B = lambda c: bytes(int(np.clip(x, 0, 255)) for x in c)


def stage(hours, dull=.55, fog=(6000, 26000)):
    """The stage file: light, fog and sky for dawn, morning, day, evening, dusk, night; then again for a dull sky."""
    pal, vrb = b"", b""; G = lambda c, k, t: [x + (sum(c[:3]) / 3 * t - x) * k for x in c[:3]]
    for w in (0, 1):
        for i, h in enumerate(hours):
            f = (lambda c, t=.92: G(c, .6, t)) if w else (lambda c, t=1: c); sun = [x * (.25 if w else 1) for x in h["sun"]]; amb = f(h["amb"], 1.12); far = [fog[0] * (.35 if w else 1) * h.get("clear", 1), fog[1] * (.6 if w else 1) * h.get("clear", 1)]
            lamps = h.get("lamps", [(0, 0, 0)] * 4)
            pal += B(f(h.get("actor", h["amb"]), 1.12)) + B(amb) * 4 + B(sun) + B(h.get("moon", (0, 0, 0))) + b"".join(B(c) for c in lamps) + B(f(h["haze"])) + struct.pack(">ff", *far) + bytes([w * 6 + i, 100, 0, 0, h.get("bloom", 0), 255, 255, 255])
            cl = f(h["cloud"], .9); vrb += B(f(h["sky"], .95)) + B(cl) * 2 + B(cl) + bytes([255]) + B(f(h["haze"])) + b"\xff" + B(f(h["haze"])) + b"\xff"
    env = bytes([0, 1, 1] + [0] * 62); col = bytes(list(range(6)) * 2 + [6 + k for k in range(6)] * 2)
    return dz([("STAG", 1, bytes(12) + struct.pack(">I", 1 << 20) + bytes(48)), ("Env0", 1, env), ("Col0", 2, col), ("PAL0", 12, pal), ("VRB0", 12, vrb)])


def room(lamps=()):
    L = [(0, 0, 0, 0)] * 2 + list(lamps)[:4]; b = b"".join(struct.pack(">4f3f4B", x, y, z, max(reach / 316, 1e-6), 0, 0, 0, 0, 3, 0, 0xFF) for x, y, z, reach in L); return dz([("LGT0", len(L), b), ("FILI", 1, struct.pack(">I", (1 << 18) | (2 << 15)) + bytes(28))])


def sky():
    R0 = 60000; dome = Bmd().mat("sky", flat((0, 0, 0)), scale=0).mat("haze", flat((0, 0, 0)), 2, scale=0); seg = 32
    def cap(b, mat, els, al, r=R0, uv=None):
        P, U, C, T = [], [], [], []
        for j, e in enumerate(els):
            for i in range(seg + 1):
                a = i / seg * math.tau; p = (math.cos(e) * math.sin(a) * r, math.sin(e) * r, math.cos(e) * math.cos(a) * r); P.append(p); U.append(uv(p) if uv else (0, 0)); C.append((0, 0, 0, al[j]))
                if j and i: k = len(P) - 1; T += [(k - seg - 2, k - seg - 1, k), (k - seg - 2, k, k - 1)]
        b.add(mat, P, (0, -1, 0), U, C, T)
    cap(dome, "sky", [-1.5, -.4, 0, .5, 1.1, 1.57], [1] * 6); cap(dome, "haze", [-1.5, -.2, .02, .1, .2, .34, .55], [1, 1, 1, .72, .38, .12, 0])
    c = Bmd().mat("cloud", clouds(), 2, scroll=True, scale=0); k = lambda p: (p[0] / max(p[1] + R0 * .22, 1) * .55, p[2] / max(p[1] + R0 * .22, 1) * .55)
    cap(c, "cloud", [.05, .12, .22, .4, .7, 1.1, 1.57], [0, .25, .7, .95, 1, 1, 1], uv=k)
    s = Bmd().mat("sun", puff_sun(), 2, add=True, scale=0); q = 1150; s.add("sun", [(-q, -q, 0), (q, -q, 0), (q, q, 0), (-q, q, 0)], (0, 0, 1), [(0, 1), (1, 1), (1, 0), (0, 0)], (0, 0, 0, 1), [(0, 1, 2), (0, 2, 3)])
    return [("bmdp/vrbox_sora.bmd", dome), ("bmdp/vrbox_kumo.bmd", c), ("bmdp/vrbox_sun.bmd", s)]


def puff_sun(n=128): y, x = np.mgrid[0:n, 0:n] / (n - 1) * 2 - 1; d = np.hypot(x, y); return rgba(flat((255,) * 3, n), 255 * np.clip(sm(.30, .24, d) + np.clip(1 - d, 0, 1) ** 2.6 * .8, 0, 1))


def pictures():
    n = 32; y, x = np.mgrid[0:n, 0:n] / (n - 1) * 2 - 1; ball = Image.fromarray((np.clip(1 - np.hypot(x, y), 0, 1) ** 1.3 * 255).astype("uint8"))
    n = 64; y, x = np.mgrid[0:n, 0:n] / (n - 1) * 2 - 1; d = np.hypot(x, y); disc = Image.fromarray((sm(.98, .90, d) * 255).astype("uint8")); face = Image.fromarray(np.clip(215 + D.noise(n, [(4, 130), (9, 80)], 2) - 25 * d, 90, 255).astype("uint8"))
    return [("bti/ball32_i4.bti", bti(ball)), ("bti/snow_tex.bti", bti(ball)), ("bti/f_moon.bti", bti(face)), ("bti/f_moon_a.bti", bti(disc))] + [(f"bti/f_moon_a_a0{k}.bti", bti(disc)) for k in range(3)]


# ---- landscape and plants ----
class Land:
    """A grid of ground from a height function; layers of other ground are laid over it, faded in at their edges."""
    def __init__(s, x0, x1, z0, z1, step, h):
        s.h = h; s.x, s.z = np.linspace(x0, x1, int((x1 - x0) / step) + 1), np.linspace(z0, z1, int((z1 - z0) / step) + 1); s.X, s.Z = np.meshgrid(s.x, s.z); s.Y = h(s.X, s.Z)
        e = 25.; gx, gz = (h(s.X + e, s.Z) - h(s.X - e, s.Z)) / (2 * e), (h(s.X, s.Z + e) - h(s.X, s.Z - e)) / (2 * e); l = np.sqrt(gx ** 2 + gz ** 2 + 1); s.N = np.stack([-gx / l, 1 / l, -gz / l], -1); s.slope = np.hypot(gx, gz)
        w = 260.; around = sum(h(s.X + w * math.cos(a), s.Z + w * math.sin(a)) for a in np.arange(8) * math.pi / 4) / 8; s.ao = np.clip(1 - (around - s.Y) / 420, .52, 1.18)      # darker in hollows

    def lay(s, b, mat, uv, col=(1, 1, 1), a=None):
        nz, nx = s.X.shape; I = np.arange(nz * nx).reshape(nz, nx); f = I[:-1, :-1], I[:-1, 1:], I[1:, 1:], I[1:, :-1]
        flip = np.abs(s.Y[:-1, :-1] - s.Y[1:, 1:]) > np.abs(s.Y[:-1, 1:] - s.Y[1:, :-1]); T = np.concatenate([np.where(flip[..., None], np.stack([f[0], f[3], f[1]], -1), np.stack([f[0], f[2], f[1]], -1)).reshape(-1, 3), np.where(flip[..., None], np.stack([f[1], f[3], f[2]], -1), np.stack([f[0], f[3], f[2]], -1)).reshape(-1, 3)])
        A = np.ones_like(s.X) if a is None else np.clip(a, 0, 1); T = T[A.reshape(-1)[T].max(1) > .01]; k = .5 * s.ao * (1 + .10 * wave(s.X / 700, s.Z / 700, 9))
        used, back = np.unique(T, return_inverse=True); C = np.concatenate([k[..., None] * np.asarray(col), A[..., None]], -1).reshape(-1, 4)
        b.add(mat, np.stack([s.X, s.Y, s.Z], -1).reshape(-1, 3)[used], s.N.reshape(-1, 3)[used], uv(s.X, s.Y, s.Z).reshape(-1, 2)[used], C[used], back.reshape(-1, 3))


top = lambda d: (lambda x, y, z: np.stack([x / d, z / d], -1)); side = lambda d: (lambda x, y, z: np.stack([(x + z) / d, -y / d], -1))


def blob(b, mat, at, size, seed, per=260., tint=(1, 1, 1), n=2):
    """A rock."""
    r = np.random.default_rng(seed); lat, lon = 5 + n, 8 + 2 * n; P = []; w = r.uniform(0, 6, 6)
    for j in range(lat + 1):
        for i in range(lon + 1):
            e, a = j / lat * math.pi, i % lon / lon * math.tau; v = np.array([math.sin(e) * math.cos(a), math.cos(e), math.sin(e) * math.sin(a)]); P.append(v * (1 + .2 * math.sin(3 * v[0] + w[0]) + .17 * math.sin(4 * v[2] + 2 * v[1] + w[1]) + .1 * math.sin(7 * v[0] + 5 * v[1] + w[2])))
    P = np.array(P); N = P / np.linalg.norm(P, axis=1)[:, None]; I = np.arange(len(P)).reshape(lat + 1, lon + 1); T = np.concatenate([np.stack([I[:-1, :-1], I[1:, 1:], I[1:, :-1]], -1).reshape(-1, 3), np.stack([I[:-1, :-1], I[:-1, 1:], I[1:, 1:]], -1).reshape(-1, 3)]); Q = P * size + at
    sh = (.36 + .16 * (N[:, 1] + 1) / 2 * 1.4)[:, None] * tint; ang = np.arange(len(P)) % (lon + 1) / lon * round(4 * max(size) / per + 1); b.add(mat, Q, N, np.stack([ang, -Q[:, 1] / per], -1), sh, T)


def pine(b, at, h, seed):
    r = np.random.default_rng(seed); x, y, z = at; tn = r.uniform(.8, 1.12); m = D.Model(); m.ring("bark", [(h * .035, -40), (h * .02, h * .5)], 6, (2, 120)); b.take(m, at, tint=.75 * tn); tiers = 5
    for k in range(tiers):
        y0, r0 = h * (.14 + .165 * k), h * .25 * (1 - k / (tiers + .6)); y1 = y0 + h * .27; seg = 8; off = r.uniform(0, 1); P, U, C, N, T = [], [], [], [], []
        for i in range(seg + 1):
            a = (i + off) / seg * math.tau; w = r0 * (1 + (.16 if i % 2 else -.04)) if i < seg else None
            if i == seg: P += [P[0], P[1]]
            else: P += [(x + math.sin(a) * w, y + y0 - (h * .035 if i % 2 else 0), z + math.cos(a) * w), (x + math.sin(a) * r0 * .1, y + y1, z + math.cos(a) * r0 * .1)]
            U += [(i / seg * 3, 1), (i / seg * 3, .02)]; N += [(math.sin(a) * .7, .7, math.cos(a) * .7)] * 2; C += [(.56 * tn,) * 3, (.26 * tn,) * 3]
            if i: q = 2 * i; T += [(q - 2, q, q + 1), (q - 2, q + 1, q - 1)]
        b.add("pine", P, N, U, C, T)


def tree(b, at, h, seed, leaf="leaf"):
    r = np.random.default_rng(seed); at = np.array(at, float); m = D.Model(); m.ring("bark", [(h * .085, -30), (h * .05, h * .10), (h * .038, h * .45), (h * .02, h * .7)], 7, (3, 140)); b.take(m, at, tint=.85)
    c = at + (0, h * .68, 0); R0 = h * .36
    for k in range(26):
        v = r.normal(size=3); v /= np.linalg.norm(v); v[1] = v[1] * .72 + .06; p = c + v * R0 * r.uniform(.45, .92); s = h * r.uniform(.17, .25); a = r.uniform(0, math.pi); u = np.array([math.cos(a), r.uniform(-.3, .3), math.sin(a)]) * s; w = np.array([-math.sin(a) * r.uniform(-.5, .5), 1, math.cos(a) * r.uniform(-.5, .5)]) * s
        nn = v * .8 + (0, .45, 0); sh = .40 + .20 * v[1] + .06 * r.random(); b.add(leaf, [p - u - w, p + u - w, p + u + w, p - u + w], nn / np.linalg.norm(nn), [(0, 1), (1, 1), (1, 0), (0, 0)], (sh,) * 3, [(0, 1, 2), (0, 2, 3)])


def tufts(b, mat, spots, h, size, seed, up=(0, 1, 0)):
    r = np.random.default_rng(seed)
    for x, z in spots:
        y = float(h(x, z)) - 4; a = r.uniform(0, math.pi); s = size * r.uniform(.7, 1.35); t = r.uniform(.42, .56)
        for q in (a, a + math.pi / 2):
            u = np.array([math.cos(q), 0, math.sin(q)]) * s * .6; p = np.array([x, y, z]); b.add(mat, [p - u, p + u, p + u + (0, s, 0), p - u + (0, s, 0)], up, [(0, 1), (1, 1), (1, .02), (0, .02)], [(t * .7,) * 3] * 2 + [(t,) * 3] * 2, [(0, 1, 2), (0, 2, 3)])


def scatter(n, x0, x1, z0, z1, ok, seed, apart=0):
    r = np.random.default_rng(seed); out = []
    for _ in range(n * 40):
        if len(out) >= n: break
        x, z = r.uniform(x0, x1), r.uniform(z0, z1)
        if ok(x, z) and all((x - a) ** 2 + (z - c) ** 2 > apart ** 2 for a, c in out): out.append((x, z))
    return out


def ribbon(b, mat, line, across, uvlen, col, uvw=1., lift=0., n=(0, 1, 0)):
    """Water along a line of (centre, sideways, half width); across = (place -1..1, see-through) pairs."""
    P, U, C, T = [], [], [], []; L = 0; w = len(across); prev = None
    for j, (c, s, hw) in enumerate(line):
        c = np.array(c, float); L += np.linalg.norm(c - prev) if prev is not None else 0; prev = c
        for i, (k, a) in enumerate(across):
            P.append(c + np.array(s, float) * hw * k + (0, lift, 0)); U.append((k * uvw, L / uvlen)); C.append((*col, a if not callable(a) else a(j)))
            if j and i: q = len(P) - 1; T += [(q - w - 1, q - w, q), (q - w - 1, q, q - 1)]
    b.add(mat, P, n, U, C, T)


def cards(b, mat, spots, col):
    """Soft pictures that stand up, crossed: mist and light."""
    for (x, y, z), s, a, al in spots:
        for q in (a, a + math.pi / 2):
            u = np.array([math.cos(q), 0, math.sin(q)]) * s; p = np.array([x, y, z]); P, U, C, T = [], [], [], []
            for j, (k, f) in enumerate(((-1, 0), (-.45, .9), (.2, 1), (1, 0))):      # fades out at the bottom and top
                P += [p - u + (0, k * s * .8, 0), p + u + (0, k * s * .8, 0)]; U += [(0, -k * .5), (1, -k * .5)]; C += [(*col, al * f)] * 2
                if j: n = 2 * j; T += [(n - 2, n - 1, n + 1), (n - 2, n + 1, n)]
            b.add(mat, P, (0, 1, 0), U, C, T)


# ---- light through the day ----
def day(**over):
    H = [dict(amb=(112, 96, 116), sun=(150, 84, 56), haze=(238, 172, 138), sky=(116, 132, 186), cloud=(255, 196, 168)),
         dict(amb=(128, 134, 146), sun=(136, 116, 84), haze=(210, 222, 228), sky=(92, 150, 214), cloud=(250, 244, 236)),
         dict(amb=(132, 144, 156), sun=(138, 128, 104), haze=(190, 220, 236), sky=(66, 138, 214), cloud=(255, 255, 255)),
         dict(amb=(128, 108, 108), sun=(170, 104, 48), haze=(250, 188, 122), sky=(112, 132, 188), cloud=(255, 208, 160)),
         dict(amb=(82, 68, 100), sun=(100, 42, 30), haze=(196, 104, 96), sky=(66, 60, 118), cloud=(206, 118, 122)),
         dict(amb=(48, 60, 98), sun=(0, 0, 0), moon=(26, 38, 66), haze=(34, 50, 92), sky=(12, 20, 52), cloud=(52, 66, 108))]
    for h in H: h.update(over)
    return H


def scene(name, stg, arc_stg, rm, arc_rm, view):
    T = lambda x: struct.pack("<I", len(x)) + x; b = b""
    for arc, first, files in (("STG_00.arc", ("dzs/stage.dzs", stg), sky() + pictures() + arc_stg), ("R00_00.arc", ("dzr/room.dzr", rm), arc_rm)):
        b += b"A" + T(f"{name}/{arc}".encode())
        for path, x in [first] + files: b += x.pack(path) if isinstance(x, Bmd) else b"F" + T(path.encode()) + T(x)
    with tempfile.NamedTemporaryFile(delete=False) as f: f.write(b)
    subprocess.run([PACK, f.name, OUT], check=True); os.unlink(f.name); json.dump(view, open(os.path.join(OUT, name, "view.json"), "w"))


def plants(b, summer=True):
    return b.mat("bark", D.wood((58, 42, 30), (134, 100, 70), 3, 41, 64)).mat("pine", needles(), 1).mat("leaf", leaves((36, 74, 28), (128, 172, 62), 42), 1).mat("leaf2", leaves((92, 84, 24), (206, 178, 70), 43), 1).mat("tuft", tuft((56, 98, 36), (150, 190, 78), 44), 1).mat("flower", tuft((56, 98, 36), (140, 180, 78), 45, (236, 238, 250)), 1).mat("flower2", tuft((56, 98, 36), (140, 180, 78), 46, (226, 92, 88)), 1)


# ==== 1: river canyon ====
def canyon():
    c = lambda x: 620 * np.sin(np.asarray(x, float) / 1900 + .4) + 220 * np.sin(np.asarray(x, float) / 760 + 1); half = lambda x: 400 + 70 * np.sin(np.asarray(x, float) / 640); FX, TOP = 4700, 1560
    def h(x, z):
        d = np.abs(z - c(x)); w = half(x); rag = 170 * wave(x / 520, z / 520, 1, 3); bank = 980 + 330 * np.sin(x / 1300 + np.sign(z - c(x)) * 1.3) + rag
        y = -190 + 215 * sm(w - 130, w + 90, d) + 40 * sm(w, w + 700, d) + 26 * wave(x / 300, z / 300, 2, 3) * sm(w + 60, w + 260, d)
        y = y + 860 * sm(bank, bank + 260, d) + 90 * sm(bank + 200, bank + 520, d) + (760 + 170 * wave(x / 900, z / 900, 3, 2)) * sm(bank + 480, bank + 760, d) + 160 * wave(x / 800, z / 800, 4, 3) * sm(bank + 600, bank + 1300, d)
        e = sm(FX + 40 + rag * .5, FX + 300 + rag * .5, x + np.clip(d - 500, -200, 0) * .15); up = TOP + 70 + 140 * wave(x / 700, z / 700, 5, 3) - 190 * sm(430, 250, d); return np.maximum(y, y + (np.maximum(up, y) - y) * e)
    L = Land(-6200, 7000, -4200, 4200, 110, h); d = np.abs(L.Z - c(L.X)); g = Bmd().mat("rock", ROCK(), 2).mat("sand", SAND(), 2).mat("grass", GRASS())
    L.lay(g, "grass", top(420), (.98, 1, .92)); L.lay(g, "rock", side(900), (1, .97, .94), sm(.55, 1.0, L.slope + .12 * wave(L.X / 200, L.Z / 200, 6, 2))); L.lay(g, "sand", top(460), (1, 1, 1), sm(120, 10, L.Y + 45 * wave(L.X / 260, L.Z / 260, 7, 2)) * sm(half(L.X) + 330, half(L.X) + 120, d) * (L.X < FX + 200))
    # things
    b = plants(Bmd()).mat("stone", ROCK()).mat("plank", D.wood((82, 52, 30), (170, 118, 72), 4, 47)).mat("rope", D.metal((120, 92, 56), (190, 156, 104), 48, 32)); r = np.random.default_rng(5); sl = lambda x, z: abs(float(h(x + 40, z) - h(x - 40, z))) + abs(float(h(x, z + 40) - h(x, z - 40)))
    away = lambda x, z: float(abs(z - c(x)) - half(x)); keep = lambda x, z: not (900 < x < 1750 and abs(z - c(x)) < 1100)
    for k, (x, z) in enumerate(scatter(64, -5800, 4300, -3600, 3600, lambda x, z: away(x, z) > 230 and sl(x, z) < 45 and keep(x, z), 11, 190)): pine(b, (x, float(h(x, z)), z), r.uniform(420, 860), 200 + k)
    for k, (x, z) in enumerate(scatter(16, FX + 500, 6700, -3600, 3600, lambda x, z: away(x, z) > 60 and sl(x, z) < 70, 12, 220)): pine(b, (x, float(h(x, z)), z), r.uniform(480, 820), 300 + k)
    for k, (x, z) in enumerate(scatter(7, -3500, 3900, -1700, 1700, lambda x, z: 200 < away(x, z) < 640 and sl(x, z) < 40 and keep(x, z), 13, 700)): tree(b, (x, float(h(x, z)), z), r.uniform(430, 580), 400 + k, "leaf2" if k % 3 == 1 else "leaf")
    for k, (x, z) in enumerate(scatter(56, -5500, FX - 200, -1500, 1500, lambda x, z: -190 < away(x, z) < 330, 14, 150)): s = r.uniform(38, 130); blob(b, "stone", (x, float(h(x, z)) + s * .15, z), (s * r.uniform(.9, 1.4), s * r.uniform(.6, 1), s * r.uniform(.9, 1.3)), 500 + k)
    for k in range(9): a = (k - 4) / 4; blob(b, "stone", (FX - 260 + 60 * abs(a) - r.uniform(0, 90), -20, float(c(FX)) + a * 520), (r.uniform(70, 150), r.uniform(60, 130), r.uniform(80, 150)), 600 + k)
    near = lambda lo, hi: (lambda x, z: lo < away(x, z) < hi and sl(x, z) < 45)
    tufts(b, "tuft", scatter(420, -2600, 4300, -1700, 1700, near(130, 700), 15), h, 62, 1); tufts(b, "flower", scatter(70, -1800, 3800, -1500, 1500, near(170, 600), 16), h, 54, 2); tufts(b, "flower2", scatter(46, -1800, 3800, -1500, 1500, near(170, 600), 17), h, 54, 3)
    # a hanging bridge
    x0 = 1330.; zc = float(c(x0)); a, e = zc - 760, zc + 760; ya, ye = float(h(x0, a)) + 12, float(h(x0, e)) + 12; n = 34; Y = lambda t: ya + (ye - ya) * t + 150 * sm(0, .06, t) * sm(1, .94, t) - 120 * math.sin(math.pi * t); m = D.Model()
    for i in range(n):
        t = (i + .5) / n; m.box("plank", (-95, -6, -17), (95, 5, 17), 120, r.uniform(-.03, .03), (x0, Y(t) + 0, a + (e - a) * t), along="x")
    for s in (-1, 1):
        for i in range(n):
            t, u = i / n, (i + 1) / n
            for lift, w in ((92, 5), (4, 4)):
                p, q = (x0 + s * 92, Y(t) + lift, a + (e - a) * t), (x0 + s * 92, Y(u) + lift, a + (e - a) * u); m.face("rope", [(p[0], p[1] - w, p[2]), (q[0], q[1] - w, q[2]), (q[0], q[1] + w, q[2]), (p[0], p[1] + w, p[2])], [(0, 0), (1, 0), (1, .3), (0, .3)]); m.face("rope", [(p[0] - w, p[1], p[2]), (q[0] - w, q[1], q[2]), (q[0] + w, q[1], q[2]), (p[0] + w, p[1], p[2])], [(0, 0), (1, 0), (1, .3), (0, .3)])
            if i % 3 == 0: m.box("rope", (-3, 0, -3), (3, 92, 3), 60, 0, (x0 + s * 92, Y(t), a + (e - a) * t))
        for z, y in ((a, ya), (e, ye)): m.box("plank", (-14, -60, -14), (14, 300, 14), 90, 0, (x0 + s * 92, y, z))
    b.take(m)
    # water: drawn from the last of these to the first
    w = Bmd().mat("glint", glint(128, 52), 2, True, True, 1).mat("river", water((18, 84, 104), (92, 178, 176), 51), 2, True)
    xs = np.linspace(-6200, FX - 60, 80); line = [((x, 0, float(c(x))), (0, 0, 1), float(half(x)) + 40) for x in xs][::-1]; edge = [(-1, .30), (-.8, .85), (-.4, .97), (0, 1), (.4, .97), (.8, .85), (1, .30)]
    ribbon(w, "river", line, edge, 620, (.5, .5, .5), 1.0, 2); ribbon(w, "glint", line, [(k, a * .8) for k, a in edge], 420, (.46, .5, .5), 1.4, 5)
    xs = np.linspace(FX + 230, 7000, 18); hi = [((x, TOP - 20, float(c(x))), (0, 0, 1), 330.) for x in xs][::-1]; ribbon(w, "river", hi, edge, 620, (.52, .52, .52), 1, 0)
    f = Bmd().mat("falls2", falls(62), 2, True, True, 1).mat("falls", falls(61), 2, True); zf = float(c(FX)); fl = []
    for k in range(15): t = k / 14; fl.append(((FX + 250 - 330 * min(1, t * 2.4) ** .6 - 60 * t, TOP - 12 - (TOP + 30) * t ** 1.55, zf + (float(c(FX + 250)) - zf) * (1 - t)), (0, 0, 1), 300 + 70 * t))
    fe = [(-1, .0), (-.86, .85), (-.4, 1), (0, 1), (.4, 1), (.86, .85), (1, .0)]; ribbon(f, "falls", fl, fe, 900, (.56, .56, .57), 1.0, 0, (-.8, .6, 0)); ribbon(f, "falls2", [((p[0] - 26, p[1], p[2]), s, q * .92) for p, s, q in fl], [(k, a * .55) for k, a in fe], 1300, (.5, .5, .5), .7, 0, (-.8, .6, 0))
    foam = Bmd().mat("foam", puff(64, 1.1), 2); 
    for k in range(34): s = r.uniform(60, 150); x, z = FX - 150 - abs(r.normal()) * 190, zf + r.uniform(-1, 1) * 350; foam.add("foam", [(x - s, 9 + k * .1, z - s), (x + s, 9 + k * .1, z - s), (x + s, 9 + k * .1, z + s), (x - s, 9 + k * .1, z + s)], (0, 1, 0), [(0, 0), (1, 0), (1, 1), (0, 1)], (.55, .55, .55, .6), [(0, 1, 2), (0, 2, 3)])
    mist = Bmd().mat("mist", smoke_puff(), 2, True); cards(mist, "mist", [((FX - 170 - r.uniform(0, 330), 90 + r.uniform(0, 170), zf + r.uniform(-1, 1) * 430), r.uniform(150, 320), r.uniform(0, 3), r.uniform(.10, .24)) for _ in range(22)], (.56, .57, .58))
    cam = -350.; at = [cam, 330, float(c(cam)) + 330]
    scene("C_CANYON", stage(day()), [], room(), [("bmdr/model3.bmd", foam), ("bmdr/model1.bmd", w), ("btk/model1.btk", btk(240, {"river": (0, -2), "glint": (0, -5)})), ("bmdr/model2.bmd", f), ("btk/model2.btk", btk(120, {"falls": (0, -3), "falls2": (0, -3)})), ("bmdr/model.bmd", g), ("bmdr/things.bmd", b), ("bmdr/mist.bmd", mist), ("btk/mist.btk", btk(400, {"mist": (0, 1)}))],
          {"eye": at, "look_at": [FX - 200, 520, zf - 60], "hour": 10.0})


def smoke_puff(n=64):
    """Loops upwards, fades out at the sides."""
    x = np.mgrid[0:n, 0:n][1] / (n - 1) * 2 - 1; return rgba(flat((255,) * 3, n), 255 * np.clip(.5 + D.noise(n, [(3, 1.0), (6, .8), (14, .4)], 9), 0, 1) * np.clip(1 - x * x, 0, 1) ** 1.5)


def path_dist(X, Z, pts):
    """How far each spot is from a line through the points."""
    X, Z = np.asarray(X, float), np.asarray(Z, float); d = np.full(np.broadcast(X, Z).shape, 1e9)
    for (ax, az), (bx, bz) in zip(pts, pts[1:]): vx, vz = bx - ax, bz - az; t = np.clip(((X - ax) * vx + (Z - az) * vz) / (vx * vx + vz * vz), 0, 1); d = np.minimum(d, np.hypot(X - ax - vx * t, Z - az - vz * t))
    return d


def curve(pts, n=10):
    """A smooth line through the points."""
    p = np.array([pts[0], *pts, pts[-1]], float); o = []
    for a, b, c, d in zip(p, p[1:], p[2:], p[3:]):
        for t in np.arange(n) / n: o.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return [tuple(q) for q in o] + [tuple(p[-1])]


def fence(m, line, h, gap=150, mat="plank", skip=()):
    pts = np.array(line, float); L = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(pts, axis=0).T))]); n = int(L[-1] / gap); q = [(np.interp(k * gap, L, pts[:, 0]), np.interp(k * gap, L, pts[:, 1])) for k in range(n + 1)]
    for k, (x, z) in enumerate(q):
        y = float(h(x, z)); m.box(mat, (-7, -30, -7), (7, 82, 7), 70, k * .4, (x, y, z))
        if k and k not in skip:
            u, w = q[k - 1]; yu = float(h(u, w)); a = math.atan2(-(z - w), x - u); l = math.hypot(x - u, z - w); c, s = math.cos(a), math.sin(a)
            for e in (34, 62):
                f = lambda t, dy, dz: (u + (x - u) * t + s * dz, yu + (y - yu) * t + e + dy, w + (z - w) * t + c * dz)
                for A, Bv in (((-5, 3), (5, 3)), ((5, 3), (5, -3)), ((5, -3), (-5, -3))): m.face(mat, [f(0, *A), f(1, *A), f(1, *Bv), f(0, *Bv)], [(0, 0), (0, l / 70), (.12, l / 70), (.12, 0)])


def house_mats(b, night=False):
    return b.mat("cottage_stone", D.stone((104, 100, 96), (168, 162, 150), 4, 21)).mat("cottage_plaster", D.plaster((198, 176, 138), (244, 230, 198), 22)).mat("cottage_timber", D.wood((56, 32, 18), (132, 82, 46), 3, 23)).mat("cottage_thatch", D.straw((120, 88, 40), (226, 188, 104), 24)).mat("cottage_door", D.wood((46, 60, 58), (104, 134, 118), 4, 25)).mat("cottage_iron", D.metal((36, 34, 38), (92, 88, 94), 26, 32)).mat("cottage_barrel", D.wood((84, 48, 24), (180, 118, 62), 8, 27))


def house_model():
    """The cottage of the plain examples, as shapes."""
    got = []; keep = D.Model.save; D.Model.save = lambda s, *_: got.append(s)
    try: D.cottage()
    finally: D.Model.save = keep
    return got[0]


def mill_sails(R=330):
    """Four sails in a cross, their hub at the middle (the .bck turns and places them)."""
    m = D.Model(); m.box("plank", (-16, -16, -30), (16, 16, 26), 60)
    for k in range(4):
        a = k * math.pi / 2; c, s = math.cos(a), math.sin(a); t = lambda x, y, z: (x * c - y * s, x * s + y * c, z)
        def bar(x0, y0, x1, y1, z0, z1, mat, per=70.):
            F = [((x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)), ((x1, y0, z0), (x0, y0, z0), (x0, y1, z0), (x1, y1, z0)), ((x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0)), ((x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x1, y1, z1))]
            for q in F: m.face(mat, [t(*v) for v in q], [(v[0] / per, -v[1] / per) for v in q])
        bar(-7, 0, 7, R, 8, 20, "plank"); bar(80, 70, 86, R - 6, 12, 18, "plank")
        for y in range(70, R, 42): bar(0, y, 84, y + 6, 12, 18, "plank")
        bar(8, 78, 80, R - 10, 9, 11, "cloth", 90.)
    return m


def mill(b, at, turn, size=1.):
    """A stone tower with a cap; gives back the hub's place for the sails."""
    m = D.Model(); m.ring("cottage_stone", [(175, -40), (150, 120), (128, 330), (112, 480)], 12, (6, 90)); m.ring("cottage_timber", [(112, 480), (128, 484), (128, 500), (112, 504)], 12, (8, 60)); m.ring("cottage_thatch", [(136, 498), (118, 560), (78, 622), (0, 668)], 12, (5, 110))
    m.box("cottage_door", (-32, -10, 146), (32, 110, 160), 64); m.box("cottage_timber", (-42, -10, 142), (-30, 118, 164), 60); m.box("cottage_timber", (30, -10, 142), (42, 118, 164), 60); m.box("cottage_timber", (-44, 108, 142), (44, 120, 166), 60, along="x"); m.box("plank", (-10, 540, 60), (10, 560, 172), 60)
    b.take(m, at, turn, size, .95); q = np.array([0, 550, 185]) * size; return (at[0] + math.sin(turn) * q[2], at[1] + q[1], at[2] + math.cos(turn) * q[2])


# ==== 2: open field ====
def field():
    road = curve([(-7600, 3300), (-5200, 2300), (-3000, 2500), (-1200, 1300), (300, 250), (2100, 300), (3500, -900), (5000, -1200), (7600, -2600)]); side_road = curve([(300, 250), (0, -900), (-900, -2100), (-1100, -3600), (-500, -5200), (-1300, -7600)]); pond = (2300, 2600)
    def h0(x, z):
        r = np.hypot(x, z); y = 330 * wave(x / 2600, z / 2600, 21, 2) + 70 * wave(x / 800, z / 800, 22, 2) + 14 * wave(x / 260, z / 260, 23, 2); d = np.hypot(x - pond[0], (z - pond[1]) * 1.25)
        flat_ = sm(1500, 800, d); y = y * (1 - flat_) + -40 * flat_; y = y - 190 * sm(880, 560, d + 60 * wave(x / 300, z / 300, 24, 2))
        ring = sm(6300, 8100, r + 900 * wave(x / 2500, z / 2500, 25, 3)); return y + ring * (1500 + 900 * wave(x / 1700, z / 1700, 26, 3)) + 420 * sm(4600, 7000, r)
    gridp = [np.linspace(-9000, 9000, 361)] * 2; GX, GZ = np.meshgrid(*gridp); rd = np.minimum(path_dist(GX, GZ, road), path_dist(GX, GZ, side_road))
    def bil(x, z, A):
        u, v = (np.asarray(x, float) + 9000) / 50, (np.asarray(z, float) + 9000) / 50; i, j = np.clip(u.astype(int), 0, 359), np.clip(v.astype(int), 0, 359); a, b = np.clip(u - i, 0, 1), np.clip(v - j, 0, 1); return (A[j, i] * (1 - a) + A[j, i + 1] * a) * (1 - b) + (A[j + 1, i] * (1 - a) + A[j + 1, i + 1] * a) * b
    H0 = h0(GX, GZ); k = 9; pad = np.pad(H0, k, "edge"); cs = np.cumsum(np.cumsum(np.pad(pad, ((1, 0), (1, 0))), 0), 1); n = 2 * k + 1; soft = (cs[n:, n:] - cs[:-n, n:] - cs[n:, :-n] + cs[:-n, :-n]) / n / n; H = H0 + (soft - 14 - H0) * sm(420, 130, rd)      # the road is cut level into the hills
    h = lambda x, z: bil(x, z, H); far = lambda x, z: float(bil(x, z, rd))
    L = Land(-8600, 8600, -8600, 8600, 150, h); D0 = bil(L.X, L.Z, rd); g = Bmd().mat("sand", SAND(), 2).mat("road", PATH(), 2).mat("rock", cliff((86, 80, 76), (196, 190, 180), 35), 2).mat("grass2", turf((86, 112, 38), (182, 196, 88), 36), 2).mat("grass", GRASS())
    pd = np.hypot(L.X - pond[0], (L.Z - pond[1]) * 1.25)
    L.lay(g, "grass", top(430)); L.lay(g, "grass2", top(470), (1, 1, 1), sm(.05, .6, wave(L.X / 1100, L.Z / 1100, 27, 3))); L.lay(g, "rock", side(1100), (1, 1, 1.02), sm(.60, .95, L.slope + .10 * wave(L.X / 260, L.Z / 260, 28, 2))); L.lay(g, "road", top(380), (1, 1, 1), sm(230, 75, D0 + 34 * wave(L.X / 210, L.Z / 210, 29, 2))); L.lay(g, "sand", top(460), (1, 1, 1), sm(1080, 800, pd + 60 * wave(L.X / 300, L.Z / 300, 30, 2)))
    b = house_mats(plants(Bmd())).mat("stone", ROCK()).mat("plank", D.wood((92, 66, 42), (176, 134, 88), 4, 47)); r = np.random.default_rng(8); wet = lambda x, z: math.hypot(x - pond[0], (z - pond[1]) * 1.25); ok = lambda lo, w=1250, st=60: (lambda x, z: far(x, z) > lo and wet(x, z) > w and abs(float(h(x + 50, z) - h(x - 50, z))) + abs(float(h(x, z + 50) - h(x, z - 50))) < st)
    mx, mz = -2300, -300; my = float(h(mx, mz)); hub = mill(b, (mx, my - 8, mz), .95, 1.15); at_mill = lambda x, z, d=700: math.hypot(x - mx, z - mz) > d
    for k, (x, z) in enumerate(scatter(26, -5600, 5600, -5200, 5200, lambda x, z: ok(330)(x, z) and at_mill(x, z), 51, 800)): tree(b, (x, float(h(x, z)), z), r.uniform(470, 760), 700 + k, "leaf2" if k % 5 == 2 else "leaf")
    for k, (x, z) in enumerate(scatter(90, -7600, 7600, -7600, 7600, lambda x, z: math.hypot(x, z) > 4700 and ok(300, 1250, 110)(x, z), 52, 260)): pine(b, (x, float(h(x, z)), z), r.uniform(480, 880), 800 + k)
    for k, (x, z) in enumerate(scatter(26, -5200, 5200, -5200, 5200, ok(210, 700), 53, 500)): s = r.uniform(34, 120); blob(b, "stone", (x, float(h(x, z)) + s * .1, z), (s * 1.3, s * .8, s), 900 + k)
    for a in np.arange(9) * .7: s = r.uniform(40, 95); x, z = pond[0] + math.cos(a) * 820, pond[1] + math.sin(a) * 650; blob(b, "stone", (x, float(h(x, z)) + 8, z), (s * 1.3, s * .8, s), int(950 + a * 10))
    near = lambda x, z: ok(190, 980)(x, z) and at_mill(x, z, 230)
    tufts(b, "tuft", scatter(760, -4300, 4300, -3600, 4200, near, 54), h, 70, 4); tufts(b, "flower", scatter(150, -3400, 3400, -2600, 3600, near, 55), h, 58, 5); tufts(b, "flower2", scatter(120, -3400, 3400, -2600, 3600, near, 56), h, 58, 6)
    m = D.Model(); off = lambda line, d: [(x + d * -(z1 - z0) / math.hypot(x1 - x0, z1 - z0), z + d * (x1 - x0) / math.hypot(x1 - x0, z1 - z0)) for (x, z), (x0, z0), (x1, z1) in zip(line, [line[0]] + line[:-1], line[1:] + [line[-1]])]
    fence(m, off(road[12:40], 250), h, skip=(9, 10, 21)); fence(m, off(road[46:62], -250), h, skip=(5,)); x, z = 520, -40; y = float(h(x, z)); m.box("plank", (-9, -20, -9), (9, 190, 9), 70, .3, (x, y, z)); m.box("plank", (-10, 140, 9), (110, 172, 16), 70, .5, (x, y, z), along="x"); m.box("plank", (-110, 96, 9), (10, 128, 16), 70, -.4, (x, y, z), along="x"); b.take(m)
    old = D.Model(); rx, rz = 3300, 1050; ry = float(h(rx, rz)) - 20                                            # an old stone arch
    for s_ in (-1, 1): old.box("cottage_stone", (s_ * 170 - 48, -30, -48), (s_ * 170 + 48, 330 + 40 * s_, 48), 120); old.box("cottage_stone", (s_ * 170 - 60, -30, -60), (s_ * 170 + 60, 30, 60), 120)
    for k in range(5): a0, a1 = [math.pi - math.pi * j / 7 for j in (k, k + 1)]; q = lambda a, R: (math.cos(a) * R, 330 + math.sin(a) * R * .8); (ax, ay), (bx, by), (cx, cy), (dx, dy) = q(a0, 122), q(a1, 122), q(a1, 212), q(a0, 212); [old.face("cottage_stone", f, [(.0, .0), (.6, 0), (.6, .7), (0, .7)]) for f in ([(ax, ay, 46), (bx, by, 46), (cx, cy, 46), (dx, dy, 46)], [(bx, by, -46), (ax, ay, -46), (dx, dy, -46), (cx, cy, -46)], [(dx, dy, 46), (cx, cy, 46), (cx, cy, -46), (dx, dy, -46)], [(bx, by, 46), (ax, ay, 46), (ax, ay, -46), (bx, by, -46)], [(cx, cy, 46), (bx, by, 46), (bx, by, -46), (cx, cy, -46)])]
    old.box("cottage_stone", (-60, -20, -50), (50, 60, 40), 120, .5, (320, 0, 180)); b.take(old, (rx, ry, rz), .7, 1.1, .92)
    w = Bmd().mat("glint", glint(128, 72), 2, True, True, 1).mat("pond", water((22, 78, 110), (96, 166, 180), 71), 2, True); P, U, C, T = [(pond[0], -78, pond[1])], [(0, 0)], [(.5, .5, .5, .95)], []
    for j, (R, al) in enumerate(((400, .95), (760, .88), (930, .45))):
        for i in range(33):
            a = i / 32 * math.tau; P.append((pond[0] + math.cos(a) * R, -78, pond[1] + math.sin(a) * R * .8)); U.append((math.cos(a) * R / 420, math.sin(a) * R * .8 / 420)); C.append((.5, .5, .5, al)); q = len(P) - 1
            if i: T += [(0, q - 1, q)] if j == 0 else [(q - 34, q - 33, q), (q - 34, q, q - 1)]
    w.add("pond", P, (0, 1, 0), U, C, T); w.add("glint", np.array(P) + (0, 3, 0), (0, 1, 0), np.array(U) * 1.5, np.array(C) * (.9, .9, .9, .5), T)
    sails = Bmd().mat("plank", D.wood((92, 66, 42), (176, 134, 88), 4, 47)).mat("cloth", D.plaster((196, 186, 160), (246, 240, 222), 57)); sails.take(mill_sails(), size=1.15, tint=1.05); tilt = .95; q = sails.m
    for _, gg in q.values(): gg["p"] = [v @ rot_y(tilt).T for v in gg["p"]]; gg["n"] = [v @ rot_y(tilt).T for v in gg["n"]]
    scene("C_FIELD", stage(day(clear=1.25), fog=(7000, 30000)), [], room(), [("bmdr/model1.bmd", w), ("btk/model1.btk", btk(300, {"pond": (.0, 1), "glint": (1, 0)})), ("bmdr/model.bmd", g), ("bmdr/things.bmd", b), ("bmdr/sails.bmd", sails), ("bck/sails.bck", bck_turn(300, hub, tilt))],
          {"eye": [-640, float(h(-640, 1500)) + 330, 1500], "look_at": [mx + 250, my + 330, mz - 200], "hour": 15.0, "hours_per_second": .15})


def rot_y(a): c, s = math.cos(a), math.sin(a); return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])


def bck_turn(length, at, face, steps=24):
    """Sails that look towards `face` turning about the way they look (their shape is already turned that way)."""
    E = []
    for k in range(steps + 1):
        a = -k / steps * math.tau; c, s = math.cos(a), math.sin(a); M = rot_y(face) @ np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]]) @ rot_y(face).T; y = math.asin(np.clip(-M[2, 0], -1, 1)); E.append((math.atan2(M[2, 1], M[2, 2]), y, math.atan2(M[1, 0], M[0, 0])))
    E = np.unwrap(np.array(E), axis=0) / math.pi * 32768 / 4; T = np.arange(steps + 1) * length / steps; G = np.gradient(E, T, axis=0); ro, off = [0], []
    for j in range(3):
        off.append(len(ro))
        for t, v, d in zip(T, E[:, j], G[:, j]): ro += [t, v, d]
    k1 = lambda n, i: struct.pack(">HHH", n, i, 0); tab = b"".join(k1(1, 0) + k1(steps + 1, off[j]) + k1(1, j) for j in range(3)); h = bytearray(0x40); h[8:0x14] = struct.pack(">BBHHHHH", 2, 2, length, 1, 1, len(ro), 3)
    return block(b"ANK1", b"bck1", h, [(0x14, tab), (0x18, struct.pack(">f", 1)), (0x1C, struct.pack(f">{len(ro)}h", *[int(round(v)) for v in ro])), (0x20, struct.pack(">3f", *at))])


# ==== 3: village at night ====
def village():
    lane = curve([(-3600, 900), (-2100, 520), (-900, 260), (0, 0), (1000, -120), (2100, 260), (3600, 200)]); up = curve([(0, 0), (-120, -900), (260, -1700), (120, -3600)]); brook = curve([(-3600, -1500), (-2300, -1250), (-1500, -300), (-1420, 700), (-1900, 1900), (-1700, 3600)])
    homes = [(-560, -760, .35, 1.0), (820, -820, -.45, 1.08), (1500, 760, 3.55, 1.0), (-300, 960, 2.75, 1.05), (-2420, -420, .5, .95), (2500, -560, -.35, .95)]; mx, mz = 1050, -2350
    def h(x, z):
        x, z = np.asarray(x, float), np.asarray(z, float); y = 150 * wave(x / 2000, z / 2000, 41, 2) * sm(900, 2600, np.hypot(x, z)) + 10 * wave(x / 240, z / 240, 42, 2) + 330 * sm(1300, 2500, -z - .2 * np.abs(x)) + 620 * sm(2900, 4300, np.hypot(x, z)) * (1 + .6 * wave(x / 900, z / 900, 43, 2))
        for hx, hz, _, _ in homes: k = sm(620, 330, np.hypot(x - hx, z - hz)); y = y * (1 - k) + 4 * k
        k = sm(520, 260, np.hypot(x - mx, z - mz)); y = y * (1 - k) + 345 * k; return y - 95 * sm(230, 70, path_dist(x, z, brook) + 18 * wave(x / 160, z / 160, 44, 2))
    L = Land(-4400, 4400, -4400, 4400, 88, h); dr, db = np.minimum(path_dist(L.X, L.Z, lane), path_dist(L.X, L.Z, up)), path_dist(L.X, L.Z, brook); lamps = [(330, 190), (-900, 40), (1240, 130), (-60, -520)]
    g = Bmd().mat("sand", SAND(), 2).mat("road", PATH(), 2).mat("rock", cliff((86, 80, 76), (196, 190, 180), 35), 2).mat("grass", GRASS()); L.lay(g, "grass", top(380)); L.lay(g, "rock", side(900), (1, 1, 1), sm(.6, .95, L.slope)); L.lay(g, "road", top(330), (1, 1, 1), np.maximum(sm(170, 60, dr + 24 * wave(L.X / 150, L.Z / 150, 45, 2)), sm(480, 330, np.hypot(L.X, L.Z) + 40 * wave(L.X / 200, L.Z / 200, 46, 2)))); L.lay(g, "sand", top(330), (1, 1, 1), sm(210, 110, db))
    b = house_mats(plants(Bmd())).mat("stone", ROCK()).mat("plank", D.wood((82, 56, 36), (164, 120, 78), 4, 47)); lit = Bmd().mat("window", D.window(), 0, scale=1, glow=(150, 84, 26)).mat("lamp", D.glow(), 0, scale=1, glow=(200, 120, 44)); smk = Bmd().mat("smoke", smoke_puff(), 2, True); H = house_model(); r = np.random.default_rng(12)
    win = D.Model(); win.p = {"window": H.p.pop("cottage_window")}
    for x, z, t, s in homes: b.take(H, (x, float(h(x, z)) - 6, z), t, s); lit.take(win, (x, float(h(x, z)) - 6, z), t, s); c = np.array([109, 0, -47]) @ rot_y(t).T * s; cards(smk, "smoke", [((x + c[0] + 14 * k * k, 402 * s + 70 + 105 * k, z + c[2]), 34 + 24 * k, r.uniform(0, 3), .34 - .075 * k) for k in range(4)], (.52, .53, .58))
    hub = mill(b, (mx, float(h(mx, mz)) - 8, mz), -.25, 1.1); glow = Bmd().mat("halo", puff(64, 2.2), 2, add=True, scale=0, glow=(150, 84, 28)); m = D.Model()
    for k, (x, z) in enumerate(lamps + [(-2050, 350), (2150, 40), (150, -1500)]):
        y = float(h(x, z)); m.box("plank", (-8, -20, -8), (8, 236, 8), 70, .4, (x, y, z)); m.box("plank", (-6, 212, -6), (58, 224, 6), 70, .4, (x, y, z), along="x"); c, s = math.cos(.4), math.sin(.4); lx, lz = x + 48 * c, z - 48 * s; q = D.Model(); q.ring("lamp", [(0, 0), (10, 2), (12, 16), (9, 30), (0, 32)], 8, (3, -34), glow=True); lit.take(q, (lx, y + 172, lz)); m.ring("cottage_iron", [(14, 204), (6, 214), (0, 216)], 8, (2, 20), (lx, y, lz)); m.ring("cottage_iron", [(13, 170), (13, 174), (0, 174)], 8, (2, 20), (lx, y, lz))
        for a in (0, math.pi / 3, 2 * math.pi / 3): u = np.array([math.cos(a), 0, math.sin(a)]) * 105; p = np.array([lx, y + 188, lz]); v = np.array([0, 105, 0]); glow.add("halo", [p - u - v, p + u - v, p + u + v, p - u + v], (0, 1, 0), [(0, 1), (1, 1), (1, 0), (0, 0)], (0, 0, 0, .42), [(0, 1, 2), (0, 2, 3)])
    # the well, fences, bridge
    m.ring("cottage_stone", [(74, -10), (74, 62), (52, 62), (52, -10)], 12, (4, 90), (0, float(h(0, 0)), 0)); y = float(h(0, 0))
    for s in (-1, 1): m.box("plank", (s * 62 - 6, 50, -6), (s * 62 + 6, 200, 6), 70, 0, (0, y, 0))
    for s in (-1, 1): q = [(-92, 184, s * 74), (92, 184, s * 74), (92, 246, 0), (-92, 246, 0)]; m.face("cottage_thatch", [(a, b_ + y, c) for a, b_, c in (q if s > 0 else [q[1], q[0], q[3], q[2]])], [(0, .7), (1.6, .7), (1.6, 0), (0, 0)])
    fence(m, [(-1000, -520), (-1040, -1120), (-200, -1240)], h, 130); fence(m, [(1260, -560), (1330, -1240), (520, -1300)], h, 130); fence(m, [(1000, 1180), (1900, 1240), (2060, 640)], h, 130); fence(m, [(-820, 1330), (160, 1420), (220, 900)], h, 130, skip=(4,))
    bx = float(np.interp(0, *zip(*[(x - 0 * z, x) for x, z in brook]))) if 0 else -1440.; bz = 390.; yb = max(float(h(bx - 260, bz)), float(h(bx + 260, bz))) + 10
    for k in range(17): t = (k - 8) / 8; m.box("plank", (-17, -8, -92), (15, 4, 92), 90, .22, (bx + t * 280, yb + 46 * (1 - t * t), bz - t * 62))
    for s in (-1, 1):
        for k in range(5): t = (k - 2) / 2; m.box("plank", (-6, -60, -6), (6, 78, 6), 70, .22, (bx + t * 262 + s * 20, yb + 46 * (1 - t * t), bz - t * 58 + s * 88))
    b.take(m); clear = lambda x, z, lo: float(min(path_dist(x, z, lane), path_dist(x, z, up))) > lo and float(path_dist(x, z, brook)) > lo * .8 + 60 and all(math.hypot(x - a, z - c) > 470 for a, c, *_ in homes) and math.hypot(x - mx, z - mz) > 420 and math.hypot(x, z) > 620
    for k, (x, z) in enumerate(scatter(15, -2800, 2900, -2300, 2300, lambda x, z: clear(x, z, 240), 61, 560)): tree(b, (x, float(h(x, z)), z), r.uniform(430, 640), 1100 + k, "leaf2" if k % 4 == 1 else "leaf")
    for k, (x, z) in enumerate(scatter(90, -4100, 4100, -4100, 4100, lambda x, z: math.hypot(x, z) > 2500 and clear(x, z, 230), 62, 230)): pine(b, (x, float(h(x, z)), z), r.uniform(460, 800), 1200 + k)
    tufts(b, "tuft", scatter(420, -2700, 2700, -2300, 2300, lambda x, z: clear(x, z, 150), 63), h, 58, 7); tufts(b, "flower", scatter(110, -2300, 2300, -1900, 1900, lambda x, z: clear(x, z, 150), 64), h, 50, 8); tufts(b, "flower2", scatter(90, -2300, 2300, -1900, 1900, lambda x, z: clear(x, z, 150), 65), h, 50, 9)
    for k in range(40): i = r.integers(2, len(brook) - 2); s = r.uniform(18, 52); x, z = brook[i][0] + r.uniform(-1, 1) * 170, brook[i][1] + r.uniform(-1, 1) * 170; blob(b, "stone", (x, float(h(x, z)) + 4, z), (s * 1.2, s * .8, s), 1300 + k, n=1)
    w = Bmd().mat("glint", glint(128, 82), 2, True, True, 1).mat("brook", water((20, 72, 98), (92, 160, 172), 81), 2, True); bl = np.array(brook); d = np.gradient(bl, axis=0); d /= np.hypot(*d.T)[:, None]; base = [float(max(h(x + 330 * e[1], z - 330 * e[0]), -200) + h(x - 330 * e[1], z + 330 * e[0])) / 2 for (x, z), e in zip(bl, d)]; lev = np.minimum.accumulate(np.convolve(np.pad([float(h(x, z)) for x, z in bl], 3, "edge"), np.ones(7) / 7, "valid") + 48)
    line = [((x, l, z), (e[1], 0, -e[0]), 165.) for (x, z), e, l in zip(bl, d, lev)]; ed = [(-1, .15), (-.7, .85), (0, .95), (.7, .85), (1, .15)]; ribbon(w, "brook", line, ed, 330, (.5, .5, .5), .5); ribbon(w, "glint", line, [(k, a * .7) for k, a in ed], 260, (.45, .48, .5), .8, 3)
    sails = Bmd().mat("plank", D.wood((92, 66, 42), (176, 134, 88), 4, 47)).mat("cloth", D.plaster((196, 186, 160), (246, 240, 222), 57)); sails.take(mill_sails(), size=1.1, tint=1.05)
    for _, gg in sails.m.values(): gg["p"] = [v @ rot_y(-.25).T for v in gg["p"]]; gg["n"] = [v @ rot_y(-.25).T for v in gg["n"]]
    fl = np.random.default_rng(4); N = 240; keys = [(int(f), k) for f, k in zip(np.linspace(0, N, 25), fl.uniform(.72, 1.1, 25))]; keys[-1] = (N, keys[0][1]); tones = lambda c: [(f, *[x * k for x in c]) for f, k in keys]; soft = lambda c: [(f, *[x * (1 + (k - .9) * .35) for x in c]) for f, k in keys[::3]]
    H6 = day()
    for i, k in enumerate((.55, 0, 0, .35, .85, 1)): H6[i]["lamps"] = [(255 * k, 168 * k, 82 * k)] * 4
    H6[5].update(amb=(44, 54, 94), moon=(24, 36, 70))
    scene("C_VILLAGE", stage(H6, fog=(4500, 15000)), [], room([(x + 44, float(h(x, z)) + 188, z - 19, 420) for x, z in lamps]), [("bmdr/model1.bmd", w), ("btk/model1.btk", btk(240, {"brook": (0, -2), "glint": (0, -4)})), ("bmdr/model.bmd", g), ("bmdr/things.bmd", b), ("bmdr/lights.bmd", lit), ("brk/lights.brk", brk(N, {"window": soft((150, 84, 26)), "lamp": tones((205, 124, 46))})), ("bmdr/sails.bmd", sails), ("bck/sails.bck", bck_turn(360, hub, -.25)), ("bmdr/smoke.bmd", smk), ("btk/smoke.btk", btk(300, {"smoke": (0, 1)})), ("bmdr/halo.bmd", glow), ("brk/halo.brk", brk(N, {"halo": tones((150, 84, 28))}))],
          {"eye": [-1250, float(h(-1250, 1050)) + 300, 1050], "look_at": [500, 250, -700], "hour": 20.6})


SCENES = {"canyon": canyon, "field": field, "village": village}
if __name__ == "__main__":
    for n in sys.argv[1:] or SCENES: SCENES[n]()
