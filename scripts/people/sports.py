"""Sport and rest. Reuse each athlete's pose across the six complexions."""

from .heads import portrait
from .ink import (
    AMBER,
    BLUE,
    BROWN,
    COBALT,
    CORAL,
    DEEP,
    GOLD,
    ICE,
    INK,
    MINT,
    NAVY,
    ORANGE,
    PLUM,
    RED,
    STEEL,
    TEAL,
    WHITE,
    both,
    dot,
    line,
    mirror,
    path,
    place,
    rect,
)
from .motion import Figure
from .variants import ADULTS, GENDER, colored, pairs, points


def waves():
    return path(BLUE, "M1 34Q6 30 12 34T24 34T36 34Q42 31 47 34L46 41H2Z") + path(
        COBALT,
        "M2 40Q7 36 12 40T24 40T36 40Q41 37 46 40Q45 49 36 44Q30 41 24 44Q18 47 12 44Q4 47 2 40Z",
    )


def water(f):
    yield (
        "🏄",
        (
            path(BLUE, "M1 42Q27 39 30 22Q34 9 46 14Q37 19 45 27Q51 40 39 46H7Z")
            + path(MINT, "M17 44Q29 44 39 31Q45 43 17 44Z")
            + line(CORAL, 5, "M5 33Q7 41 33 37")
            + line(f.skin, 5, "M22 26L14 28L12 35M24 26L28 36")
            + line(NAVY, 6, "M18 27L23 24L27 29")
            + f.arms("M17 17L5 20M24 16L36 10")
            + f.body(21, 19, -20)
            + f.head(18, 9, 15, -7)
        ),
    )
    yield (
        "🚣",
        (
            line(NAVY, 6, "M22 27L31 23L36 31")
            + f.body(19, 23, 18)
            + mirror(f.profile(25, 10, 16))
            + path(ORANGE, "M1 26Q19 32 47 25Q45 41 27 41H16Q4 40 1 26Z")
            + line(BROWN, 3, "M27 15L10 41")
            + path(AMBER, "M15 32L20 35L14 45Q4 48 6 40Z")
            + f.arms("M19 18L25 21L28 17")
            + dot(f.skin, 22, 24, 2.6)
        ),
    )
    yield (
        "🏊",
        (
            line(f.shirt, 11, "M17 31L38 31")
            + f.arms("M23 27L32 14L44 23M16 30L4 26")
            + f.head(13, 22, 20, -28)
            + waves()
        ),
    )
    yield (
        "🤽",
        (
            f.arms("M20 25L10 30L4 25M29 24L41 20L39 10")
            + f.body(24, 28, 15)
            + f.head(24, 16, 20, -10)
            + dot(ORANGE, 38, 7, 6)
            + path(WHITE, "M32 7Q37 10 43 4Q42 10 33 11Z")
            + waves()
        ),
    )


def bicycle(f, mountain):
    # Keep the wheels round, even when pitching the rider uphill.
    wheels = both(dot(NAVY, 11, 34, 9.7) + dot(ICE, 11, 34, 6))
    frame = line(ORANGE if mountain else RED, 3.4, "M11 34L16 20L24 35L31 22L37 34H24M16 22H31")
    rider = (
        line(DEEP, 4.5, "M30 22L23 26L24 35")
        + line(NAVY, 3.5, "M32 22H27M17 22L14 17H10")
        + f.body(25, 17, -48)
        + f.profile(17, 9, 14, -10)
        + f.arms("M23 14L18 20L11 17")
        + line(f.skin, 4, "M29 22L20 24L18 31")
        + line(f.shirt, 5, "M29 22L24 23")
    )
    if mountain:
        helmet = path(ORANGE, "M8 8Q14 -4 24 5L24 10L19 7Z")
        return path(STEEL, "M4 37L15 36L25 43L44 44L44 46H4Z") + place(
            wheels + frame + rider + helmet, 25, 23, 42, 21
        )
    return wheels + frame + rider


def wrestler(f, jersey):
    return (
        line(DEEP, 5, "M10 26L11 36L6 43")
        + line(NAVY, 5, "M10 26L19 32L16 43")
        + line(f.skin, 4.8, "M12 18L24 25L31 18")
        + f.body(13, 22, 40, color=jersey)
        + f.head(17, 11, 14, 25)
    )


def wrestling(left, right):
    return (
        wrestler(left, left.shirt)
        + mirror(wrestler(right, PLUM))
        + line(left.skin, 4, "M13 20L19 25L30 18")
        + line(right.skin, 4, "M35 20L29 25L18 18")
        + line(GOLD, 2.5, "M24 5V3M29 6L31 3M19 6L17 3")
    )


def field(f):
    yield (
        "🏌",
        (
            line(DEEP, 5.8, "M24 26L13 42M24 26L31 42")
            + line(NAVY, 4, "M13 43H9M32 43H36")
            + f.body(24, 21, -17)
            + f.head(19, 11)
            + line(STEEL, 2.8, "M34 14L15 4")
            + line(NAVY, 4.4, "M15 4L10 5")
            + f.arms("M19 19L27 21L34 14M26 17L34 14")
            + dot(TEAL, 43, 42, 3.4)
        ),
    )
    yield (
        "⛹",
        (
            line(NAVY, 6, "M19 26L10 32L6 42M20 27L26 34L26 43")
            + line(COBALT, 4, "M6 43H11M26 44H31")
            + f.body(19, 21, 16)
            + f.head(22, 9, 15, 5)
            + f.arms("M16 17L10 14L5 21M24 16L31 21L40 20")
            + dot(ORANGE, 39, 32, 8)
            + line(BROWN, 1.7, "M33 28Q36 34 45 34M38 25Q42 31 36 39")
        ),
    )
    yield (
        "🏋",
        (
            line(NAVY, 6, "M22 30L13 34L15 43M26 30L35 34L33 43")
            + line(DEEP, 4, "M15 44H10M33 44H38")
            + f.body(24, 25)
            + f.head(24, 17, 15)
            + f.arms("M19 22L14 16L13 8M29 22L34 16L35 8")
            + rect(STEEL, 1, 6, 46, 4, 2)
            + both(rect(NAVY, 4, 1, 6, 14, 2) + rect(DEEP, 1, 3, 4, 10, 2))
            + both(dot(f.skin, 14, 8, 3))
        ),
    )
    yield (
        "🤾",
        (
            line(NAVY, 5.7, "M21 26L12 33L5 28M21 26L31 31L38 42")
            + line(DEEP, 4, "M5 28L3 32M38 42L42 40")
            + f.body(23, 20, 24)
            + f.head(27, 10, 15, 16)
            + f.arms("M21 14L12 18L9 10M30 17L42 13")
            + dot(CORAL, 9, 7, 6)
        ),
    )


def gymnastics(f):
    yield (
        "🤸",
        (
            line(NAVY, 6, "M24 19L8 8M24 19L34 5")
            + line(COBALT, 4.4, "M8 8L10 4M34 5L38 7")
            + f.arms("M17 27L6 41M25 27L35 43")
            + f.body(23, 23, -164)
            + f.head(19, 35, 16, -166)
        ),
    )
    yield (
        "🤹",
        (
            f.arms("M17 34L8 38L5 31M30 34L40 38L43 31")
            + f.body(24, 38)
            + f.head(24, 25, 19)
            + path(ICE, "M7 24Q5 11 17 8Q9 13 7 24ZM41 24Q43 11 31 8Q39 13 41 24Z")
            + dot(RED, 7, 21, 5.6)
            + dot(ORANGE, 24, 7, 5.6)
            + dot(TEAL, 41, 21, 5.6)
        ),
    )
    yield (
        "🧘",
        (
            line(DEEP, 7, "M13 42L39 37")
            + line(NAVY, 7, "M9 37L35 42")
            + f.body(24, 27)
            + place(portrait(f.tone, f.gender, expression="calm"), 24, 12, 22)
            + f.arms("M19 23L14 32L7 30M29 23L34 32L41 30")
            + both(dot(f.skin, 7, 30, 3))
        ),
    )


def resting(f):
    yield (
        "🛀",
        (
            line(STEEL, 3.7, "M7 30V13Q7 7 13 7Q18 7 18 12M12 44H15M34 44H37")
            + f.head(32, 16, 21, 15)
            + dot(BLUE, 15, 21, 5)
            + dot(MINT, 21, 17, 3)
            + path(ICE, "M3 28H45L41 39Q39 43 33 43H15Q9 43 7 39Z")
            + rect(BLUE, 1, 25, 46, 6, 3)
            + f.arms("M30 26L23 26L20 32")
        ),
    )
    yield (
        "🛌",
        (
            rect(ICE, 4, 19, 19, 11, 4)
            + place(portrait(f.tone, expression="sleep"), 14, 20, 18, -56)
            + path(TEAL, "M19 28V20Q19 15 26 15H38Q44 15 44 23V30Z")
            + rect(MINT, 19, 16, 6, 14, 2)
            + line(BROWN, 5, "M4 12V37M4 31H44M44 23V37")
            + line(COBALT, 2.4, "M25 5H32L25 11H32")
        ),
    )


def solo(f):
    yield (
        "🏂",
        (
            line(TEAL, 5.5, "M5 43Q15 46 43 33")
            + line(NAVY, 6, "M23 24L14 30L15 39M23 24L34 26L31 35")
            + line(ORANGE, 5.6, "M5 17L20 18L39 9")
            + f.body(22, 19, 3, color=ORANGE)
            + f.head(21, 10, 16, -12)
            + path(RED, "M11 10Q12 1 21 1Q28 1 29 6Z")
            + line(COBALT, 4.5, "M15 12L23 10")
        ),
    )
    yield (
        "🏇",
        (
            path(BROWN, "M35 21Q44 18 46 36Q42 30 36 30Z")
            + line(BROWN, 4.8, "M15 31L8 33L5 41M33 30L31 37L40 40")
            + line("#B56A45", 4, "M18 32L15 37L21 42M35 30L38 34L45 34")
            + path(
                "#B56A45",
                "M3 26L9 17L8 12L15 16Q22 15 23 24L34 22C44 23 40 35 30 35H16"
                "Q12 35 13 25L6 30Q1 31 3 26Z",
            )
            + dot(INK, 11, 21, 2)
            + f.body(25, 19, -39, color=RED)
            + line(ICE, 5, "M29 24L21 26L26 33")
            + f.arms("M20 16L15 20")
            + f.profile(17, 9)
            + path(COBALT, "M7 8Q14 -3 24 5L25 10L17 7Z")
        ),
    )


def drawings():
    yield (
        points("🤺"),
        (
            line(STEEL, 5, "M29 26L41 41M29 26L18 29L12 41")
            + line(NAVY, 4, "M12 42H8M41 42H45")
            + line(ICE, 6, "M23 19L12 24M30 19L36 11L43 15")
            + Figure(0, 0).body(26, 21, -28, color=ICE)
            + dot(NAVY, 21, 10, 8.5)
            + path(STEEL, "M16 6L25 15L23 17L14 9Z")
            + line(NAVY, 2, "M15 26L2 13")
            + dot(COBALT, 12, 23, 4)
        ),
    )
    yield (
        points("⛷"),
        (
            line(COBALT, 3.8, "M3 35Q5 39 36 44M11 32Q14 36 44 40")
            + line(NAVY, 5.6, "M27 24L17 29L25 40M27 24L23 30L32 37")
            + line(STEEL, 2, "M9 14L15 40M35 18L45 35")
            + Figure(0, 0).body(22, 19, -48, color=RED)
            + line(CORAL, 5, "M9 15L20 19L35 17")
            + dot(GOLD, 15, 9, 7)
            + path(RED, "M6 7Q13 -5 23 7Z")
            + line(NAVY, 5, "M10 10H17")
        ),
    )
    for tone in range(6):
        for solo_group in (solo, resting):
            for mark, drawing in solo_group(Figure(tone, 0)):
                yield colored(points(mark), tone), drawing
        for gender, suffix in enumerate(GENDER):
            figure = Figure(tone, gender)
            for group in (field, gymnastics, water):
                for mark, drawing in group(figure):
                    yield colored(points(mark, suffix), tone), drawing
            yield colored(points("🚴", suffix), tone), bicycle(figure, False)
            yield colored(points("🚵", suffix), tone), bicycle(figure, True)
            yield colored(points("🤼", suffix), tone), wrestling(figure, figure)
    for gender, adult in enumerate(ADULTS):
        for key, a, b in pairs(adult, adult, "🫯", mixed_only=True):
            yield key, wrestling(Figure(a, gender), Figure(b, gender))
