#!/usr/bin/env python3

import math
import sys

from PIL import Image, ImageDraw

S = 16
PAL = {
    "k": (22, 24, 64),
    "n": (0, 9, 67),
    "b": (245, 233, 224),
    "g": (196, 186, 182),
    "l": (141, 142, 181),
    "m": (98, 100, 150),
    "t": (30, 158, 166),
    "d": (5, 92, 108),
    "o": (244, 142, 36),
    "y": (250, 208, 80),
    "r": (214, 58, 58),
    "e": (70, 168, 84),
    "u": (58, 108, 220),
    "w": (255, 255, 255),
    "s": (120, 112, 112),
}

class Icon:
    def __init__(self):
        self.p = [["." for _ in range(S)] for _ in range(S)]
        self.post = []

    def late(self, x, y, c):
        self.post.append((x, y, c))

    def arc(self, cx, cy, r0, r1, a0, a1, c):
        for y in range(S):
            for x in range(S):
                d = math.hypot(x + 0.5 - cx, y + 0.5 - cy)
                a = math.degrees(math.atan2(-(y + 0.5 - cy), x + 0.5 - cx)) % 360
                ok = a0 <= a <= a1 if a0 <= a1 else (a >= a0 or a <= a1)
                if r0 <= d <= r1 and ok:
                    self.px(x, y, c)

    def px(self, x, y, c):
        if 0 <= x < S and 0 <= y < S:
            self.p[y][x] = c

    def get(self, x, y):
        return self.p[y][x] if 0 <= x < S and 0 <= y < S else "."

    def line(self, x0, y0, x1, y1, c):
        dx, dy = abs(x1 - x0), -abs(y1 - y0)
        sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
        err = dx + dy
        while True:
            self.px(x0, y0, c)
            if x0 == x1 and y0 == y1:
                break
            e2 = 2 * err
            if e2 >= dy:
                err += dy
                x0 += sx
            if e2 <= dx:
                err += dx
                y0 += sy

    def rect(self, x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                self.px(x, y, c)

    def frame(self, x0, y0, x1, y1, c):
        self.line(x0, y0, x1, y0, c)
        self.line(x0, y1, x1, y1, c)
        self.line(x0, y0, x0, y1, c)
        self.line(x1, y0, x1, y1, c)

    def disc(self, cx, cy, r, c):
        for y in range(S):
            for x in range(S):
                if (x - cx) ** 2 + (y - cy) ** 2 <= r * r + 0.3:
                    self.px(x, y, c)

    def ring(self, cx, cy, r, c, a0=0, a1=360):
        for y in range(S):
            for x in range(S):
                d = math.hypot(x - cx, y - cy)
                a = math.degrees(math.atan2(-(y - cy), x - cx)) % 360
                inside = a0 <= a <= a1 if a0 <= a1 else (a >= a0 or a <= a1)
                if abs(d - r) < 0.55 and inside:
                    self.px(x, y, c)

    def poly(self, pts, c):
        for y in range(S):
            for x in range(S):
                if inside(pts, x + 0.5, y + 0.5):
                    self.px(x, y, c)

    def art(self, rows, ox=0, oy=0):
        for j, row in enumerate(rows):
            for i, ch in enumerate(row):
                if ch != ".":
                    self.px(ox + i, oy + j, ch)

    def outline(self):
        out = [r[:] for r in self.p]
        for y in range(S):
            for x in range(S):
                if self.p[y][x] != ".":
                    continue
                for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    c = self.get(x + dx, y + dy)
                    if c not in (".", "k"):
                        out[y][x] = "k"
                        break
        self.p = out
        for x, y, c in self.post:
            self.px(x, y, c)
        return self

def inside(pts, x, y):
    n, j, res = len(pts), len(pts) - 1, False
    for i in range(n):
        xi, yi = pts[i]
        xj, yj = pts[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            res = not res
        j = i
    return res

CUBE = [
    "......kk......",
    "....kkbbkk....",
    "..kkbbbbbbkk..",
    "kkbbbbbbbbbbkk",
    "klkkbbbbbbkktk",
    "klllkkbbkktttk",
    "klllllkktttttk",
    "kllllllttttttk",
    "kllllllttttttk",
    "kllllllttttttk",
    "kllllllttttttk",
    "kkllllltttttkk",
    "..kkllltttkk..",
    "....kkltkk....",
    "......kk......",
]

SMALL_CUBE = [
    "....kk....",
    "..kkbbkk..",
    "kkbbbbbbkk",
    "klkkbbkktk",
    "klllkktttk",
    "kllllttttk",
    "kllllttttk",
    "kkllltttkk",
    "..kkltkk..",
    "....kk....",
]

def cube(ic, x=1, y=0):
    ic.art(CUBE, x, y)

def small_cube(ic, x, y):
    ic.art(SMALL_CUBE, x, y)

def arrow(ic, x0, y0, x1, y1, c, head=2):
    a = math.atan2(y1 - y0, x1 - x0)
    dx, dy = math.cos(a), math.sin(a)
    ic.line(x0, y0, round(x1 - dx * head), round(y1 - dy * head), c)
    tx, ty = x1 + 0.5 + dx * 0.7, y1 + 0.5 + dy * 0.7
    bx, by = tx - dx * (head + 1.2), ty - dy * (head + 1.2)
    w = head + 0.4
    ic.poly([(tx, ty), (bx - dy * w, by + dx * w), (bx + dy * w, by - dx * w)], c)

def square(ic, x0, y0, x1, y1, fill="g", edge="s"):
    ic.rect(x0, y0, x1, y1, fill)
    ic.frame(x0, y0, x1, y1, edge)

def dots_corners(ic, x0, y0, x1, y1, c):
    for x, y in ((x0, y0), (x1, y0), (x0, y1), (x1, y1)):
        ic.px(x, y, c)

def surface(ic, heights, c="l", top="b"):
    for x, h in enumerate(heights):
        if h is None:
            continue
        ic.rect(x, h, x, 14, c)
        ic.px(x, h, top)

GLYPH = {
    "X": ["k.k", "k.k", ".k.", "k.k", "k.k"],
    "Y": ["k.k", "k.k", ".k.", ".k.", ".k."],
    "Z": ["kkk", "..k", ".k.", "k..", "kkk"],
    "U": ["k.k", "k.k", "k.k", "k.k", "kkk"],
    "V": ["k.k", "k.k", "k.k", "k.k", ".k."],
    "+": ["...", ".k.", "kkk", ".k.", "..."],
}

def glyph(ic, ch, x, y, c="k"):
    for j, row in enumerate(GLYPH[ch]):
        for i, v in enumerate(row):
            if v == "k":
                ic.late(x + i, y + j, c)

def brush(ic, tip="t"):
    ic.line(13, 1, 9, 5, "d")
    ic.line(14, 2, 10, 6, "d")
    ic.line(12, 1, 8, 5, "d")
    ic.rect(7, 6, 8, 7, "s")
    ic.px(6, 7, "s")
    ic.px(8, 8, "s")
    ic.poly([(2, 14), (3, 9), (6, 8), (8, 10), (7, 13)], tip)
    ic.px(4, 10, "w")

ICONS = []

def icon(name, label):
    def deco(f):
        ICONS.append((name, label, f))
        return f
    return deco

@icon("TabView", "View")
def _(ic):
    ic.art([
        "......kkkk......",
        "....kkbbbbkk....",
        "..kkbbbbbbbbkk..",
        ".kbbbbkkkkbbbbk.",
        "kbbbbktwttkbbbbk",
        "kbbbktddddtkbbbk",
        "kbbbktddddtkbbbk",
        ".kbbbkttttkbbbk.",
        "..kkbbkkkkbbkk..",
        "....kkbbbbkk....",
        "......kkkk......",
    ], 0, 2)

@icon("TabShape", "Shape")
def _(ic):
    cube(ic, 1, 1)
    for x, y in ((7, 1), (1, 4), (14, 4), (7, 7), (1, 12), (14, 12), (7, 15)):
        ic.late(x, y, "o")
        ic.late(x + 1 if x != 14 else x, y, "o")

@icon("TabSculpt", "Sculpt")
def _(ic):
    surface(ic, [None, 12, 10, 8, 7, 7, 8, 9, 9, 8, 7, 8, 10, 12, None, None], "l", "b")
    ic.line(15, 0, 11, 4, "d")
    ic.line(14, 0, 10, 4, "d")
    ic.arc(8.5, 6.5, 1.2, 2.9, 0, 360, "s")

@icon("TabUv", "UV")
def _(ic):
    for (x, y, c) in ((6, 0, "b"), (2, 4, "l"), (6, 4, "g"), (10, 4, "t"), (6, 8, "b"), (6, 12, "l")):
        ic.rect(x, y, x + 3, y + 3, c)

@icon("TabPaint", "Paint")
def _(ic):
    brush(ic, "t")

@icon("TabProject", "Project")
def _(ic):
    ic.poly([(6, 2), (6, 6), (12, 13), (15, 8)], "y")
    small_cube(ic, 6, 6)
    ic.rect(0, 1, 6, 6, "n")
    ic.poly([(1, 6), (3, 3), (5, 5), (6, 4), (6, 6)], "t")
    ic.px(4, 2, "y")

@icon("TabRig", "Rig")
def _(ic):
    ic.line(3, 12, 12, 3, "b")
    ic.line(4, 12, 12, 4, "b")
    ic.line(3, 11, 11, 3, "b")
    for cx, cy in ((2, 11), (4, 13), (11, 2), (13, 4)):
        ic.disc(cx, cy, 1.4, "b")
    ic.line(5, 11, 11, 5, "g")

@icon("Undo", "Undo")
def _(ic):
    ic.arc(9, 8.5, 2.5, 5, 270, 90, "t")
    ic.rect(5, 4, 9, 5, "t")
    ic.rect(4, 11, 9, 12, "t")
    ic.poly([(0.6, 4.8), (5.5, 0.8), (5.5, 8.8)], "t")

@icon("Redo", "Redo")
def _(ic):
    ic.arc(7, 8.5, 2.5, 5, 90, 270, "t")
    ic.rect(6, 4, 10, 5, "t")
    ic.rect(6, 11, 11, 12, "t")
    ic.poly([(15.4, 4.8), (10.5, 0.8), (10.5, 8.8)], "t")

def face_sq(ic, fill="g"):
    ic.rect(2, 3, 13, 12, fill)
    ic.frame(2, 3, 13, 12, "s")

@icon("SelVertex", "Vertex")
def _(ic):
    face_sq(ic)
    dots_corners(ic, 2, 3, 13, 12, "m")
    ic.rect(11, 1, 14, 4, "o")
    ic.rect(12, 2, 13, 3, "y")

@icon("SelEdge", "Edge")
def _(ic):
    face_sq(ic)
    ic.rect(12, 2, 14, 13, "o")
    ic.line(13, 3, 13, 12, "y")

@icon("SelFace", "Face")
def _(ic):
    face_sq(ic, "o")
    ic.rect(4, 5, 11, 10, "y")
    ic.frame(2, 3, 13, 12, "o")

@icon("PickBox", "Click / box")
def _(ic):
    for x in range(1, 13, 2):
        ic.px(x, 1, "o")
        ic.px(x + 1, 11, "o")
    for y in range(1, 12, 2):
        ic.px(1, y, "o")
        ic.px(12, y + 1, "o")
    ic.art([
        "k.....",
        "kk....",
        "kwk...",
        "kwwk..",
        "kwwwk.",
        "kwwkkk",
        "kkwk..",
        "...k..",
    ], 7, 7)

@icon("PickBrush", "Brush")
def _(ic):
    ic.ring(7, 8, 6, "o")
    for x, y in ((5, 6), (9, 7), (6, 10), (8, 11), (4, 9)):
        ic.px(x, y, "o")
    ic.px(10, 10, "m")
    ic.px(13, 3, "m")
    ic.px(2, 14, "m")

@icon("Knife", "Knife")
def _(ic):
    ic.poly([(1, 15), (2, 11), (10, 3), (13, 6), (5, 13)], "w")
    ic.line(2, 13, 10, 5, "g")
    ic.rect(10, 1, 11, 2, "d")
    ic.poly([(10, 3), (13, 0), (16, 3), (13, 6)], "d")

@icon("Move", "Move")
def _(ic):
    ic.rect(7, 2, 8, 13, "t")
    ic.rect(2, 7, 13, 8, "t")
    ic.poly([(7.5, -0.5), (11, 3), (4, 3)], "t")
    ic.poly([(7.5, 16), (11, 12.5), (4, 12.5)], "t")
    ic.poly([(-0.5, 7.5), (3, 4), (3, 11)], "t")
    ic.poly([(16, 7.5), (12.5, 4), (12.5, 11)], "t")

@icon("Rotate", "Rotate")
def _(ic):
    ic.ring(7.5, 7.5, 5.5, "t", 120, 60)
    ic.ring(7.5, 7.5, 4.5, "t", 120, 60)
    ic.poly([(8, 0), (8, 6), (12, 3)], "t")
    ic.disc(7.5, 7.5, 1, "o")

@icon("Scale", "Scale")
def _(ic):
    square(ic, 1, 7, 8, 14, "b", "s")
    ic.frame(1, 1, 14, 14, "s")
    for i in range(1, 15, 2):
        ic.px(i, 1, "g")
        ic.px(14, i, "g")
    arrow(ic, 5, 10, 12, 3, "t", 3)

def grid9(ic, pattern):
    for j in range(3):
        for i in range(3):
            c = pattern[j][i]
            x, y = 2 + i * 5, 2 + j * 5
            ic.rect(x, y, x + 1, y + 1, {"o": "o", "g": "m", "y": "y"}[c])

@icon("SelAll", "All")
def _(ic):
    ic.frame(0, 0, 15, 15, "g")
    grid9(ic, ["ooo", "ooo", "ooo"])

@icon("SelNone", "None")
def _(ic):
    ic.frame(0, 0, 15, 15, "g")
    grid9(ic, ["ggg", "ggg", "ggg"])

@icon("SelInvert", "Invert")
def _(ic):
    ic.frame(0, 0, 15, 15, "g")
    grid9(ic, ["oog", "ogg", "ggo"])
    ic.line(13, 3, 3, 13, "s")

@icon("SelLinked", "Linked")
def _(ic):
    def link(x0, y0, c):
        ic.rect(x0 + 1, y0, x0 + 7, y0 + 5, c)
        ic.rect(x0, y0 + 1, x0 + 8, y0 + 4, c)
        ic.rect(x0 + 3, y0 + 2, x0 + 5, y0 + 3, ".")
    link(0, 3, "t")
    link(7, 7, "o")
    ic.rect(7, 7, 8, 8, "t")
    for (x, y) in ((6, 5), (6, 6), (9, 9), (9, 10)):
        ic.late(x, y, "k")

@icon("SelGrow", "Grow")
def _(ic):
    ic.rect(6, 6, 9, 9, "o")
    arrow(ic, 7, 5, 7, 1, "t", 2)
    arrow(ic, 8, 10, 8, 14, "t", 2)
    arrow(ic, 5, 8, 1, 8, "t", 2)
    arrow(ic, 10, 7, 14, 7, "t", 2)

@icon("SelShrink", "Shrink")
def _(ic):
    ic.rect(6, 6, 9, 9, "o")
    ic.frame(0, 0, 15, 15, "g")
    arrow(ic, 7, 1, 7, 4, "t", 1)
    arrow(ic, 8, 14, 8, 11, "t", 1)
    arrow(ic, 1, 8, 4, 8, "t", 1)
    arrow(ic, 14, 7, 11, 7, "t", 1)

@icon("Extrude", "Extrude")
def _(ic):
    ic.rect(2, 10, 13, 14, "l")
    ic.rect(8, 10, 13, 14, "t")
    ic.rect(4, 5, 11, 9, "o")
    ic.line(4, 5, 11, 5, "y")
    arrow(ic, 7, 9, 7, 0, "y", 2)
    ic.line(8, 9, 8, 1, "y")

@icon("Duplicate", "Duplicate")
def _(ic):
    square(ic, 1, 1, 9, 9, "g", "s")
    square(ic, 6, 6, 14, 14, "o", "o")
    ic.rect(7, 7, 13, 13, "y")

@icon("Inset", "Inset")
def _(ic):
    square(ic, 1, 1, 14, 14, "g", "s")
    for i in range(3):
        ic.px(1 + i * 2 + 1, 1 + i * 2 + 1, "s")
        ic.px(14 - i * 2 - 1, 1 + i * 2 + 1, "s")
        ic.px(1 + i * 2 + 1, 14 - i * 2 - 1, "s")
        ic.px(14 - i * 2 - 1, 14 - i * 2 - 1, "s")
    square(ic, 5, 5, 10, 10, "y", "o")

@icon("Subdivide", "Subdivide")
def _(ic):
    square(ic, 1, 1, 14, 14, "g", "s")
    ic.line(7, 1, 7, 14, "o")
    ic.line(8, 1, 8, 14, "o")
    ic.line(1, 7, 14, 7, "o")
    ic.line(1, 8, 14, 8, "o")

@icon("MergeCentre", "Merge at centre")
def _(ic):
    for (x0, y0, x1, y1) in ((0, 0, 5, 5), (15, 0, 10, 5), (0, 15, 5, 10), (15, 15, 10, 10)):
        arrow(ic, x0, y0, x1, y1, "t", 2)
    ic.rect(6, 6, 9, 9, "o")
    ic.rect(7, 7, 8, 8, "y")

@icon("MergeDistance", "Merge by distance")
def _(ic):
    for a in range(0, 360, 30):
        r = math.radians(a)
        ic.px(round(7.5 + math.cos(r) * 6.5), round(7.5 - math.sin(r) * 6.5), "s")
    ic.rect(5, 6, 6, 7, "o")
    ic.rect(8, 5, 9, 6, "o")
    ic.rect(7, 9, 8, 10, "o")

@icon("Fill", "Fill")
def _(ic):
    ic.poly([(2, 13), (8, 2), (14, 13)], "o")
    ic.poly([(4.5, 11.5), (8, 5), (11.5, 11.5)], "y")
    for x, y in ((1, 13), (8, 1), (14, 13)):
        ic.rect(x, y, x + 1, y + 1, "m")

@icon("Dissolve", "Dissolve")
def _(ic):
    square(ic, 1, 1, 14, 14, "g", "s")
    for y in range(2, 14, 3):
        ic.px(7, y, "o")
        ic.px(8, y, "o")
    ic.px(4, 5, "w")
    ic.px(11, 10, "w")
    ic.px(10, 4, "w")

@icon("BevelEdges", "Bevel edges")
def _(ic):
    ic.rect(1, 1, 14, 14, "g")
    for y in range(16):
        for x in range(16):
            if x > 8 and y < 7 and math.hypot(x + 0.5 - 8.5, y + 0.5 - 7) > 6:
                ic.px(x, y, ".")
    ic.arc(8.5, 7, 4, 6, 0, 90, "o")
    ic.arc(8.5, 7, 4.6, 5.3, 20, 70, "y")
    ic.frame(1, 1, 1, 14, "s")
    ic.line(1, 14, 14, 14, "s")
    ic.line(1, 1, 8, 1, "s")
    ic.line(14, 7, 14, 14, "s")

@icon("BevelCorners", "Bevel corners")
def _(ic):
    square(ic, 1, 1, 14, 14, "g", "s")
    ic.poly([(9, 1), (15, 1), (15, 7)], ".")
    for y in range(16):
        for x in range(16):
            if x - y > 8:
                ic.px(x, y, ".")
    ic.line(9, 1, 14, 6, "o")
    ic.line(9, 2, 13, 6, "o")
    ic.px(14, 7, "s")
    ic.px(8, 1, "s")

@icon("LoopCut", "Loop cut")
def _(ic):
    cube(ic, 1, 1)
    ic.line(1, 9, 7, 12, "o")
    ic.line(8, 12, 14, 9, "o")
    ic.line(1, 8, 7, 11, "y")
    ic.line(8, 11, 14, 8, "y")

@icon("Bisect", "Bisect")
def _(ic):
    square(ic, 2, 2, 13, 13, "g", "s")
    ic.line(0, 12, 15, 3, "o")
    ic.line(0, 13, 15, 4, "o")
    for y in range(16):
        for x in range(16):
            if ic.get(x, y) == "g" and y < 12 - x * 0.6:
                ic.px(x, y, "b")

@icon("Flip", "Flip")
def _(ic):
    ic.poly([(1, 11), (14, 11), (14, 13), (1, 13)], "g")
    ic.line(1, 11, 14, 11, "s")
    arrow(ic, 5, 10, 5, 1, "t", 2)
    arrow(ic, 10, 1, 10, 9, "o", 2)
    ic.line(10, 1, 10, 0, "o")

@icon("Smooth", "Smooth")
def _(ic):
    pts = [(0, 5), (3, 1), (6, 6), (9, 1), (12, 6), (15, 2)]
    for (a, b) in zip(pts, pts[1:]):
        ic.line(a[0], a[1], b[0], b[1], "s")
    for x in range(16):
        y = 12 - round(1.4 * math.sin((x / 15) * math.pi))
        ic.px(x, y, "t")
        ic.px(x, y + 1, "t")
    arrow(ic, 7, 7, 7, 9, "o", 1)

@icon("Flatten", "Flatten")
def _(ic):
    surface(ic, [None, 11, 9, 10, 8, 11, 10, 9, 11, 8, 10, 9, 11, 10, None, None], "l", "b")
    ic.rect(1, 3, 13, 5, "s")
    ic.line(1, 3, 13, 3, "g")
    ic.rect(6, 0, 8, 2, "d")

def mirror(ic, axis_col, letter):
    ic.poly([(1, 5), (6, 10), (1, 15)], "l")
    ic.poly([(14, 5), (9, 10), (14, 15)], axis_col)
    for y in range(0, 16, 2):
        ic.late(7, y, "s")
        ic.late(8, y + 1, "s")
    glyph(ic, letter, 1, 0, axis_col)
    glyph(ic, letter, 12, 0, axis_col)

@icon("MirrorX", "Mirror X")
def _(ic):
    mirror(ic, "r", "X")

@icon("MirrorY", "Mirror Y")
def _(ic):
    mirror(ic, "e", "Y")

@icon("MirrorZ", "Mirror Z")
def _(ic):
    mirror(ic, "u", "Z")

@icon("Delete", "Delete…")
def _(ic):
    ic.rect(3, 4, 12, 14, "g")
    ic.rect(1, 2, 14, 3, "s")
    ic.rect(6, 0, 9, 1, "s")
    for x in (5, 8, 10):
        ic.line(x, 6, x, 12, "s")

BASE = [None, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, None]

def sculpt(ic, heights, mark=None):
    surface(ic, heights, "l", "b")
    if mark:
        for x, y in mark:
            ic.px(x, y, "o")

@icon("SculptDraw", "Draw")
def _(ic):
    h = BASE[:]
    for x, d in ((5, 1), (6, 2), (7, 3), (8, 3), (9, 2), (10, 1)):
        h[x] -= d
    sculpt(ic, h)
    for x in range(5, 11):
        ic.px(x, h[x], "o")
    arrow(ic, 7, 6, 7, 1, "t", 2)
    ic.line(8, 6, 8, 2, "t")

@icon("SculptClay", "Clay")
def _(ic):
    sculpt(ic, BASE)
    ic.poly([(3, 10), (5, 6), (11, 6), (13, 10)], "o")
    ic.line(5, 6, 11, 6, "y")

@icon("SculptClayStrips", "Clay strips")
def _(ic):
    sculpt(ic, BASE)
    ic.rect(2, 7, 6, 9, "o")
    ic.rect(7, 5, 13, 7, "o")
    ic.line(7, 5, 13, 5, "y")
    ic.line(2, 7, 6, 7, "y")
    ic.rect(7, 8, 13, 9, "l")

@icon("SculptInflate", "Inflate")
def _(ic):
    ic.disc(7.5, 8.5, 4.5, "l")
    ic.disc(6, 7, 1.5, "b")
    for a in (90, 30, 150, 210, 330):
        r = math.radians(a)
        x0, y0 = 7.5 + math.cos(r) * 5.5, 8.5 - math.sin(r) * 5.5
        x1, y1 = 7.5 + math.cos(r) * 7.5, 8.5 - math.sin(r) * 7.5
        ic.line(round(x0), round(y0), round(x1), round(y1), "o")

@icon("SculptSmooth", "Smooth")
def _(ic):
    h = [None, 8, 6, 9, 10, 10, 10, 10, 10, 10, 10, 10, 9, 6, 8, None]
    sculpt(ic, h)
    for x in range(4, 12):
        ic.px(x, 10, "o")
    for (x0, x1) in ((4, 6), (9, 11)):
        ic.line(x0, 7, x1, 7, "t")
    ic.px(7, 6, "t")
    ic.px(8, 6, "t")

@icon("SculptFlatten", "Flatten")
def _(ic):
    h = [None, 11, 9, 12, 8, 8, 8, 8, 8, 8, 8, 8, 12, 10, 11, None]
    sculpt(ic, h)
    for x in range(4, 12):
        ic.px(x, 8, "o")
    ic.rect(3, 2, 12, 4, "s")
    ic.line(3, 2, 12, 2, "g")

@icon("SculptScrape", "Scrape")
def _(ic):
    h = [None, 7, 6, 7, 10, 10, 10, 10, 10, 10, 10, 6, 7, 6, None, None]
    sculpt(ic, h)
    for x in range(4, 11):
        ic.px(x, 10, "o")
    ic.poly([(5, 8), (10, 3), (12, 5), (7, 10)], "s")
    ic.line(11, 4, 14, 1, "d")
    ic.line(12, 4, 15, 1, "d")

@icon("SculptFill", "Fill")
def _(ic):
    h = BASE[:]
    sculpt(ic, h)
    for x in range(4, 12):
        ic.rect(x, 10, x, 12, "l")
    ic.rect(4, 10, 11, 12, "o")
    ic.line(4, 10, 11, 10, "y")
    arrow(ic, 7, 1, 7, 8, "t", 2)
    ic.line(8, 1, 8, 7, "t")
    for x in range(1, 15):
        ic.px(x, 13, "l")

@icon("SculptCrease", "Crease")
def _(ic):
    h = [None, 7, 7, 7, 8, 9, 11, 13, 13, 11, 9, 8, 7, 7, 7, None]
    sculpt(ic, h)
    ic.line(6, 11, 7, 13, "o")
    ic.line(9, 11, 8, 13, "o")
    arrow(ic, 7, 1, 7, 6, "t", 2)
    ic.line(8, 1, 8, 5, "t")

@icon("SculptPinch", "Pinch")
def _(ic):
    h = [None, 11, 11, 11, 10, 9, 7, 5, 5, 7, 9, 10, 11, 11, 11, None]
    sculpt(ic, h)
    arrow(ic, 0, 3, 4, 3, "t", 2)
    arrow(ic, 15, 3, 11, 3, "t", 2)
    ic.px(7, 5, "o")
    ic.px(8, 5, "o")

@icon("SculptGrab", "Grab")
def _(ic):
    ic.art([
        "....kk.kk.......",
        "...kbbkbbkk.....",
        "...kbbkbbkbk....",
        ".kkkbbkbbkbbk...",
        "kbbkbbbbbbbbk...",
        "kbbkbbbbbbbbk...",
        ".kbbbbbbbbbbk...",
        "..kbbbbbbbbk....",
        "...kbbbbbbk.....",
        "....kbbbbk......",
        "....kgggk.......",
    ], 2, 1)
    arrow(ic, 3, 15, 13, 12, "o", 2)

@icon("SculptSnakeHook", "Snake hook")
def _(ic):
    surface(ic, [None, 13, 13, 13, 12, 11, None, None, None, None, None, 11, 12, 13, 13, None], "l", "b")
    ic.poly([(5, 13), (5, 9), (6, 5), (9, 3), (12, 3), (12, 6), (9, 6), (8, 9), (9, 13)], "l")
    ic.line(6, 5, 9, 3, "b")
    ic.line(9, 3, 12, 3, "b")
    ic.px(13, 4, "o")
    ic.px(14, 4, "o")
    ic.px(15, 4, "o")

@icon("SculptLayer", "Layer")
def _(ic):
    sculpt(ic, BASE)
    ic.rect(3, 7, 12, 9, "o")
    ic.line(3, 7, 12, 7, "y")
    ic.rect(3, 9, 12, 9, "d")

@icon("SculptMask", "Mask")
def _(ic):
    sculpt(ic, BASE)
    ic.rect(4, 10, 11, 14, "n")
    ic.line(4, 10, 11, 10, "m")
    for x in range(5, 11, 3):
        ic.line(x, 14, x + 3, 11, "m")

@icon("PaintBrush", "Paint")
def _(ic):
    brush(ic, "o")

@icon("PaintErase", "Erase")
def _(ic):
    ic.poly([(1, 10), (8, 3), (14, 9), (7, 16)], "w")
    ic.poly([(1, 10), (4.5, 6.5), (10.5, 12.5), (7, 16)], "l")
    ic.line(4, 7, 10, 13, "m")
    ic.line(9, 15, 15, 15, "g")

@icon("PaintSmudge", "Smudge")
def _(ic):
    ic.disc(3, 11, 2.5, "t")
    ic.poly([(2, 9), (9, 6.5), (10, 8), (3, 13.5)], "t")
    ic.line(4, 11, 9, 8, "d")
    ic.poly([(8, 8), (13, 1), (15.5, 3), (11, 10)], "b")
    ic.poly([(8, 8), (9.5, 6), (12, 8), (11, 10)], "g")

@icon("PaintClone", "Clone")
def _(ic):
    ic.rect(4, 0, 11, 3, "d")
    ic.rect(6, 4, 9, 8, "d")
    ic.rect(2, 9, 13, 11, "s")
    ic.rect(2, 12, 13, 13, "o")
    ic.line(2, 9, 13, 9, "g")
    ic.px(1, 15, "o")
    ic.px(14, 15, "o")
    ic.line(4, 15, 11, 15, "o")

@icon("PaintBlur", "Blur")
def _(ic):
    ic.poly([(7.5, 0), (13, 9), (11, 14), (4, 14), (2, 9)], "t")
    ic.disc(7.5, 10, 5, "t")
    ic.disc(5.5, 9, 1.4, "w")
    ic.disc(9, 11, 2, "d")

@icon("PaintSharpen", "Sharpen")
def _(ic):
    ic.poly([(7.5, 0), (14, 15), (1, 15)], "t")
    ic.poly([(7.5, 0), (14, 15), (7.5, 15)], "d")
    ic.line(7, 4, 4, 12, "w")

@icon("PaintDodge", "Dodge")
def _(ic):
    ic.disc(9.5, 5.5, 4.5, "y")
    ic.disc(9.5, 5.5, 3, "w")
    ic.line(6, 9, 1, 14, "s")
    ic.line(6, 10, 2, 14, "s")

@icon("PaintBurn", "Burn")
def _(ic):
    ic.poly([(7.5, 0), (12, 6), (13, 11), (10, 15), (5, 15), (2, 11), (4, 6), (6, 8)], "r")
    ic.poly([(8, 5), (10.5, 10), (10, 14), (5, 14), (5, 11), (6.5, 12)], "o")
    ic.poly([(7.5, 10), (9, 13), (6, 13)], "y")

@icon("PaintReplace", "Replace")
def _(ic):
    ic.rect(1, 1, 7, 7, "l")
    ic.rect(8, 9, 14, 15, "t")
    ic.line(9, 3, 12, 3, "o")
    arrow(ic, 12, 3, 12, 7, "o", 2)
    ic.line(6, 13, 3, 13, "o")
    arrow(ic, 3, 13, 3, 9, "o", 2)

@icon("PaintFill", "Fill")
def _(ic):
    ic.arc(6.5, 5.5, 3.6, 4.6, 20, 160, "s")
    ic.poly([(2, 5), (12, 5), (11, 14), (3, 14)], "g")
    ic.rect(2, 4, 11, 5, "t")
    ic.line(3, 7, 10, 7, "b")
    ic.rect(12, 5, 13, 6, "t")
    ic.rect(13, 7, 13, 12, "t")
    ic.rect(12, 13, 15, 14, "t")

@icon("PaintPick", "Eyedropper")
def _(ic):
    ic.poly([(1, 15), (1, 13), (8, 6), (10, 8), (3, 15)], "w")
    ic.poly([(1, 15), (1, 13), (5, 9), (7, 11), (3, 15)], "t")
    ic.poly([(8, 5), (10, 3), (13, 6), (11, 8)], "s")
    ic.disc(12.5, 3, 2.3, "d")

@icon("PaintMovePicture", "Move picture")
def _(ic):
    ic.rect(3, 3, 12, 12, "n")
    ic.poly([(4, 12), (7, 7), (9, 10), (10, 9), (12, 12)], "t")
    ic.px(9, 5, "y")
    for (x0, y0, x1, y1) in ((7, 3, 7, 0), (7, 12, 7, 15), (3, 7, 0, 7), (12, 7, 15, 7)):
        arrow(ic, x0, y0, x1, y1, "o", 1)

@icon("RigWeights", "Paint weights")
def _(ic):
    brush(ic, "r")
    ic.poly([(2, 14), (3, 11), (6, 11), (4, 14)], "u")
    ic.poly([(3, 11), (4, 9.5), (6.5, 9.5), (6, 11)], "e")

@icon("RigPose", "Pose bones")
def _(ic):
    a = math.radians(52)
    ex, ey = 3 + 10 * math.cos(a), 12.5 - 10 * math.sin(a)
    ic.line(3, 12, round(ex), round(ey), "b")
    ic.line(4, 12, round(ex) + 1, round(ey), "b")
    ic.disc(ex + 0.5, ey, 1.5, "b")
    ic.arc(3.5, 12.5, 9, 10.3, 0, 32, "o")
    e = math.radians(34)
    px, py = 3.5 + 9.6 * math.cos(e), 12.5 - 9.6 * math.sin(e)
    tx, ty = -math.sin(e), -math.cos(e)
    ic.poly([(px + tx * 3, py + ty * 3), (px + math.cos(e) * 2.2, py - math.sin(e) * 2.2), (px - math.cos(e) * 2.2, py + math.sin(e) * 2.2)], "o")
    ic.disc(3.5, 12.5, 2, "y")

def weight_op(ic, sym):
    ic.disc(7.5, 7.5, 6.5, "g")
    ic.disc(7.5, 7.5, 5, "r")
    ic.disc(7.5, 7.5, 3.2, "o")
    ic.disc(7.5, 7.5, 1.5, "y")
    if sym == "+":
        ic.rect(7, 2, 8, 13, "w")
        ic.rect(2, 7, 13, 8, "w")
    elif sym == "-":
        ic.rect(2, 7, 13, 8, "w")
    elif sym == "=":
        ic.rect(3, 5, 12, 6, "w")
        ic.rect(3, 9, 12, 10, "w")

@icon("WeightAdd", "Add")
def _(ic):
    weight_op(ic, "+")

@icon("WeightSubtract", "Take away")
def _(ic):
    ic.disc(7.5, 7.5, 6.5, "g")
    ic.disc(7.5, 7.5, 5, "u")
    ic.disc(7.5, 7.5, 3.2, "e")
    ic.rect(2, 7, 13, 8, "w")

@icon("WeightSet", "Set to")
def _(ic):
    weight_op(ic, "=")

@icon("WeightSmooth", "Smooth weights")
def _(ic):
    for x in range(1, 15):
        c = "u" if x < 4 else "e" if x < 7 else "y" if x < 10 else "o" if x < 12 else "r"
        ic.rect(x, 5, x, 10, c)
    for x in range(1, 15):
        ic.px(x, 4 + round(0.0), "g")
    ic.line(1, 12, 14, 12, "s")

@icon("UvPiece", "Whole piece")
def _(ic):
    ic.poly([(1, 4), (6, 1), (13, 3), (14, 10), (9, 14), (2, 12)], "o")
    ic.poly([(3, 5), (6, 3), (11, 4.5), (12, 9.5), (9, 12), (4, 10.5)], "y")
    ic.line(6, 3, 6, 11, "o")
    ic.line(3, 7, 12, 7, "o")

@icon("UvFace", "One face")
def _(ic):
    ic.poly([(1, 4), (6, 1), (13, 3), (14, 10), (9, 14), (2, 12)], "g")
    ic.line(6, 1, 6, 13, "s")
    ic.line(1, 7, 14, 7, "s")
    ic.poly([(6, 7), (14, 7), (13.5, 10), (9, 14), (6, 13)], "o")
    ic.poly([(7.5, 8.5), (12, 8.5), (8.5, 12)], "y")

@icon("UvUnwrap", "Unwrap")
def _(ic):
    small_cube(ic, 5, 0)
    for (i, c) in enumerate("lbt"):
        x = 4 + i * 4
        ic.rect(x, 12, x + 2, 14, c)
        ic.frame(x - 1, 11, x + 3, 15, "k")
    arrow(ic, 1, 2, 1, 13, "o", 1)

@icon("UvProjectView", "Project from view")
def _(ic):
    ic.rect(6, 6, 15, 15, "b")
    for v in (6, 9, 12, 15):
        ic.line(v, 6, v, 15, "k")
        ic.line(6, v, 15, v, "k")
    ic.art([
        "..kkkkk..",
        ".kbbbbbk.",
        "kbktdtkbk",
        "kbkddtkbk",
        ".kbkkkbk.",
        "..kkkkk..",
    ], 0, 0)
    ic.rect(10, 10, 11, 11, "o")
    ic.rect(7, 7, 8, 8, "o")

@icon("Stamp", "STAMP")
def _(ic):
    ic.rect(2, 1, 13, 7, "n")
    ic.poly([(3, 7), (6, 3), (9, 6), (10, 5), (13, 7)], "t")
    ic.px(10, 3, "y")
    arrow(ic, 7, 7, 7, 12, "o", 3)
    ic.line(8, 7, 8, 11, "o")
    ic.rect(1, 13, 14, 14, "l")
    ic.rect(5, 13, 10, 14, "o")

@icon("Help", "Help")
def _(ic):
    ic.disc(7.5, 7.5, 7, "t")
    ic.art([
        ".wwww.",
        "ww..ww",
        "....ww",
        "...ww.",
        "..ww..",
        "..ww..",
        "......",
        "..ww..",
        "..ww..",
    ], 5, 3)

def render():
    out = []
    for name, label, f in ICONS:
        ic = Icon()
        f(ic)
        ic.outline()
        img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        for y in range(S):
            for x in range(S):
                c = ic.p[y][x]
                if c != ".":
                    img.putpixel((x, y), PAL[c] + (255,))
        out.append((name, label, img))
    return out

def main():
    icons = render()
    names = [n for n, _, _ in icons]
    assert len(set(names)) == len(names), "duplicate icon names"
    atlas = Image.new("RGBA", (S * len(icons), S), (0, 0, 0, 0))
    for i, (_, _, img) in enumerate(icons):
        atlas.paste(img, (i * S, 0))
    atlas.save("crates/cubify-app/assets/icons/icons.png")
    with open("crates/cubify-app/src/icons_list.rs", "w") as f:
        f.write("// Generated by tools/icons.py from its drawings: don't edit by hand. Run it again after changing them.\n\n")
        f.write("/// One button icon; its number is its place in assets/icons/icons.png (16 x 16 each, in a row).\n")
        f.write("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[allow(dead_code)]\npub enum Icon {\n")
        for n, label, _ in icons:
            f.write(f"    /// {label}\n    {n},\n")
        f.write("}\n\n")
        f.write(f"/// How many icons the atlas holds.\npub const COUNT: usize = {len(icons)};\n")
    print(len(icons), "icons")
    if len(sys.argv) > 1:
        preview(icons, sys.argv[1])

def preview(icons, path):
    cols = 8
    cw, ch = 190, 150
    rows = (len(icons) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * cw, rows * ch), (212, 208, 200))
    d = ImageDraw.Draw(sheet)
    for i, (name, label, img) in enumerate(icons):
        x, y = (i % cols) * cw, (i // cols) * ch
        big = img.resize((96, 96), Image.NEAREST)
        d.rectangle([x + 8, y + 6, x + 104, y + 102], fill=(212, 208, 200), outline=(128, 128, 128))
        sheet.paste(big, (x + 8, y + 6), big)
        two = img.resize((32, 32), Image.NEAREST)
        d.rectangle([x + 112, y + 6, x + 150, y + 44], fill=(212, 208, 200), outline=(64, 64, 64))
        sheet.paste(two, (x + 115, y + 9), two)
        d.rectangle([x + 112, y + 52, x + 134, y + 74], fill=(28, 34, 48))
        sheet.paste(img, (x + 115, y + 55), img)
        d.rectangle([x + 140, y + 52, x + 162, y + 74], fill=(212, 208, 200))
        sheet.paste(img, (x + 143, y + 55), img)
        d.text((x + 8, y + 108), label, fill=(0, 0, 0))
        d.text((x + 8, y + 124), name, fill=(90, 90, 90))
    sheet.save(path)

if __name__ == "__main__":
    main()
