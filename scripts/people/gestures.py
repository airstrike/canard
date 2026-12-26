"""Upper body poses. Leave enough space beside the face to read a hand."""

from .heads import SHIRTS, portrait
from .ink import (
    BLUE,
    CORAL,
    DEEP,
    ICE,
    NAVY,
    RED,
    SKIN,
    STEEL,
    TEAL,
    both,
    dot,
    line,
    oval,
    path,
    place,
    rect,
)
from .variants import GENDER, colored, points


def jacket(gender, fabric=None):
    return path(
        fabric or SHIRTS[gender], "M5 45Q6 33 20 32H28Q42 33 43 45Q43 47 39 47H9Q5 47 5 45Z"
    )


def bust(tone, gender, x=24, y=20, size=35, *, fabric=None, tilt=0, **head):
    return (
        jacket(gender, fabric)
        + rect(SKIN[tone][1], 20, 30, 8, 9, 4)
        + place(portrait(tone, gender, **head), x, y, size, tilt)
    )


def palm(skin):
    return path(
        skin,
        "M3 24L2 15Q4 9 9 14L10 19V7C10 1 17 1 18 7Q22 -1 26 6Q33 1 35 8V11"
        "Q42 7 42 15V27Q42 42 24 44Q9 42 3 24Z",
    )


def gestures(tone, gender):
    skin, fold = SKIN[tone]
    shirt = SHIRTS[gender]
    yield "🙍", bust(tone, gender, size=39, expression="frown")
    yield (
        "🙎",
        (
            bust(tone, gender, size=38, expression="pout")
            + line(DEEP, 6, "M11 41L35 44")
            + line(shirt, 6, "M37 41L12 43")
        ),
    )
    yield (
        "🙅",
        (
            bust(tone, gender, y=17, size=32, expression="stern")
            + line(fold, 7, "M9 20L37 43")
            + line(DEEP, 8, "M31 38L37 43")
            + line(skin, 7, "M39 20L11 43")
            + line(shirt, 8, "M17 38L11 43")
        ),
    )
    yield (
        "🙆",
        (
            both(line(shirt, 6, "M14 41L5 24Q3 15 13 10") + line(skin, 5, "M10 12L20 5Q22 4 23 5"))
            + bust(tone, gender, y=24, size=26, expression="laugh")
        ),
    )
    yield (
        "💁",
        (
            bust(tone, gender, 18, 19, 32, tilt=-8)
            + line(shirt, 8, "M30 39L37 42L40 32")
            + line(skin, 5.4, "M40 32L41 24L34 21M41 24L44 22")
        ),
    )
    yield (
        "🙋",
        (
            bust(tone, gender, 18, 20, 35, tilt=-6)
            + line(shirt, 7, "M31 41L40 34V22")
            + line(skin, 6, "M40 24V12")
            + place(palm(skin), 40, 9, 16)
        ),
    )
    yield (
        "🧏",
        (
            bust(tone, gender, 18, 19, 34)
            + line(fold, 7, "M36 37L34 42")
            + dot(skin, 36, 36, 6)
            + line(skin, 4, "M33 35L31 25")
            + line(CORAL, 2.8, "M38 13Q44 18 39 25M41 9Q48 16 43 28")
        ),
    )
    yield (
        "🙇",
        (
            jacket(gender)
            + place(portrait(tone, gender, expression="sleep"), 24, 24, 33)
            + both(oval(skin, 10, 42, 8.5, 4.5))
            + line(CORAL, 3, "M15 6L12 3M24 5V3M33 6L36 3")
        ),
    )
    yield (
        "🤦",
        (
            bust(tone, gender, 24, 20, 38, tilt=-9, expression="sleep")
            + line(NAVY, 9, "M38 42L32 31")
            + line(fold, 9, "M32 31L28 20")
            + place(
                path(
                    skin,
                    "M29 34L15 20Q13 17 16 16L21 19L16 14Q15 11 19 12L23 15L20 11"
                    "Q20 8 23 9L28 14L26 11Q26 8 30 11L37 19Q40 26 35 33Z",
                ),
                26,
                20,
                40,
            )
        ),
    )
    yield (
        "🤷",
        (
            bust(tone, gender, 24, 18, 27, expression="frown")
            + both(
                line(shirt, 7, "M17 36L10 42L7 35") + line(skin, 5, "M7 36L6 29L12 26M6 29L4 27")
            )
        ),
    )


def grooming(tone, gender):
    skin = SKIN[tone][0]
    yield (
        "💆",
        (
            bust(tone, gender, 24, 23, 35, expression="calm")
            + both(
                path(
                    skin,
                    "M2 4H10L19 10Q22 14 18 15L12 12L16 16Q17 19 14 19L9 15L11 19Q10 22 7 20L2 13Z",
                )
            )
        ),
    )
    yield (
        "💇",
        (
            bust(tone, gender, 19, 21, 36)
            + line(STEEL, 3, "M23 6L39 23M23 22L39 6")
            + dot(NAVY, 31, 14, 2)
            + line(
                RED,
                3.5,
                "M37 7A4 4 0 1 0 45 7A4 4 0 1 0 37 7M37 23A4 4 0 1 0 45 23A4 4 0 1 0 37 23",
            )
        ),
    )
    yield (
        "🧖",
        (
            jacket(gender, skin)
            + place(portrait(tone, gender, expression="calm"), 24, 23, 32)
            + path(ICE, "M8 22Q6 10 24 10Q42 10 40 22L24 18Z")
            + line(BLUE, 2.6, "M14 9C18 7 12 5 16 3M23 9C27 7 21 5 25 3M32 9C36 7 30 5 34 3")
            + line(TEAL, 5, "M7 44H41")
        ),
    )


def drawings():
    for tone in range(6):
        for gender, suffix in enumerate(GENDER):
            for group in (gestures, grooming):
                for mark, art in group(tone, gender):
                    yield colored(points(mark, suffix), tone), art
