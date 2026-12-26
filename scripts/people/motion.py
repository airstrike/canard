"""Figures in motion. The profile faces left before directional mirroring."""

from .heads import HAIR, SHIRTS, portrait
from .ink import (
    COBALT,
    CORAL,
    DEEP,
    ICE,
    INK,
    MINT,
    NAVY,
    ORANGE,
    PINK,
    PLUM,
    RED,
    ROSE,
    SKIN,
    STEEL,
    WHITE,
    dot,
    line,
    mirror,
    oval,
    path,
    place,
    rect,
    transform,
)
from .variants import ADULTS, GENDER, colored, pairs, points


class Figure:
    """A reusable cast for walking, dancing and sports."""

    def __init__(self, tone, gender):
        self.tone = tone
        self.gender = gender
        self.skin, self.fold = SKIN[tone]
        self.shirt = SHIRTS[gender]

    def head(self, x, y, size=14, tilt=0):
        return place(portrait(self.tone, self.gender), x, y, size, tilt)

    def profile(self, x, y, size=14, tilt=0):
        # Use fewer details than a portrait, with a nose and a visible ear.
        styles = (
            "M4 18Q4 2 24 2Q45 2 45 23L47 35L32 39L27 28L21 15Z",
            "M3 17L1 5L20 7Q42 -1 45 18L40 30L29 23L22 15Z",
            "M4 18Q3 5 21 2Q39 0 42 15Q53 13 57 5Q59 26 43 27L37 37L29 27L23 13Z",
        )
        face = (
            path(self.skin, "M7 14H37V42H16Q9 42 9 34H2L7 24Z")
            + path(HAIR[self.tone], styles[self.gender])
            + dot(self.skin, 31, 25, 5)
            + dot(INK, 13, 23, 3.1)
        )
        return place(face, x, y, size, tilt)

    def body(self, x, y, tilt=0, *, color=None):
        # Shoulders at y-5 and hips at y+6.
        return transform(
            f"translate({x} {y}) rotate({tilt})",
            path(color or self.shirt, "M-6-3Q-7-8 0-8Q7-8 6-3L5 7H-5Z"),
        )

    def arms(self, d):
        return line(self.skin, 4.5, d)

    def sleeves(self, d):
        return line(self.shirt, 6, d)


def walking(f, cane):
    legs = (
        line(DEEP, 5.8, "M26 26L29 35L37 42")
        + line(NAVY, 6, "M24 26L20 34L14 43")
        + line(COBALT, 4.2, "M14 44H10M37 42L34 44")
    )
    arms = (
        f.arms("M27 17L34 26L38 30")
        + f.sleeves("M27 17L32 23")
        + f.body(25, 20, -6)
        + f.arms("M23 17L19 25L12 26")
        + f.sleeves("M23 17L20 22")
    )
    guide = ""
    if cane:
        guide = line(STEEL, 3, "M4 45L13 24") + line(RED, 3, "M4 45L7 38") + dot(f.skin, 12, 26, 3)
    return legs + arms + f.profile(23, 8, 14) + guide


def wheelchair(f, power):
    chair = (
        line(NAVY, 6.5, "M25 26L14 26L10 38")
        + line(INK, 4.2, "M10 39H5")
        + f.body(26, 20)
        + f.profile(25, 9, 15)
        + line(STEEL, 3.7, "M10 42L18 30H34L38 16H42")
    )
    if power:
        return (
            chair
            + rect(NAVY, 14, 30, 27, 11, 3)
            + dot(DEEP, 17, 42, 4.7)
            + dot(DEEP, 35, 40, 7)
            + dot(MINT, 35, 40, 3)
            + line(INK, 2.7, "M12 21V27H31")
            + dot(CORAL, 12, 20, 3.7)
            + f.arms("M25 16L23 22L15 21")
        )
    return (
        chair
        + dot(NAVY, 31, 34, 13)
        + dot(ICE, 31, 34, 9)
        + dot(COBALT, 31, 34, 4)
        + dot(DEEP, 16, 42, 4.5)
        + f.arms("M25 16L32 19L27 27")
        + f.sleeves("M25 16L30 18")
    )


def directions(f):
    gender = GENDER[f.gender]
    yield points("🚶", gender), walking(f, False)
    yield (
        points("🏃", gender),
        (
            line(DEEP, 6, "M27 26L34 36L42 30")
            + line(COBALT, 4.5, "M42 30L44 34")
            + line(NAVY, 6.5, "M26 26L15 31L11 43")
            + line(COBALT, 4.5, "M11 44H6")
            + f.arms("M21 17L12 23L5 16")
            + f.sleeves("M21 17L15 21")
            + f.body(23, 20, -28)
            + f.arms("M23 15L33 14L39 21")
            + f.sleeves("M23 15L30 14")
            + f.profile(17, 10, 15, -15)
        ),
    )
    yield (
        points("🧎", gender),
        (
            line(DEEP, 6.5, "M25 31L17 37H33")
            + line(NAVY, 7, "M27 32L14 42H37")
            + line(COBALT, 4.5, "M38 43L39 37")
            + f.body(25, 25)
            + f.arms("M23 21L21 32L16 36")
            + f.sleeves("M23 21L22 27")
            + f.profile(23, 12, 19)
        ),
    )
    adult = ADULTS[f.gender]
    yield points(adult, "🦯"), walking(f, True)
    yield points(adult, "🦼"), wheelchair(f, True)
    yield points(adult, "🦽"), wheelchair(f, False)


def bunny(f, color):
    return (
        line(f.skin, 4.5, "M11 30L10 42M14 29L20 38")
        + line(NAVY, 3.8, "M11 45H7M20 38L18 41")
        + line(f.skin, 3.7, "M8 18L4 24L8 27M15 19L21 23L18 26")
        + path(color, "M6 17H17L16 24L20 32H4L8 24Z")
        + f.head(12, 13, 13)
        + line(NAVY, 4, "M10 8L8 3M14 8L16 3")
    )


def dances(tone):
    f = Figure(tone, 0)
    yield (
        "🧑",
        (
            line(f.skin, 4, "M23 27L23 43M24 28L35 33L27 39")
            + line(PINK, 3.7, "M23 42L22 45M29 38L26 39")
            + f.arms("M21 18L12 11L16 4M27 18L36 12L31 4")
            + f.body(24, 20, color=PLUM)
            + path(ROSE, "M3 31L19 23H29L45 31L34 32L30 35L24 32L16 35L13 32Z")
            + f.head(24, 10)
        ),
    )
    yield (
        "💃",
        (
            line(f.skin, 4.5, "M19 32L12 43M26 32L33 42")
            + line(RED, 4, "M11 43L7 44M33 42L37 44")
            + f.arms("M21 16L12 10L12 4M28 17L37 22L43 17")
            + f.body(23, 19, -12, color=RED)
            + Figure(tone, 2).head(23, 9, 15, 10)
            + path(RED, "M18 23H29Q34 26 45 24Q43 38 28 40L24 35L16 39L14 32L5 31Z")
            + path(CORAL, "M16 39L15 32L23 26ZM28 39L26 26L35 34Z")
            + dot(RED, 28, 5, 3.3)
        ),
    )
    yield (
        "🕺",
        (
            line(NAVY, 7, "M25 25L14 42M25 25L33 42")
            + line(INK, 4.2, "M14 44H9M33 44H38")
            + line(COBALT, 6, "M21 18L8 9M27 17L39 28")
            + f.arms("M9 9L5 4M39 28L43 30")
            + f.body(24, 20, -14, color=COBALT)
            + path(WHITE, "M16 13L25 14L24 23Z")
            + Figure(tone, 1).head(20, 8, 14, 12)
        ),
    )
    yield (
        "🕴",
        (
            oval(STEEL, 24, 45, 12, 2)
            + line(DEEP, 5, "M21 23L20 37M27 23L28 37")
            + f.arms("M13 25V28M35 25V28")
            + line(NAVY, 5, "M13 24L17 15H31L35 24")
            + f.body(24, 19, color=NAVY)
            + path(WHITE, "M20 14H28L24 22Z")
            + f.head(24, 10, 14)
            + line(INK, 3.4, "M19 11H29M12 7H36")
            + rect(NAVY, 16, 1, 16, 6, 2)
        ),
    )


def drawings():
    for tone in range(6):
        for gender, suffix in enumerate(GENDER):
            figure = Figure(tone, gender)
            for key, drawing in directions(figure):
                yield colored(key, tone), drawing
                yield colored((*key, 0x200D, 0x27A1), tone), mirror(drawing)
            yield (
                colored(points("🧍", suffix), tone),
                (
                    line(NAVY, 6, "M20 25V43M28 25V43")
                    + line(INK, 4, "M20 45H16M28 45H32")
                    + figure.arms("M14 30L16 19M34 30L32 19")
                    + figure.sleeves("M15 22L17 17H31L33 22")
                    + figure.body(24, 20)
                    + figure.head(24, 9, 17)
                ),
            )
            yield (
                colored(points("🧗", suffix), tone),
                (
                    path(STEEL, "M2 2H11L16 11L10 20L13 27L8 46H2Z")
                    + line(NAVY, 5.7, "M28 27L15 22L10 29M27 27L24 36L14 41")
                    + line(INK, 4, "M10 29L8 26M14 41L11 40")
                    + figure.arms("M21 16L14 12L11 5M29 16L35 23L40 19")
                    + figure.body(26, 21, -16)
                    + figure.profile(24, 10, 15, 21)
                    + line(ORANGE, 3.2, "M22 24L33 24L40 45")
                ),
            )
            yield (
                colored(points("👯", suffix), tone),
                bunny(figure, figure.shirt) + mirror(bunny(figure, PLUM)),
            )
        for mark, drawing in dances(tone):
            key = points("🧑", "🩰") if mark == "🧑" else points(mark)
            yield colored(key, tone), drawing
    for gender, adult in enumerate(ADULTS):
        for key, a, b in pairs(adult, adult, "🐰", mixed_only=True):
            yield (
                key,
                bunny(Figure(a, gender), SHIRTS[gender]) + mirror(bunny(Figure(b, gender), PLUM)),
            )
