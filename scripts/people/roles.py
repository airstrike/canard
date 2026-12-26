"""Jobs and ceremonial clothing. Give each occupation a legible prop or hat."""

from .gestures import bust, jacket
from .heads import SHIRTS, portrait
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
    LILAC,
    MINT,
    NAVY,
    ORANGE,
    PINE,
    PINK,
    PLUM,
    RED,
    ROSE,
    SKIN,
    STEEL,
    TEAL,
    WHITE,
    WINE,
    dot,
    line,
    oval,
    path,
    place,
    rect,
    transform,
)
from .variants import ADULTS, GENDER, colored, points


def hard_hat(fill, shadow):
    return (
        path(fill, "M5 18Q6 4 24 4Q42 4 43 18Z")
        + line(shadow, 3, "M15 8L13 14M33 8L35 14")
        + rect(fill, 20, 2, 8, 14, 3)
        + rect(shadow, 2, 16, 44, 5, 2.5)
    )


def peaked_cap(fill, insignia):
    return (
        path(fill, "M9 17L3 11Q1 8 5 7L20 2Q24 1 28 2L43 7Q47 8 44 11L39 17Z")
        + rect(INK, 7, 14, 34, 6, 3)
        + path(insignia, "M20 7H28V11Q27 14 24 15Q21 14 20 11Z")
    )


def specs(color):
    return line(
        color, 2, "M17 24A5 5 0 1 0 27 24A5 5 0 1 0 17 24M17 24H14A5 5 0 1 1 4 24A5 5 0 1 1 14 24"
    )


def professions(tone, gender):
    def worker(color, **traits):
        return bust(
            tone, gender, 17, 21, 33, fabric=color, beard=gender == 1 and not traits, **traits
        )

    yield (
        "⚕",
        (
            worker(ICE)
            + line(PINE, 2.7, "M10 34Q8 44 15 43Q20 43 20 38")
            + rect(RED, 29, 22, 17, 19, 4)
            + path(WHITE, "M35.5 25H40V29H44V34H40V38H35.5V34H31V29H35.5Z")
        ),
    )
    yield (
        "🎓",
        (
            bust(tone, gender, y=24, size=33, fabric=NAVY, beard=gender == 1)
            + rect(INK, 9, 10, 30, 9, 2)
            + path(NAVY, "M2 10L24 2L46 10L24 17Z")
            + line(GOLD, 2.8, "M24 9L43 12V21")
            + rect(AMBER, 40, 20, 6, 9, 2)
        ),
    )
    yield (
        "🏫",
        (
            rect(BROWN, 8, 4, 38, 32, 2)
            + rect(PINE, 11, 7, 32, 26)
            + line(WHITE, 2.8, "M29 21L34 11L39 21M31 18H37")
            + bust(tone, gender, 17, 25, 32)
            + line(GOLD, 3.3, "M30 42L40 24")
        ),
    )
    yield (
        "⚖",
        (
            worker(INK)
            + path(WHITE, "M12 36H22L24 46H10Z")
            + transform(
                "translate(-4 0) rotate(28 36 30)",
                rect(BROWN, 34, 22, 5, 25, 2)
                + rect(BROWN, 26, 16, 20, 13, 3)
                + rect(GOLD, 33, 16, 6, 13),
            )
        ),
    )
    yield (
        "🌾",
        (
            bust(tone, gender, 22, 23, 34, fabric=PINE, beard=gender == 1)
            + path(GOLD, "M7 16L11 7Q12 4 17 4H28Q33 4 34 7L37 16Z")
            + rect(AMBER, 9, 11, 26, 5, 1)
            + oval(GOLD, 22, 17, 21, 3)
            + line(AMBER, 2.5, "M33 45L42 26")
            + path(
                GOLD,
                "M38 38Q30 34 35 28L38 33Q35 26 40 23L41 28L45 22Q49 30 39 33"
                "Q43 31 46 32Q44 38 38 38Z",
            )
        ),
    )
    yield (
        "🍳",
        (
            bust(tone, gender, 20, 26, 32, fabric=ICE, beard=gender == 1)
            + path(ICE, "M8 20V15C-1 13 2 1 12 5Q20 -2 28 5C38 1 41 14 32 15V20Z")
            + path("#DCEBF0", "M10 19V14C2 13 4 4 13 7Q20 0 27 7C35 4 38 13 30 14V19Z")
            + line(STEEL, 2.7, "M8 20H32M15 12L16 15M25 12L24 15")
            + line(NAVY, 4.5, "M33 44L41 34")
            + dot(INK, 39, 32, 8)
            + dot(WHITE, 39, 32, 5.5)
            + dot(AMBER, 39, 32, 3)
        ),
    )
    yield (
        "🔧",
        (
            worker(COBALT)
            + path(NAVY, "M2 17Q2 3 17 3Q30 3 31 12L36 17Z")
            + path(STEEL, "M26 44L34 29Q29 22 38 17L37 24L41 26L46 21Q49 31 40 32L33 47Z")
        ),
    )
    yield (
        "🏭",
        (
            rect(STEEL, 35, 8, 9, 29, 1)
            + path(RED, "M35 10H44V14H35ZM35 18H44V22H35Z")
            + path(NAVY, "M15 40V22L30 27V22L46 28V40Z")
            + rect(GOLD, 35, 30, 7, 6, 1)
            + bust(tone, gender, 17, 24, 32, fabric=TEAL, beard=gender == 1)
            + place(hard_hat(CORAL, RED), 17, 23, 33)
        ),
    )
    yield (
        "💼",
        (
            worker(DEEP)
            + path(WHITE, "M10 36H24L17 47Z")
            + path(RED, "M14 35H20L19 39L21 44L17 47L13 44L15 39Z")
            + line(BROWN, 3, "M32 31V26H41V31")
            + rect(BROWN, 26, 29, 20, 17, 2)
            + rect(AMBER, 26, 29, 20, 9, 2)
            + rect(WHITE, 34, 35, 4, 6, 1)
        ),
    )
    yield (
        "🔬",
        (
            worker(ICE)
            + transform("translate(1.5 -1)", specs(NAVY))
            + path(STEEL, "M34 16H41V26L46 40Q47 46 42 46H30Q24 46 26 40L34 26Z")
            + path(TEAL, "M32 34H41L44 41Q44 43 42 43H30Q28 43 29 41Z")
            + line(NAVY, 3, "M32 16H43")
            + dot(MINT, 42, 8, 3)
            + dot(BLUE, 35, 11, 2)
        ),
    )
    yield (
        "💻",
        (
            bust(tone, gender, 24, 16, 32)
            + rect(NAVY, 4, 27, 40, 19, 3)
            + rect(STEEL, 4, 27, 40, 16, 3)
            + dot(WHITE, 24, 35, 3.7)
        ),
    )
    yield (
        "🎤",
        (
            worker(PLUM, expression="sing", tilt=-10)
            + path(PINK, "M6 12Q14 -1 27 9L22 13Q16 9 6 12Z")
            + line(INK, 5, "M30 32L39 44")
            + dot(NAVY, 30, 29, 6)
            + line(STEEL, 2.2, "M26 32L34 26")
            + path(CORAL, "M38 4L46 6V12L41 10V17H38Z")
            + oval(CORAL, 37, 17, 4.5, 3.5)
        ),
    )
    yield (
        "🎨",
        (
            worker(PLUM)
            + path(RED, "M2 17Q0 10 7 6Q21 0 31 7L30 11Z")
            + line(RED, 3, "M14 5L12 3")
            + line(BROWN, 3, "M28 40L41 17")
            + path(BLUE, "M38 17Q39 10 45 7Q47 21 38 17Z")
            + oval(GOLD, 36, 38, 11, 9)
            + dot(RED, 31, 36, 2.6)
            + dot(TEAL, 38, 34, 2.6)
            + dot(BLUE, 42, 40, 2.6)
        ),
    )
    yield (
        "✈",
        (
            bust(tone, gender, y=24, size=33, fabric=NAVY, beard=gender == 1)
            + peaked_cap(ICE, AMBER)
            + line(GOLD, 4, "M9 41L14 40M34 40L39 41")
            + path(WHITE, "M19 39H29L24 46Z")
        ),
    )
    yield (
        "🚀",
        (
            rect(ICE, 5, 34, 38, 13, 4)
            + dot(STEEL, 24, 23, 22)
            + dot(ICE, 24, 22, 21)
            + dot(NAVY, 24, 22, 17)
            + place(portrait(tone, gender, beard=gender == 1), 24, 22, 33)
            + rect(RED, 1, 17, 4, 13, 2)
            + rect(BLUE, 43, 17, 4, 13, 2)
            + rect(NAVY, 17, 42, 14, 4, 1)
        ),
    )
    yield (
        "🚒",
        (
            bust(tone, gender, y=25, size=33, fabric=RED, beard=gender == 1)
            + hard_hat(RED, WINE)
            + path(GOLD, "M18 9L24 7L30 9Q30 18 24 19Q18 18 18 9Z")
            + line(GOLD, 3, "M10 43H16M32 43H38")
        ),
    )


def uniforms(tone, gender):
    def uniform(color):
        return bust(tone, gender, y=24, size=33, fabric=color, beard=gender == 1)

    yield (
        "👮",
        (
            uniform(COBALT)
            + peaked_cap(NAVY, GOLD)
            + path(GOLD, "M32 39H39Q39 45 35 45Q32 45 32 39Z")
        ),
    )
    yield (
        "🕵",
        (
            uniform(BROWN)
            + path(BROWN, "M8 15L12 5Q15 2 23 5Q33 1 36 6L39 15Z")
            + rect(INK, 10, 10, 28, 4)
            + rect(BROWN, 2, 14, 44, 5, 2)
            + line(INK, 4, "M32 35L41 44")
            + dot(DEEP, 31, 29, 10)
            + dot(BLUE, 31, 29, 7)
            + dot(WHITE, 29, 27, 2.6)
        ),
    )
    yield (
        "💂",
        (
            bust(tone, gender, y=29, size=30, fabric=RED, beard=gender == 1)
            + path(NAVY, "M8 24Q5 20 8 9Q11 1 24 1Q37 1 40 9Q43 20 40 24Z")
            + line(INK, 3.6, "M13 18Q12 10 19 8")
            + line(GOLD, 2.5, "M10 25Q15 41 24 42Q33 41 38 25")
        ),
    )
    yield (
        "👷",
        (uniform(ORANGE) + hard_hat(GOLD, AMBER) + line(GOLD, 4, "M13 39L16 45M35 39L32 45")),
    )
    yield (
        "👳",
        (
            uniform(TEAL)
            + path(ICE, "M6 22Q-2 4 23 2Q47 3 42 22Q24 11 6 22Z")
            + path(WHITE, "M6 20Q4 9 39 5Q44 7 43 12Q30 11 6 20Z")
            + line(STEEL, 2, "M7 20Q20 12 39 10M23 14L38 19")
        ),
    )
    yield (
        "🤵",
        (
            bust(tone, gender, size=34, fabric=INK)
            + path(WHITE, "M15 36H33L24 47Z")
            + path(RED, "M16 36L24 39L32 36V44L24 41L16 44Z")
        ),
    )
    yield (
        "👰",
        (
            path(ICE, "M2 44L7 14Q9 2 24 2Q39 2 41 14L46 44Z")
            + uniform("#DCEBF0")
            + line(STEEL, 2.5, "M6 40Q6 5 24 6Q42 5 42 40")
            + line(MINT, 3.5, "M10 15Q24 10 38 15")
            + dot(CORAL, 16, 13, 4)
            + dot(ROSE, 24, 11, 4)
            + dot(CORAL, 32, 13, 4)
        ),
    )


def parent(tone, gender, nursing=False):
    skin, _ = SKIN[tone]
    child = (
        oval(ICE, 31, 37, 13, 9) + dot(GOLD, 36, 30, 8) + line(INK, 1.7, "M31 30L33 31M37 31L39 30")
    )
    arm = line(skin, 5, "M12 38Q22 46 34 41")
    if nursing:
        return bust(tone, gender, 19, 17, 31, tilt=12, expression="calm") + child + arm
    bottle = transform(
        "rotate(-40 22 30)",
        rect(WHITE, 18, 23, 9, 14, 2) + rect(BLUE, 18, 31, 9, 4) + dot(AMBER, 22, 36, 2.5),
    )
    return bust(tone, gender, 16, 16, 27, tilt=9) + child + arm + bottle


def drawings():
    for tone, (skin, _) in enumerate(SKIN):
        for gender, adult in enumerate(ADULTS):
            for mark, drawing in professions(tone, gender):
                yield colored(points(adult, mark), tone), drawing
            for mark, drawing in uniforms(tone, gender):
                yield colored(points(mark, GENDER[gender]), tone), drawing
            crown = (
                bust(tone, gender, y=24, size=35, fabric=PLUM, beard=gender == 1)
                + path(AMBER, "M9 19L4 5L16 11L24 2L32 11L44 5L39 19Z")
                + path(GOLD, "M5 5L16 11L24 2L32 11L43 5L39 16H9Z")
                + dot(RED, 24, 12, 3.6)
            )
            yield colored(points("🫅🤴👸"[gender]), tone), crown
            bump = (
                path(
                    SHIRTS[gender],
                    "M10 44Q5 18 20 17Q30 17 30 23Q44 25 42 42Q41 46 37 46H14Q10 46 10 44Z",
                )
                + place(portrait(tone, gender), 18, 13, 26)
                + line(skin, 5, "M13 30Q12 43 34 40")
                + line(SKIN[tone][1], 2.5, "M29 29Q42 31 37 42")
            )
            yield colored(points("🫄🫃🤰"[gender]), tone), bump
            yield colored(points(adult, "🍼"), tone), parent(tone, gender)
        yield colored(points("🤱"), tone), parent(tone, 2, nursing=True)
        yield (
            colored(points("🥷"), tone),
            (
                jacket(0, DEEP)
                + dot(NAVY, 24, 23, 21)
                + path(skin, "M7 18Q24 23 41 18L38 28H10Z")
                + line(INK, 3.6, "M14 21L19 24M34 21L29 24")
                + line(RED, 4, "M6 17Q24 14 42 17L45 8")
            ),
        )
        yield (
            colored(points("👲"), tone),
            (
                bust(tone, 0, y=24, size=34, fabric=RED)
                + oval(INK, 24, 14, 17, 10)
                + rect(RED, 6, 14, 36, 6, 2)
                + dot(GOLD, 24, 5, 3)
            ),
        )
        yield (
            colored(points("🧕"), tone),
            (
                path(PLUM, "M2 43L6 18Q7 2 24 2Q41 2 42 18L46 43Q25 51 2 43Z")
                + oval(skin, 24, 24, 13, 14)
                + line(LILAC, 5, "M9 22Q24 17 32 10M12 35Q19 43 32 44")
                + line(INK, 3.2, "M18 24V25M30 24V25M20 31Q24 34 28 31")
            ),
        )
