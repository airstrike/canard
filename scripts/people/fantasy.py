"""Festive and storybook characters."""

from .gestures import bust
from .heads import SHIRTS, portrait
from .ink import (
    AMBER,
    BLUE,
    BROWN,
    COBALT,
    GOLD,
    ICE,
    INK,
    LILAC,
    MINT,
    NAVY,
    PINE,
    PLUM,
    RED,
    SKIN,
    STEEL,
    TEAL,
    WHITE,
    WINE,
    both,
    dot,
    line,
    oval,
    path,
    place,
    rect,
)
from .variants import GENDER, colored, points


def holiday(tone, gender):
    figure = bust(tone, gender, y=25, size=34, fabric=RED, hair="white")
    hat = (
        path(RED, "M5 18Q6 3 24 3Q41 3 43 21L35 16Z")
        + dot(ICE, 42, 21, 5)
        + rect(ICE, 4, 12, 36, 8, 4)
    )
    if gender == 1:
        return (
            figure
            + hat
            + path(ICE, "M8 27Q10 33 18 30L24 32L30 30Q38 33 40 27Q39 44 24 47Q9 44 8 27Z")
            + line(RED, 2.8, "M20 34Q24 37 28 34")
        )
    if gender == 2:
        return (
            dot(STEEL, 24, 8, 7)
            + figure
            + path(PINE, "M29 14Q26 9 29 5L33 10L39 8L36 15Z")
            + dot(RED, 32, 14, 3.4)
            + line(
                NAVY, 2, "M23 27A5 5 0 1 0 13 27A5 5 0 1 0 23 27H25A5 5 0 1 1 35 27A5 5 0 1 1 25 27"
            )
        )
    return figure + hat + line(PINE, 4.4, "M16 41H32")


def magic(tone, gender):
    skin, shade = SKIN[tone]
    cloth = SHIRTS[gender]
    yield (
        "🦸",
        (
            path(RED, "M15 10Q7 12 2 44L20 40L24 34L28 40L46 44Q40 12 32 10Z")
            + bust(tone, gender, 24, 15, 28, fabric=COBALT, beard=gender == 1)
            + path(COBALT, "M12 30L24 27L36 30L35 45H13Z")
            + path(GOLD, "M16 30H32L24 43Z")
            + path(BLUE, "M14 14L24 16L34 14L32 20L24 18L16 20Z")
            + line(INK, 3.2, "M18 16L20 17M30 16L28 17")
        ),
    )
    yield (
        "🦹",
        (
            path(PLUM, "M3 12L24 24L45 12L39 42H9Z")
            + bust(tone, gender, 24, 19, 36, fabric=NAVY, expression="stern")
            + path(PLUM, "M8 14L24 20L40 14L36 26L24 23L12 26Z")
            + line(WHITE, 2.4, "M14 20L19 22M34 20L29 22")
            + path(cloth, "M18 37H30L24 46Z")
        ),
    )
    yield (
        "🧙",
        (
            bust(tone, gender, 21, 27, 31, fabric=PLUM, beard=gender == 1)
            + path(PLUM, "M6 20L16 7Q21 1 32 2L28 7L36 20Z")
            + line(LILAC, 5, "M5 20H37")
            + dot(GOLD, 20, 11, 2.7)
            + line(BROWN, 3.6, "M36 45L41 24")
            + path(GOLD, "M41 16L43 22L47 23L43 26L41 31L39 26L34 23L39 21Z")
        ),
    )
    yield (
        "🧚",
        (
            both(path(MINT, "M23 27C17 7 1 1 2 13Q3 22 14 27C1 27 4 43 18 35Z"))
            + path(cloth, "M21 24H27L36 42L25 39L21 46L13 42Z")
            + line(skin, 4, "M11 28L25 26L35 20")
            + place(portrait(tone, gender), 24, 15, 24, -9)
            + line(PLUM, 2.5, "M35 20L41 6")
            + path(GOLD, "M41 1L43 5L47 7L43 9L41 13L39 9L35 7L39 5Z")
        ),
    )
    yield (
        "🧛",
        (
            path(WINE, "M1 17L24 28L47 17L39 42L24 47L10 42Z")
            + bust(tone, gender, size=38, fabric=NAVY, expression="stern")
            + path(WHITE, "M18 27H22L20 33ZM26 27H30L28 33Z")
            + path(cloth, "M16 38H32L24 45Z")
        ),
    )
    yield (
        "🧜",
        (
            path(
                TEAL,
                "M12 22Q30 22 29 33Q33 39 38 33Q35 27 38 22L42 28L46 26Q47 36 41 37Q23 55 13 37Z",
            )
            + path(MINT, "M14 24H24L18 31L27 29L20 36L28 35L24 41Q14 38 14 24Z")
            + line(skin, 4, "M6 31L14 22H22L30 27")
            + place(portrait(tone, gender), 18, 14, 26)
            + line(cloth, 5.5, "M12 24H23")
        ),
    )
    yield (
        "🧝",
        (
            bust(tone, gender, size=35, fabric=PINE, beard=gender == 1)
            + both(path(skin, "M12 23L2 16Q3 29 13 28Z"))
            + both(path(shade, "M10 24L5 21L10 27Z"))
            + line(GOLD, 2.2, "M12 10L24 14L36 10")
            + dot(TEAL, 24, 14, 3.3)
        ),
    )


def creatures(gender):
    cloth = SHIRTS[gender]
    yield (
        "🧞",
        (
            path(BLUE, "M17 26Q32 22 37 30Q44 39 33 44Q19 50 4 41Q24 44 17 37Q9 33 17 26Z")
            + place(portrait(0, gender, beard=gender == 1, complexion=(BLUE, COBALT)), 24, 18, 32)
            + path(PLUM, "M9 17Q8 1 24 2Q41 1 39 17L24 13Z")
            + dot(GOLD, 24, 12, 4)
            + line(COBALT, 4, "M12 33Q24 40 35 33")
            + line(GOLD, 3, "M20 32L18 37")
        ),
    )
    yield (
        "🧟",
        (
            bust(
                0,
                gender,
                24,
                19,
                36,
                fabric=cloth,
                expression="sing",
                tilt=12,
                complexion=("#9BCD69", PINE),
            )
            + line(INK, 2.2, "M26 14L34 17M28 13L27 16M33 15L32 18")
            + dot(WHITE, 17, 20, 3.4)
            + dot(INK, 17, 20, 1.6)
            + line("#9BCD69", 5, "M13 39L5 29L4 23M34 39L43 34L44 29")
        ),
    )


def drawings():
    for tone in range(6):
        yield (
            colored(points("👼"), tone),
            (
                both(path(ICE, "M14 34Q6 27 1 27Q2 39 13 43H20Z"))
                + place(portrait(tone, age="baby"), 24, 25, 35)
                + oval(AMBER, 24, 7, 18, 6)
                + oval(WHITE, 24, 7, 13, 2.5)
            ),
        )
        for gender, suffix in enumerate(GENDER):
            yield (
                colored((points("🧑", "🎄"), points("🎅"), points("🤶"))[gender], tone),
                holiday(tone, gender),
            )
            for mark, drawing in magic(tone, gender):
                yield colored(points(mark, suffix), tone), drawing
            if not tone:
                for mark, drawing in creatures(gender):
                    yield points(mark, suffix), drawing
    yield (
        points("🧌"),
        (
            path(BROWN, "M8 43Q6 36 11 30Q24 19 37 30Q43 38 40 43Z")
            + both(path("#88B960", "M10 14L2 8Q2 23 11 22Z"))
            + oval("#9BCD69", 24, 20, 17, 16)
            + path(NAVY, "M8 15L9 5L17 8L21 2L27 6L36 3L40 13Z")
            + line(INK, 3.6, "M14 18L18 19M34 18L30 19M17 29H31")
            + oval(PINE, 24, 23, 6, 4)
            + path(WHITE, "M16 25L21 30H16ZM31 25V30H26Z")
            + line(BROWN, 5.5, "M43 23L39 44")
            + dot(STEEL, 40, 20, 6.4)
        ),
    )
    yield (
        points("🫈"),
        (
            path(
                BROWN,
                "M2 36L6 15L9 18L13 5L16 8L22 2L30 8L34 5L38 16L41 12L46 36L39 34L39 44"
                "L33 40L29 46L23 42L16 46L13 41L7 43L8 33Z",
            )
            + path("#CC7956", "M11 19Q15 12 24 18Q33 12 37 19L33 26Q38 38 24 38Q10 38 15 26Z")
            + line(INK, 3.6, "M17 22V23M31 22V23M21 27H27M20 33H28")
        ),
    )
