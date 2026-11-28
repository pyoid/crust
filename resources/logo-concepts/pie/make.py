"""Draws the Crust "Whole pie" logo variations as SVG (120x120 grid).

python make.py  ->  classic.svg, pulled.svg, lattice.svg, blueberry.svg
"""
import math
import os

C = 60.0  # centre of the pie
TILE = os.environ.get("CRUST_TILE", "#1f3a4d")  # deep teal


# Centred exactly: the crust's drop shadow sits 2.5 below it, so the whole
# pie (crust plus shadow) is lifted by half of that.
OX, OY = 0.0, -1.25


def pt(r, deg, dx=0.0, dy=0.0):
    a = math.radians(deg)
    return C + OX + dx + r * math.cos(a), C + OY + dy + r * math.sin(a)


def scallops(lobes=14, inner=35.0, outer=45.0, dy=0.0):
    """A crimped crust edge: a quadratic bump between each pair of valleys."""
    step = 360 / lobes
    x, y = pt(inner, 0, dy=dy)
    d = [f"M{x:.2f} {y:.2f}"]
    for k in range(lobes):
        cx, cy = pt(outer, (k + 0.5) * step, dy=dy)
        x, y = pt(inner, (k + 1) * step, dy=dy)
        d.append(f"Q{cx:.2f} {cy:.2f} {x:.2f} {y:.2f}")
    return " ".join(d) + "Z"


def arc(r, start, end):
    (x1, y1), (x2, y2) = pt(r, start), pt(r, end)
    large = 1 if (end - start) % 360 > 180 else 0
    return f"M{x1:.2f} {y1:.2f} A{r} {r} 0 {large} 1 {x2:.2f} {y2:.2f}"


def wedge(r, start, end, dx=0.0, dy=0.0):
    (x1, y1), (x2, y2) = pt(r, start, dx, dy), pt(r, end, dx, dy)
    return f"M{C + OX + dx:.2f} {C + OY + dy:.2f} L{x1:.2f} {y1:.2f} A{r} {r} 0 0 1 {x2:.2f} {y2:.2f}Z"


CUT = (-78.0, -30.0)  # the missing slice, upper right


def pie(filling, sheen, shade, extra=""):
    """Every layer of the pie, centred, without the cut."""
    return "".join([
        f'<path d="{scallops(dy=2.5)}" fill="#9a5a1c"/>',  # shadow under the crust
        f'<path d="{scallops()}" fill="#e8a54b"/>',  # crust
        f'<circle cx="{C + OX}" cy="{C + OY}" r="29" fill="#c98434"/>',  # rolled inner edge
        f'<circle cx="{C + OX}" cy="{C + OY}" r="25" fill="{filling}"/>',
        extra,
        f'<path d="{arc(19, 200, 250)}" fill="none" stroke="{sheen}" stroke-width="3.5" stroke-linecap="round"/>',
        # Light catching the crust's top-left, on the crust itself.
        f'<path d="{arc(33, 165, 235)}" fill="none" stroke="#f8dfae" stroke-width="2.5" stroke-linecap="round"/>',
    ])


def cut_edges(shade, dx=0.0, dy=0.0):
    """Shadowed faces where the slice was cut out."""
    lines = ""
    for deg in CUT:
        (x, y) = pt(25, deg, dx, dy)
        lines += f'<path d="M{C + OX + dx:.2f} {C + OY + dy:.2f} L{x:.2f} {y:.2f}" stroke="{shade}" stroke-width="3" stroke-linecap="round"/>'
    return lines


def lattice(color):
    strips = ""
    # Shifted with the pie so the strips cross its centre.
    for offset in (-9, 9):
        strips += f'<line x1="{30 + offset + OX}" y1="{30 + OY}" x2="{90 + offset + OX}" y2="{90 + OY}" stroke="#7a3d12" stroke-width="7.5"/>'
        strips += f'<line x1="{30 + offset + OX}" y1="{90 + OY}" x2="{90 + offset + OX}" y2="{30 + OY}" stroke="#7a3d12" stroke-width="7.5"/>'
        strips += f'<line x1="{30 + offset + OX}" y1="{30 + OY}" x2="{90 + offset + OX}" y2="{90 + OY}" stroke="{color}" stroke-width="5"/>'
        strips += f'<line x1="{30 + offset + OX}" y1="{90 + OY}" x2="{90 + offset + OX}" y2="{30 + OY}" stroke="{color}" stroke-width="5"/>'
    return f'<g clip-path="url(#filling)">{strips}</g>'


def svg(body, defs=""):
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" width="512" height="512">'
        f"<defs>{defs}</defs>"
        f'<rect width="120" height="120" rx="28" fill="{TILE}"/>{body}</svg>'
    )


def classic(filling="#b5532a", sheen="#e07a45", shade="#6e2c0e", extra="", defs=""):
    body = pie(filling, sheen, shade, extra)
    body += f'<path d="{wedge(56, *CUT)}" fill="{TILE}"/>' + cut_edges(shade)
    return svg(body, defs)


def pulled():
    """The cut slice slides out a little, as if being served."""
    bisector = sum(CUT) / 2
    dx, dy = (math.cos(math.radians(bisector)) * 8, math.sin(math.radians(bisector)) * 8)
    clip = f'<clipPath id="slice"><path d="{wedge(56, *CUT)}"/></clipPath>'
    body = pie("#b5532a", "#e07a45", "#6e2c0e")
    body += f'<path d="{wedge(56, CUT[0] - 4, CUT[1] + 4)}" fill="{TILE}"/>' + cut_edges("#6e2c0e")
    body += f'<g transform="translate({dx:.2f} {dy:.2f})"><g clip-path="url(#slice)">{pie("#b5532a", "#e07a45", "#6e2c0e")}</g></g>'
    return svg(body, clip)


VARIANTS = {
    "classic": classic(),
    "pulled": pulled(),
    "lattice": classic(extra=lattice("#f0b75e"), defs=f'<clipPath id="filling"><circle cx="{C + OX}" cy="{C + OY}" r="25"/></clipPath>'),
    "blueberry": classic(filling="#2f64d8", sheen="#7ea8ff", shade="#173a8a"),
}

if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    for name, text in VARIANTS.items():
        with open(os.path.join(here, f"{name}.svg"), "w", encoding="utf-8") as file:
            file.write(text)
    print("wrote", ", ".join(VARIANTS))
