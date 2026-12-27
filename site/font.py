#!/usr/bin/env python3
"""Makes the web font out of the app's own letters, app/core/src/font.rs.

There, a letter is a few lines with round ends. A web font needs outlines, so every line becomes one here.
Needs nothing but Python:  python3 site/font.py
"""
import math
import re
import struct
import zlib
from pathlib import Path

HERE = Path(__file__).parent
SOURCE = (HERE / "../app/core/src/font.rs").read_text()
EM = 2000
ROUND = 0.5523
BESIDE = 0.057
# File, weight for the browser, and how wide the line is, for letters of height 1.
WEIGHTS = [("denkink-regular", 400, 0.082), ("denkink-bold", 700, 0.128)]


def letters():
    """Every letter up to the end of Latin, and signs. What each is made of is explained in font.rs."""
    text = re.search(r'const LETTERS: &str = "\\\n(.*?)";', SOURCE, re.S)[1]
    all_ = {}
    for row in text.split("\n"):
        row = re.sub(r"\\(.)", r"\1", row)
        c, path = row[0], row[2:]
        if not 0x370 <= ord(c) < 0x530:
            all_[c] = read(path)
    marks = {"dots": "m -9 0 l -9 1 m 9 0 l 9 1", "acute": "m -4 -3 l 6 9"}
    for name, mark in marks.items():
        pairs = re.search(rf'\("{name}", "(.*?)"\)', SOURCE)[1]
        for c, base in zip(pairs[::2], pairs[1::2]):
            if base in all_ and ord(c) < 0x370:
                lines = all_[base]
                x = [p[0] for l in lines for p in ends(l)]
                at = ((min(x) + max(x)) / 2, 83 if base.isupper() else 65)
                all_[c] = lines + read(mark, at)
    return all_


def read(path, at=(0, 0)):
    """Lines as lists of Bezier curves, in hundredths."""
    words = path.split()
    lines, i = [], 0

    def point():
        nonlocal i
        i += 2
        return (float(words[i - 2]) + at[0], float(words[i - 1]) + at[1])

    def quarter(a, b, across):
        corner = (b[0], a[1]) if across else (a[0], b[1])
        near = lambda q: tuple(q[k] + (corner[k] - q[k]) * ROUND for k in (0, 1))
        return (a, near(a), near(b), b)

    now = None
    while i < len(words):
        what = words[i]
        i += 1
        if what == "m":
            now = point()
            lines.append([])
        elif what == "o":
            (x, y), i = point(), i + 2
            rx, ry = float(words[i - 2]), float(words[i - 1])
            p = [(x, y + ry), (x - rx, y), (x, y - ry), (x + rx, y), (x, y + ry)]
            lines.append([quarter(p[k], p[k + 1], k % 2 == 0) for k in range(4)])
        elif what == "l":
            to = point()
            lines[-1].append((now, now, to, to))
            now = to
        elif what in "hv":
            to = point()
            lines[-1].append(quarter(now, to, what == "h"))
            now = to
        elif what == "c":
            b, c, to = point(), point(), point()
            lines[-1].append((now, b, c, to))
            now = to
    return lines


def ends(line):
    return [q[0] for q in line] + [line[-1][3]]


def is_straight(q):
    return q[0] == q[1] and q[2] == q[3]


def on(q, t):
    """Point and direction."""
    a, b, c, d = q
    if is_straight(q):
        way = (d[0] - a[0], d[1] - a[1])
        p = (a[0] + way[0] * t, a[1] + way[1] * t)
    else:
        u = 1 - t
        p = tuple(u**3 * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t**3 * d[k] for k in (0, 1))
        way = tuple(3 * u * u * (b[k] - a[k]) + 6 * u * t * (c[k] - b[k]) + 3 * t * t * (d[k] - c[k]) for k in (0, 1))
    long = math.hypot(*way) or 1.0
    return p, (way[0] / long, way[1] / long)


def smooth_parts(line):
    """A line is cut at its corners. The round ends of the parts make a round corner."""
    parts = [[line[0]]]
    for q in line[1:]:
        (_, a), (_, b) = on(parts[-1][-1], 1), on(q, 0)
        if a[0] * b[0] + a[1] * b[1] > 0.995:
            parts[-1].append(q)
        else:
            parts.append([q])
    return parts


def outline(part, half):
    """Closed curves of (point, direction) around a part."""
    way = []
    for q in part:
        steps = 1 if is_straight(q) else 6
        way += [on(q, k / steps) for k in range(0 if not way else 1, steps + 1)]
    side = lambda s: [((p[0] - d[1] * half * s, p[1] + d[0] * half * s), d) for p, d in way]
    back = lambda all_: [(p, (-d[0], -d[1])) for p, d in reversed(all_)]
    (a, da), (b, db) = way[0], way[-1]
    if math.dist(a, b) < 1e-6 and len(part) > 1:
        # A ring: the outer edge clockwise, and the hole the other way.
        least = min(max(p[k] for p, _ in way) - min(p[k] for p, _ in way) for k in (0, 1)) / 2
        area = sum(p[0] * q[1] - q[0] * p[1] for (p, _), (q, _) in zip(way, way[1:]))
        outer, inner = (side(1), side(-1)) if area < 0 else (back(side(-1)), back(side(1)))
        hole = [back(inner)[:-1]] if least > half * 1.05 else []
        return [outer[:-1]] + hole

    def cap(m, d):
        """Half a circle in front of the end."""
        out = []
        for k in range(1, 4):
            turn = math.pi / 2 - k * math.pi / 4
            c, s = math.cos(turn), math.sin(turn)
            n = (d[0] * c - d[1] * s, d[0] * s + d[1] * c)
            out.append(((m[0] + n[0] * half, m[1] + n[1] * half), (n[1], -n[0])))
        return out

    return [side(1) + cap(b, db) + back(side(-1)) + cap(a, (-da[0], -da[1]))]


def quadratic(curve):
    """TrueType points (x, y, on the curve): between two points, where their directions meet."""
    out = []
    for i, (p, d) in enumerate(curve):
        q, e = curve[(i + 1) % len(curve)]
        out.append((p[0], p[1], 1))
        cross = d[0] * e[1] - d[1] * e[0]
        if abs(cross) > 0.02:
            t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / cross
            m = (p[0] + d[0] * t, p[1] + d[1] * t)
            if 0 < t < 2 * math.dist(p, q):
                out.append((*m, 0))
    scaled = [(round(x * EM / 100), round(y * EM / 100), f) for x, y, f in out]
    return [p for i, p in enumerate(scaled) if p != scaled[i - 1]]


def glyph(lines, width, c):
    """Outlines and how wide the letter is with the room beside it."""
    # Also between the ends of a curve: a bracket is widest in its middle.
    x = [on(q, k / 8)[0][0] for l in lines for q in l for k in range(9)]
    left, right = min(x), max(x)
    if c.isdigit():
        left, right = 2, 42
    if c == "j":
        left = 5
    move = (BESIDE + width / 2) * 100 - left
    curves = [k for l in lines for part in smooth_parts(l) for k in outline(part, width * 50)]
    curves = [[((p[0] + move, p[1]), d) for p, d in k] for k in curves]
    return [quadratic(k) for k in curves], round((right - left + (width + 2 * BESIDE) * 100) * EM / 100)


def glyf(contours):
    if not contours:
        return b"", (0, 0, 0, 0)
    all_ = [p for k in contours for p in k]
    box = (min(p[0] for p in all_), min(p[1] for p in all_), max(p[0] for p in all_), max(p[1] for p in all_))
    out = struct.pack(">hhhhh", len(contours), *box)
    last = -1
    for k in contours:
        last += len(k)
        out += struct.pack(">H", last)
    out += struct.pack(">H", 0)
    # Bit 6 of the first flag: the outlines overlap.
    out += bytes(p[2] | (64 if i == 0 else 0) for i, p in enumerate(all_))
    for axis in (0, 1):
        before = 0
        for p in all_:
            out += struct.pack(">h", p[axis] - before)
            before = p[axis]
    return out + b"\0" * (-len(out) % 4), box


def cmap(codes):
    """Format 4, one segment for each run of letters."""
    runs = []
    for i, c in enumerate(codes):
        if runs and c == runs[-1][1] + 1:
            runs[-1][1] = c
        else:
            runs.append([c, c, i + 1])
    runs.append([0xFFFF, 0xFFFF, 0])
    n = len(runs)
    power = 2 ** int(math.log2(n))
    end = b"".join(struct.pack(">H", r[1]) for r in runs)
    start = b"".join(struct.pack(">H", r[0]) for r in runs)
    delta = b"".join(struct.pack(">H", (r[2] - r[0]) % 65536 if r[2] else 1) for r in runs)
    head = struct.pack(">HHHH", n * 2, power * 2, int(math.log2(power)), (n - power) * 2)
    body = head + end + b"\0\0" + start + delta + b"\0\0" * n
    table = struct.pack(">HHH", 4, len(body) + 6, 0) + body
    return struct.pack(">HHHHI", 0, 1, 3, 1, 12) + table


def names(weight):
    style = "Bold" if weight == 700 else "Regular"
    all_ = [(0, "Copyright 2026 deemkeen (botgarten). AGPL-3.0-only"), (1, "Denkink"), (2, style), (3, f"Denkink {style}")]
    all_ += [(4, f"Denkink {style}"), (5, "Version 1.0"), (6, f"Denkink-{style}")]
    head, text = struct.pack(">HHH", 0, len(all_), 6 + 12 * len(all_)), b""
    for i, value in all_:
        raw = value.encode("utf-16-be")
        head += struct.pack(">HHHHHH", 3, 1, 0x409, i, len(raw), len(text))
        text += raw
    return head + text


def font(weight, width):
    all_ = letters()
    codes = sorted([ord(c) for c in all_] + [0x20, 0xA0])
    box = [[], round((0.3 if width < 0.1 else 0.27) * EM)]
    made = [glyph(read("m 3 0 l 3 70 l 42 70 l 42 0 l 3 0"), width, "\0")]
    made += [box if c in (0x20, 0xA0) else glyph(all_[chr(c)], width, chr(c)) for c in codes]

    data, loca, boxes = b"", [0], []
    for contours, _ in made:
        raw, b = glyf(contours)
        data += raw
        loca.append(len(data))
        boxes.append(b)
    wide = [w for _, w in made]
    x0, y0 = min(b[0] for b in boxes), min(b[1] for b in boxes)
    x1, y1 = max(b[2] for b in boxes), max(b[3] for b in boxes)
    up, down = round(0.95 * EM), round(0.27 * EM)
    bold = weight == 700
    points = max(sum(map(len, c)) for c, _ in made)
    lines = max(len(c) for c, _ in made)
    n = len(made)
    tables = {
        b"OS/2": struct.pack(">HhHHHhhhhhhhhhhh", 4, sum(wide) // n, weight, 5, 0, *[round(v * EM) for v in (0.6, 0.6, 0, 0.14, 0.6, 0.6, 0, 0.45, width, 0.3)], 0)
        + bytes(10) + struct.pack(">IIII", 3, 0, 0, 0) + b"DENK"
        + struct.pack(">HHHhhhHHII", 0x20 if bold else 0x40, codes[0], codes[-1], up, -down, 0, up, down, 1, 0)
        + struct.pack(">hhHHH", round(0.5 * EM), round(0.7 * EM), 0, 0x20, 1),
        b"cmap": cmap(codes),
        b"glyf": data,
        b"head": struct.pack(">IIIIHHqqhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 0xB, EM, 0, 0, x0, y0, x1, y1, int(bold), 8, 2, 1, 0),
        b"hhea": struct.pack(">IhhhHhhhhhhhhhhhH", 0x10000, up, -down, 0, max(wide), x0, 0, x1, 1, 0, 0, 0, 0, 0, 0, 0, n),
        b"hmtx": b"".join(struct.pack(">Hh", w, b[0]) for w, b in zip(wide, boxes)),
        b"loca": b"".join(struct.pack(">I", v) for v in loca),
        b"maxp": struct.pack(">IHHHHHHHHHHHHHH", 0x10000, n, points, lines, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": names(weight),
        b"post": struct.pack(">IIhhIIIII", 0x30000, 0, round(-0.12 * EM), round(width * EM), 0, 0, 0, 0, 0),
    }
    return tables


def total(raw):
    raw += b"\0" * (-len(raw) % 4)
    return sum(struct.unpack(f">{len(raw) // 4}I", raw)) % 2**32


def woff(tables):
    """The tables, each of them compressed. The head has a sum over the font as it is without that."""
    n = len(tables)
    power = 2 ** int(math.log2(n))
    head = struct.pack(">IHHHH", 0x10000, n, power * 16, int(math.log2(power)), (n - power) * 16)
    at, plain = 12 + 16 * n, total(head)
    for tag, raw in sorted(tables.items()):
        plain += total(tag + struct.pack(">III", total(raw), at, len(raw))) + total(raw)
        at += len(raw) + (-len(raw) % 4)
    size = at
    sums = {tag: total(raw) for tag, raw in tables.items()}
    h = tables[b"head"]
    tables[b"head"] = h[:8] + struct.pack(">I", (0xB1B0AFBA - plain) % 2**32) + h[12:]
    index, body, at = b"", b"", 44 + 20 * n
    for tag, raw in sorted(tables.items()):
        small = zlib.compress(raw, 9)
        small = small if len(small) < len(raw) else raw
        index += tag + struct.pack(">IIII", at + len(body), len(small), len(raw), sums[tag])
        body += small + b"\0" * (-len(small) % 4)
    top = struct.pack(">4sIIHHIHHIIIII", b"wOFF", 0x10000, at + len(body), n, 0, size, 1, 0, 0, 0, 0, 0, 0)
    return top + index + body


for name, weight, width in WEIGHTS:
    raw = woff(font(weight, width))
    (HERE / "public/fonts" / f"{name}.woff").write_bytes(raw)
    print(name, len(raw))
