#!/usr/bin/env python3
"""Draws the cursors of Darial UI and packs them, together with Bibata Modern Classic, for the program.

    pip install cairosvg pillow
    python3 build.py [folder of github.com/ful1e5/Bibata_Cursor]

Without that folder the Bibata pack is left as it is. Own sets: GPL-3.0, like the program. Bibata: GPL-3.0, Abdulkaiz Khatri.
"""
import io, math, os, re, struct, sys
import cairosvg
from PIL import Image, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../../crates/shell/cursors")
SIZES = [32, 48, 64, 96, 128]
# The order is that of ROLES in crates/shell/src/cursors.rs.
ROLES = ["Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS", "SizeWE", "SizeNWSE", "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person"]
FRAMES = 28
# How much of the picture a drawing takes: next to the cursors of Windows the full size looks heavy.
SCALE = 0.85


def fill(d, t=""):
    return ("fill", d, 0, t)


def line(d, w, t=""):
    return ("line", d, w, t)


def poly(pts):
    return "M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + "Z"


def circle(x, y, r):
    return f"M{x - r} {y}A{r} {r} 0 1 0 {x + r} {y}A{r} {r} 0 1 0 {x - r} {y}Z"


def arc(x, y, r, a, b):
    p = lambda t: (x + r * math.sin(math.radians(t)), y - r * math.cos(math.radians(t)))
    (x0, y0), (x1, y1) = p(a), p(b)
    return f"M{x0:.2f} {y0:.2f}A{r} {r} 0 {int((b - a) % 360 > 180)} 1 {x1:.2f} {y1:.2f}"


class Style:
    """How a set fills and edges its shapes."""
    edge, rim, defs, body = "#fff", 9.0, "", "#000"
    round = 10.0
    # Widths of the arrows for sizes, of the cross and of the text cursor.
    beam, cross, text = 22, 11, 14.5

    def svg(self, parts, over=""):
        def layer(extra, colour):
            out = ""
            for kind, d, w, t in parts:
                t = f' transform="{t}"' if t else ""
                if kind == "fill":
                    grow = self.round + 2 * extra
                    out += f'<path d="{d}"{t} fill="{colour}" stroke="{colour}" stroke-width="{grow}"/>'
                else:
                    out += f'<path d="{d}"{t} fill="none" stroke="{colour}" stroke-width="{w + 2 * extra}"/>'
            return f'<g stroke-linejoin="round" stroke-linecap="round">{out}</g>'

        return f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 {256 / SCALE:.3f} {256 / SCALE:.3f}"><defs>{self.defs}</defs>{layer(self.rim, self.edge)}{layer(0, self.body)}{over}</svg>'


class Gorge(Style):
    """Black glass: a graphite gleam from above on a classic arrow."""
    name, title = "gorge", "Gorge"
    rim = 8.0
    defs = '<linearGradient id="b" gradientUnits="userSpaceOnUse" x1="40" y1="20" x2="190" y2="235"><stop offset="0" stop-color="#5a5f70"/><stop offset=".38" stop-color="#15161c"/><stop offset="1" stop-color="#000"/></linearGradient>'
    body = "url(#b)"
    hot = (54, 22)
    arrow = [(58, 28), (58, 196), (97, 160), (122, 218), (150, 206), (125, 149), (178, 146)]

    def pointer(self, s=1.0):
        t = f"translate({54 * (1 - s):.2f} {22 * (1 - s):.2f}) scale({s})"
        gleam = f'<g transform="{t}"><path d="M66 52 L66 150" stroke="#fff" stroke-opacity=".34" stroke-width="7" stroke-linecap="round"/></g>'
        return [fill(poly(self.arrow), t)], gleam

    def busy(self, x, y, r, n):
        a = n * 360 / FRAMES
        w = r * 0.30
        return [line(circle(x, y, r), w)], f'<path d="{arc(x, y, r, a, a + 100)}" fill="none" stroke="#8fb4ff" stroke-width="{w * .62:.1f}" stroke-linecap="round"/>'


class Facets(Style):
    """The same net of points and lines as on the planet."""
    name, title = "facets", "Facets"
    edge, rim, round = "#fff", 7.0, 5.0
    hot = (48, 20)
    pts = [(52, 26), (62, 216), (112, 152), (206, 128)]

    def pointer(self, s=1.0):
        t = f"translate({48 * (1 - s):.2f} {20 * (1 - s):.2f}) scale({s})"
        a, b, m, c = self.pts
        l, r, mid = (57, 121), (129, 77), (82, 89)
        tone = [((a, l, mid), "#4b5060"), ((a, mid, r), "#353945"), ((l, b, m), "#0b0c10"), ((l, m, mid), "#20222b"), ((mid, m, r), "#111218"), ((r, m, c), "#000")]
        over = "".join(f'<path d="{poly(p)}" fill="{k}" stroke="{k}" stroke-width="1"/>' for p, k in tone)
        for p, q in [(l, mid), (mid, r), (l, m), (mid, m), (r, m), (a, mid)]:
            over += f'<path d="M{p[0]} {p[1]}L{q[0]} {q[1]}" stroke="#fff" stroke-opacity=".62" stroke-width="3.4"/>'
        for p in [l, r, mid, m]:
            over += f'<circle cx="{p[0]}" cy="{p[1]}" r="5.4" fill="#fff"/>'
        return [fill(poly(self.pts), t)], f'<g transform="{t}">{over}</g>'

    def busy(self, x, y, r, n):
        a = n * 60 / FRAMES
        p = [(x + r * math.sin(math.radians(a + i * 60)), y - r * math.cos(math.radians(a + i * 60))) for i in range(6)]
        over = "".join(f'<path d="M{x} {y}L{q[0]:.1f} {q[1]:.1f}" stroke="#fff" stroke-opacity=".55" stroke-width="{r * .06:.1f}"/>' for q in p)
        over += f'<path d="{poly(p)}" fill="none" stroke="#fff" stroke-opacity=".75" stroke-width="{r * .07:.1f}"/>'
        lit = n * 6 / FRAMES
        for i, q in enumerate(p + [(x, y)]):
            far = min((i - lit) % 6, (lit - i) % 6) if i < 6 else 3
            over += f'<circle cx="{q[0]:.1f}" cy="{q[1]:.1f}" r="{r * (.20 - .05 * min(far, 2)):.1f}" fill="{"#8fb4ff" if far < 1 else "#fff"}"/>'
        return [fill(poly(p))], over


class Drop(Style):
    """A drop of ink, round and without a tail."""
    name, title = "drop", "Drop"
    rim, round = 9.0, 8.0
    hot = (44, 30)

    @staticmethod
    def shape():
        (tx, ty), (cx, cy), r = (50, 36), (122, 122), 54
        d = math.hypot(cx - tx, cy - ty)
        base, open_ = math.atan2(cy - ty, cx - tx), math.asin(r / d)
        l = math.sqrt(d * d - r * r)
        p, q = [(tx + l * math.cos(base + s * open_), ty + l * math.sin(base + s * open_)) for s in (1, -1)]
        return f"M{tx} {ty}L{q[0]:.2f} {q[1]:.2f}A{r} {r} 0 1 1 {p[0]:.2f} {p[1]:.2f}Z"

    def pointer(self, s=1.0):
        t = f"translate({44 * (1 - s):.2f} {30 * (1 - s):.2f}) scale({s})"
        return [fill(self.shape(), t)], f'<g transform="{t}"><path d="{arc(122, 122, 38, 95, 165)}" fill="none" stroke="#fff" stroke-opacity=".85" stroke-width="8" stroke-linecap="round"/><circle cx="104" cy="154" r="4.500" fill="#fff" fill-opacity=".85"/></g>'

    def busy(self, x, y, r, n):
        a = n * 360 / FRAMES
        out = []
        for i in range(6):
            t = math.radians(a + i * 60)
            # The first is the largest, the others follow and shrink.
            out.append(fill(circle(x + r * math.sin(t), y - r * math.cos(t), r * (0.10 + 0.035 * i))))
        return out, ""


class Classic(Style):
    """Plain and matt: a slim black arrow with a thin white edge."""
    name, title = "classic", "Classic"
    rim, round = 7.5, 3.0
    hot = (56, 22)
    arrow = [(60, 30), (60, 187), (94, 155), (117, 210), (141, 200), (118, 146), (166, 144)]
    beam, cross, text = 15, 8, 10

    def pointer(self, s=1.0):
        return [fill(poly(self.arrow), f"translate({56 * (1 - s):.2f} {22 * (1 - s):.2f}) scale({s})")], ""

    def busy(self, x, y, r, n):
        # A disc with a tail of light that runs around and fades.
        a, over = n * 360 / FRAMES, ""
        for i in range(24):
            over += f'<path d="{arc(x, y, r * .62, a - i * 11 - 13, a - i * 11)}" fill="none" stroke="#fff" stroke-opacity="{(1 - i / 24) ** 1.5:.3f}" stroke-width="{r * .2:.1f}"/>'
        t = math.radians(a)
        over += f'<circle cx="{x + r * .62 * math.sin(t):.2f}" cy="{y - r * .62 * math.cos(t):.2f}" r="{r * .1:.2f}" fill="#fff"/>'
        return [fill(circle(x, y, r))], over


def heads(length, w=22):
    """A line with an arrow head on both ends, lying down, around the middle."""
    n, h = length, 20 + w * .64
    return [line(f"M{128 - n + 26} 128H{128 + n - 26}", w), fill(poly([(128 - n, 128), (128 - n + h, 128 - h * .92), (128 - n + h, 128 + h * .92)])), fill(poly([(128 + n, 128), (128 + n - h, 128 - h * .92), (128 + n - h, 128 + h * .92)]))]


def turned(parts, deg):
    return [(k, d, w, f"rotate({deg} 128 128)") for k, d, w, _ in parts]


def hand():
    """A pointing hand: one finger up, three bent, and the thumb."""
    palm = "M84 138 L188 138 L188 172 C188 214 168 236 136 236 C108 236 96 222 84 200 Z"
    parts = [fill(palm), line("M100 140V46", 26), line("M129 136V112", 25), line("M156 140V118", 24), line("M181 146V128", 22), line("M88 186L62 152", 25)]
    folds = "".join(f'<path d="M{x} {y}V{y + 34}" stroke="#fff" stroke-opacity=".5" stroke-width="5" stroke-linecap="round"/>' for x, y in [(115, 118), (143, 122), (169, 128)])
    return parts, folds


def question(x, y):
    return [line(f"M{x - 22} {y - 30}a23 23 0 1 1 31 20c-8 5 -9 8 -9 24", 17), line(f"M{x} {y + 42}v.1", 20)]


def roles(st):
    """Role → list of frames, each `(parts, over)`, and the hot spot."""
    mid = (128, 128)
    out = {"Arrow": ([st.pointer()], st.hot)}
    small, over = st.pointer(0.84)
    out["Help"] = ([(small + question(196, 74), over)], st.hot)
    out["AppStarting"] = ([(lambda b: (small + b[0], over + b[1]))(st.busy(186, 196, 34, n)) for n in range(FRAMES)], st.hot)
    out["Wait"] = ([st.busy(128, 128, 76, n) for n in range(FRAMES)], mid)
    out["Crosshair"] = ([([line("M128 40V104", st.cross), line("M128 152V216", st.cross), line("M40 128H104", st.cross), line("M152 128H216", st.cross), line("M128 128V128.100", st.cross + 2)], "")], mid)
    out["IBeam"] = ([([line("M128 66V190", st.text), line("M100 48C116 48 128 54 128 68C128 54 140 48 156 48", st.text), line("M100 208C116 208 128 202 128 188C128 202 140 208 156 208", st.text)], "")], mid)
    pen = [fill("M52 204 L64 160 L158 66 L190 98 L96 192 Z"), fill("M170 54 L180 44 C188 36 196 38 204 46 L210 52 C218 60 220 68 212 76 L202 86 Z")]
    out["NWPen"] = ([(pen, '<path d="M76 170L160 86" stroke="#fff" stroke-opacity=".4" stroke-width="7" stroke-linecap="round"/>')], (47, 209))
    out["No"] = ([([line(circle(128, 128, 68), 26), line("M81 81L175 175", 26)], "")], mid)
    for r, deg in [("SizeWE", 0), ("SizeNS", 90), ("SizeNWSE", 45), ("SizeNESW", -45)]:
        out[r] = ([(turned(heads(96, st.beam), deg), "")], mid)
    out["SizeAll"] = ([(turned(heads(102, st.beam - 2), 0) + turned(heads(102, st.beam - 2), 90), "")], mid)
    out["UpArrow"] = ([([line("M128 72V212", 30), fill(poly([(128, 34), (76, 98), (180, 98)]))], "")], (128, 24))
    parts, folds = hand()
    out["Hand"] = ([(parts, folds)], (100, 28))
    pin = "M186 232C186 232 146 190 146 158A40 40 0 1 1 226 158C226 190 186 232 186 232Z"
    out["Pin"] = ([(small + [fill(pin)], over + '<circle cx="186" cy="158" r="14" fill="#fff"/>')], st.hot)
    out["Person"] = ([(small + [fill(circle(190, 146, 21)), fill("M150 226C150 194 166 182 190 182C214 182 230 194 230 226Z")], over)], st.hot)
    return out


def png(svg, size):
    big = Image.open(io.BytesIO(cairosvg.svg2png(bytestring=svg.encode(), output_width=size * 4, output_height=size * 4))).convert("RGBA")
    return big.resize((size, size), Image.LANCZOS)


def shaded(im):
    """A soft shadow, so that a black cursor stands off a black window as well."""
    n = im.width
    a = im.getchannel("A").filter(ImageFilter.GaussianBlur(n / 32)).point(lambda v: int(v * 0.42))
    under = Image.new("RGBA", im.size, (0, 0, 0, 0))
    under.paste(Image.merge("RGBA", (*[Image.new("L", im.size, 0)] * 3, a)), (round(n / 64), round(n / 32)))
    return Image.alpha_composite(under, im)


def pack(name, roles_):
    """`roles_`: role → (frames, hot), a frame being a dict size → picture. All numbers are little-endian u16, lengths are u32."""
    b = bytearray(b"DCUR") + struct.pack("<H", len(ROLES))
    for r in ROLES:
        frames, hot = roles_[r]
        b += struct.pack("<HHHH", len(frames), len(frames[0]), *(round(h * 65535 / 256) for h in hot))
        for f in frames:
            for size, im in sorted(f.items()):
                o = io.BytesIO()
                im.save(o, "PNG", compress_level=9)
                d = o.getvalue()
                b += struct.pack("<HI", size, len(d)) + d
    os.makedirs(OUT, exist_ok=True)
    with open(os.path.join(OUT, name + ".pack"), "wb") as f:
        f.write(b)
    print(name, len(b) // 1024, "KB")


def sizes_for(n):
    # A moving cursor has many pictures: fewer sizes keep it small.
    return SIZES if n == 1 else [32, 48, 64]


def own(st):
    done = {}
    for r, (frames, hot) in roles(st).items():
        done[r] = ([{s: shaded(png(st.svg(*f), s)) for s in sizes_for(len(frames))} for f in frames], [h * SCALE for h in hot])
    pack(st.name, done)
    return done


BIBATA = {"Arrow": ("left_ptr", 55, 17), "Help": ("question_arrow", 42, 86), "AppStarting": ("left_ptr_watch", 55, 17), "Wait": ("wait", 128, 128), "Crosshair": ("crosshair", 128, 128), "IBeam": ("xterm", 128, 128), "NWPen": ("pencil", 46, 211), "No": ("circle", 55, 17), "SizeNS": ("sb_v_double_arrow", 128, 128), "SizeWE": ("sb_h_double_arrow", 128, 128), "SizeNWSE": ("bd_double_arrow", 128, 128), "SizeNESW": ("fd_double_arrow", 128, 128), "SizeAll": ("move", 128, 128), "UpArrow": ("right_ptr", 204, 17), "Hand": ("hand2", 114, 18), "Pin": ("pin", 55, 17), "Person": ("person", 55, 17)}


def bibata(src):
    done = {}
    for r, (n, x, y) in BIBATA.items():
        p = os.path.join(src, "svg/modern", n)
        files = [os.path.join(p, f) for f in sorted(os.listdir(p))] if os.path.isdir(p) else [p + ".svg"]
        files = files[:: max(1, round(len(files) / FRAMES))]
        frames = []
        for f in files:
            s = open(f).read()
            for a, b in [("#00FF00", "#000000"), ("#0000FF", "#FFFFFF"), ("#FF0000", "#000000"), ("#F00\\b", "#000000")]:
                s = re.sub(a, b, s, flags=re.I)
            one = {}
            for size in sizes_for(len(files)):
                # In its own large set for Windows the drawing takes four fifths of the picture; here it shrinks like ours.
                inner, im = round(size * 0.81 * SCALE), Image.new("RGBA", (size, size), (0, 0, 0, 0))
                im.paste(png(s, inner), (0, 0))
                one[size] = im
            frames.append(one)
        done[r] = (frames, (x * 0.81 * SCALE, y * 0.81 * SCALE))
        print(r, len(frames))
    pack("bibata", done)
    return done


if __name__ == "__main__":
    all_ = [own(s()) for s in (Classic, Gorge, Facets, Drop)]
    if len(sys.argv) > 1:
        all_.append(bibata(sys.argv[1]))
    show_at = lambda f: f[96] if 96 in f else f[64].resize((96, 96), Image.LANCZOS)
    # One picture to look at, and for the page of the project.
    show = [r for r in ROLES if r not in ("SizeNS", "SizeNESW")]
    sheet = Image.new("RGBA", (len(show) * 104 + 16, len(all_) * 112 + 8), (96, 118, 190, 255))
    for y, d in enumerate(all_):
        for x, r in enumerate(show):
            fr = d[r][0]
            sheet.alpha_composite(show_at(fr[len(fr) // 5]), (x * 104 + 12, y * 112 + 12))
    sheet.convert("RGB").save(os.path.join(HERE, "../../docs/images/cursors.png"))
