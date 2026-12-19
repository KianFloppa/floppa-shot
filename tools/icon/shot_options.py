"""Five new Floppa Shot icon ideas next to the current one, same family look (dark tile, paper, orange)."""
import math, sys
import cairocffi as cairo

_src = open("/home/claude/icon-work/shot_icon.py").read().split("A=sys.argv")[0]
exec(_src)
draw_current = draw

TAU = 2 * math.pi


def tile(c, s):
    rrect(c, 8 * s, 8 * s, 240 * s, 240 * s, 52 * s)
    c.set_source_rgb(*DARK)
    c.fill()


def brackets(c, s, X0, Y0, X1, Y1, L, col, lw):
    c.set_source_rgb(*col)
    c.set_line_width(lw * s)
    c.set_line_cap(cairo.LINE_CAP_ROUND)
    c.set_line_join(cairo.LINE_JOIN_ROUND)
    for cx, cy, dx, dy in [(X0, Y0, 1, 1), (X1, Y0, -1, 1), (X0, Y1, 1, -1), (X1, Y1, -1, -1)]:
        c.move_to((cx + dx * L) * s, cy * s)
        c.line_to(cx * s, cy * s)
        c.line_to(cx * s, (cy + dy * L) * s)
        c.stroke()


def opt_a(c, s):
    """Aperture: six shutter blades, a screenshot as a camera shot."""
    tile(c, s)
    cx, cy, R = 128 * s, 128 * s, 80 * s
    c.arc(cx, cy, R, 0, TAU)
    c.set_source_rgb(*ORANGE)
    c.fill()
    # blades: lines from the rim, each tangent to the inner hole, give the classic iris look
    r = 30 * s
    c.set_source_rgb(*DARK)
    c.set_line_width(7 * s)
    for k in range(6):
        a = k * TAU / 6
        px, py = cx + r * math.cos(a), cy + r * math.sin(a)
        dx, dy = -math.sin(a), math.cos(a)
        c.move_to(px - dx * 4 * s, py - dy * 4 * s)
        c.line_to(px + dx * 120 * s, py + dy * 120 * s)
        c.stroke()
    c.arc(cx, cy, r, 0, TAU)
    c.fill()
    # clip the blade lines to the disc edge
    c.set_source_rgb(*DARK)
    c.set_line_width(26 * s)
    c.arc(cx, cy, R + 13 * s, 0, TAU)
    c.stroke()
    c.arc(cx, cy, R, 0, TAU)
    c.set_source_rgb(*PAPER)
    c.set_line_width(8 * s)
    c.stroke()


def opt_b(c, s):
    """Selection: bold orange corners, a dashed area being dragged, the pointer at its corner."""
    tile(c, s)
    brackets(c, s, 46, 46, 210, 210, 40, ORANGE, 14)
    c.set_source_rgb(*PAPER)
    c.set_line_width(6 * s)
    c.set_dash([14 * s, 10 * s])
    c.rectangle(78 * s, 78 * s, 82 * s, 70 * s)
    c.stroke()
    c.set_dash([])
    # mouse pointer at the dragged corner
    x, y, k = 152 * s, 140 * s, 3.6 * s
    pts = [(0, 0), (0, 17), (4.2, 13.2), (7.2, 19.6), (9.8, 18.4), (6.9, 12.2), (12.2, 12.2)]
    c.move_to(x, y)
    for px, py in pts[1:]:
        c.line_to(x + px * k, y + py * k)
    c.close_path()
    c.set_source_rgb(*DARK)
    c.set_line_width(9 * s)
    c.set_line_join(cairo.LINE_JOIN_ROUND)
    c.stroke_preserve()
    c.set_source_rgb(*PAPER)
    c.fill()


def opt_c(c, s):
    """Crop marks: two L shapes (the crop tool) that overlap into a frame, one orange, one paper."""
    tile(c, s)
    c.set_line_cap(cairo.LINE_CAP_SQUARE)
    c.set_line_join(cairo.LINE_JOIN_MITER)
    c.set_line_width(22 * s)
    c.set_source_rgb(*PAPER)
    c.move_to(84 * s, 40 * s)
    c.line_to(84 * s, 172 * s)
    c.line_to(216 * s, 172 * s)
    c.stroke()
    c.set_source_rgb(*ORANGE)
    c.move_to(40 * s, 84 * s)
    c.line_to(172 * s, 84 * s)
    c.line_to(172 * s, 216 * s)
    c.stroke()


def opt_d(c, s):
    """Snip: a picture card whose corner is cut off along an orange dashed line and lifted away."""
    tile(c, s)
    x, y, w, h = 50 * s, 62 * s, 156 * s, 132 * s
    cut = 70 * s
    # card without the corner
    c.move_to(x, y)
    c.line_to(x + w - cut, y)
    c.line_to(x + w, y + cut)
    c.line_to(x + w, y + h)
    c.line_to(x, y + h)
    c.close_path()
    c.set_source_rgb(*PAPER)
    c.fill()
    # a small picture on it: sun and hills
    c.set_source_rgb(*ORANGE)
    c.arc(x + 42 * s, y + 46 * s, 15 * s, 0, TAU)
    c.fill()
    c.set_source_rgb(*INK)
    c.move_to(x, y + h)
    c.line_to(x + 52 * s, y + 70 * s)
    c.line_to(x + 92 * s, y + 104 * s)
    c.line_to(x + 118 * s, y + 84 * s)
    c.line_to(x + w, y + 122 * s)
    c.line_to(x + w, y + h)
    c.close_path()
    c.fill()
    # the cut-off corner, lifted up and right
    ox, oy = 18 * s, -20 * s
    c.move_to(x + w - cut + ox + 6 * s, y + oy)
    c.line_to(x + w + ox, y + oy)
    c.line_to(x + w + ox, y + cut + oy - 6 * s)
    c.close_path()
    c.set_source_rgb(*PAPER)
    c.fill()
    # the cut line
    c.set_source_rgb(*ORANGE)
    c.set_line_width(7 * s)
    c.set_dash([12 * s, 8 * s])
    c.set_line_cap(cairo.LINE_CAP_ROUND)
    c.move_to(x + w - cut - 14 * s, y - 14 * s)
    c.line_to(x + w + 14 * s, y + cut + 14 * s)
    c.stroke()
    c.set_dash([])


def opt_e(c, s):
    """Shot and record: corner brackets around an orange record dot inside a paper ring."""
    tile(c, s)
    brackets(c, s, 50, 50, 206, 206, 38, PAPER, 13)
    c.arc(128 * s, 128 * s, 50 * s, 0, TAU)
    c.set_source_rgb(*PAPER)
    c.set_line_width(10 * s)
    c.stroke()
    c.arc(128 * s, 128 * s, 32 * s, 0, TAU)
    c.set_source_rgb(*ORANGE)
    c.fill()


OPTS = [("Current", None), ("A  Shutter", opt_a), ("B  Pick an area", opt_b), ("C  Crop marks", opt_c), ("D  Snip", opt_d), ("E  Shot + record", opt_e)]


def render(fn, size):
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    c = cairo.Context(surf)
    fn(c, size / 256)
    return surf


def sheet(out):
    big, gap = 256, 60
    W = len(OPTS) * (big + gap) + gap
    H = 520
    surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
    c = cairo.Context(surf)
    c.set_source_rgb(0.93, 0.93, 0.94)
    c.paint()
    c.select_font_face("Atkinson Hyperlegible", 0, 1)
    for i, (name, fn) in enumerate(OPTS):
        x = gap + i * (big + gap)
        if fn is None:
            draw_current(big, "/tmp/cur256.png")
            for n in (48, 32, 16):
                draw_current(n, f"/tmp/cur{n}.png")
            imgs = {n: cairo.ImageSurface.create_from_png(f"/tmp/cur{n}.png") for n in (256, 48, 32, 16)}
        else:
            imgs = {n: render(fn, n) for n in (256, 48, 32, 16)}
        c.set_source_surface(imgs[256], x, 40)
        c.paint()
        # small sizes, like the taskbar and the window title
        sx = x + 30
        for n in (48, 32, 16):
            c.set_source_surface(imgs[n], sx, 330)
            c.paint()
            sx += n + 26
        # a dark strip too (dark taskbar)
        c.set_source_rgb(0.12, 0.12, 0.13)
        c.rectangle(x, 400, big, 60)
        c.fill()
        sx = x + 30
        for n in (48, 32, 16):
            c.set_source_surface(imgs[n], sx, 400 + (60 - n) / 2)
            c.paint()
            sx += n + 26
        c.set_source_rgb(0.1, 0.1, 0.12)
        c.set_font_size(26)
        e = c.text_extents(name)
        c.move_to(x + big / 2 - e[4] / 2, 500)
        c.show_text(name)
        if fn is None:
            c.set_source_rgb(*ORANGE)
            c.set_line_width(4)
            c.rectangle(x - 16, 24, big + 32, 486)
            c.stroke()
    surf.write_to_png(out)


if __name__ == "__main__":
    sheet(sys.argv[1])
