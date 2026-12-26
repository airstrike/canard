"""Drawing primitives on a 48-unit em. Paths need no separate stroke outlines."""

INK = "#10353E"
DEEP = "#173E54"
NAVY = "#315976"
WHITE = "#FFFEF7"
ICE = "#D6EAF2"
STEEL = "#80AAC2"
BLUE = "#40B7F7"
COBALT = "#257FD3"
MINT = "#63E0C1"
TEAL = "#13B4A1"
PINE = "#087979"
GOLD = "#FFCF50"
AMBER = "#F39A34"
ORANGE = "#FC813B"
CORAL = "#FF675E"
RED = "#E83F53"
PINK = "#F24F8D"
ROSE = "#FF99AF"
WINE = "#923454"
PLUM = "#8155AC"
LILAC = "#B48BE3"
BROWN = "#633A36"

# Index zero is the unmodified character. Keep these pairs in sync with the
# original hand gestures, including the darker fold color.
SKIN = (
    (GOLD, AMBER),
    ("#FFDFC3", "#DFA078"),
    ("#F2BD91", "#CA8154"),
    ("#D99462", "#A85E39"),
    ("#A96545", "#743E2D"),
    ("#734532", "#482C25"),
)


def path(fill, d):
    return f'<path fill="{fill}" d="{d}"/>'


def line(color, width, d):
    return (
        f'<path fill="none" stroke="{color}" stroke-width="{width}" '
        f'stroke-linecap="round" stroke-linejoin="round" d="{d}"/>'
    )


def dot(color, x, y, r):
    return f'<circle fill="{color}" cx="{x}" cy="{y}" r="{r}"/>'


def oval(color, x, y, rx, ry):
    return f'<ellipse fill="{color}" cx="{x}" cy="{y}" rx="{rx}" ry="{ry}"/>'


def rect(color, x, y, w, h, radius=0):
    return f'<rect fill="{color}" x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}"/>'


def transform(ops, drawing):
    return f'<g transform="{ops}">{drawing}</g>'


def place(drawing, x, y, size=48, tilt=0):
    """Place an em at its center. Positive tilt turns it clockwise."""
    return transform(
        f"translate({x} {y}) rotate({tilt}) scale({size / 48:.6g}) translate(-24 -24)",
        drawing,
    )


def mirror(drawing):
    return transform("translate(48 0) scale(-1 1)", drawing)


def both(half):
    return half + mirror(half)


def heart(color=RED):
    return path(
        color,
        "M24 11C35 -1 49 10 45 22Q42 32 27 43Q24 45 21 43Q6 32 3 22C-1 10 13 -1 24 11Z",
    )
