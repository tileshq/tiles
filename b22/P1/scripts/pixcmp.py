#!/usr/bin/env python3
"""Pixel compare two PNGs. Prints changed px count. Stdlib only."""
import struct
import sys
import zlib


def read_png(path):
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit("not png: " + path)
    pos = 8
    w = h = None
    raw = b""
    bit = color = None
    while pos < len(data):
        ln = struct.unpack(">I", data[pos : pos + 4])[0]
        typ = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + ln]
        pos += 12 + ln
        if typ == b"IHDR":
            w, h, bit, color, comp, filt, inter = struct.unpack(">IIBBBBB", chunk)
            if bit != 8 or inter != 0:
                raise SystemExit("unsupported png %s bit=%s inter=%s" % (path, bit, inter))
        elif typ == b"IDAT":
            raw += chunk
        elif typ == b"IEND":
            break
    decomp = zlib.decompress(raw)
    if color == 6:
        bpp = 4
    elif color == 2:
        bpp = 3
    elif color == 0:
        bpp = 1
    elif color == 4:
        bpp = 2
    else:
        raise SystemExit("unsupported color type %s" % color)
    stride = w * bpp
    rows = []
    i = 0
    prev = bytearray(stride)
    for y in range(h):
        ft = decomp[i]
        i += 1
        row = bytearray(decomp[i : i + stride])
        i += stride
        if ft == 1:
            for x in range(stride):
                left = row[x - bpp] if x >= bpp else 0
                row[x] = (row[x] + left) & 255
        elif ft == 2:
            for x in range(stride):
                row[x] = (row[x] + prev[x]) & 255
        elif ft == 3:
            for x in range(stride):
                left = row[x - bpp] if x >= bpp else 0
                row[x] = (row[x] + ((left + prev[x]) // 2)) & 255
        elif ft == 4:
            for x in range(stride):
                a = row[x - bpp] if x >= bpp else 0
                b = prev[x]
                c = prev[x - bpp] if x >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                row[x] = (row[x] + pr) & 255
        elif ft != 0:
            raise SystemExit("bad filter %s" % ft)
        rows.append(bytes(row))
        prev = row
    return w, h, bpp, rows


def main():
    a, b = sys.argv[1], sys.argv[2]
    box = None
    if len(sys.argv) >= 7:
        box = tuple(int(x) for x in sys.argv[3:7])
    w1, h1, bpp1, r1 = read_png(a)
    w2, h2, bpp2, r2 = read_png(b)
    if (w1, h1) != (w2, h2):
        print("size mismatch %sx%s vs %sx%s" % (w1, h1, w2, h2))
        sys.exit(3)
    x0, y0, x1, y1 = box if box else (0, 0, w1, h1)
    changed = 0
    bpp = min(bpp1, bpp2)
    for y in range(max(0, y0), min(h1, y1)):
        p = r1[y]
        q = r2[y]
        for x in range(max(0, x0), min(w1, x1)):
            i1 = x * bpp1
            i2 = x * bpp2
            if p[i1 : i1 + bpp] != q[i2 : i2 + bpp]:
                changed += 1
    print("changed px = %d" % changed)
    return 0


if __name__ == "__main__":
    sys.exit(main() or 0)
