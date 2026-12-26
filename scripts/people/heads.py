"""Portraits and hair. A head fits the full em and looks straight ahead."""

from functools import partial

from .ink import (
    AMBER,
    BROWN,
    CORAL,
    GOLD,
    ICE,
    INK,
    PINK,
    SKIN,
    STEEL,
    TEAL,
    WHITE,
    both,
    dot,
    line,
    oval,
    path,
    transform,
)
from .variants import ADULTS, GENDER, colored, points

# Medium sweep, short quiff, and long waves. The silhouettes are also used
# for children, professional headgear, and people in small groups.
HAIR = ("#794334", "#935334", "#6F3932", "#593032", "#382734", "#241E2B")
SHIRTS = (TEAL, "#328EE5", "#E94E7A")
CUTS = (
    (
        "M5 26Q1 16 8 8Q12 3 20 3L31 2Q37 2 41 10Q46 17 42 27L37 23Q37 16 33 13"
        "Q29 18 16 18L19 14Q13 17 11 16L10 23Z"
    ),
    (
        "M5 25Q2 17 7 12Q6 7 12 4Q20 0 35 4L42 3Q42 9 39 11Q45 15 42 25L38 23"
        "L36 15Q25 18 14 13Q11 14 10 23Z"
    ),
    ("M5 28Q1 15 9 8Q14 1 25 2Q41 1 43 20L42 30L37 29Q36 19 29 13Q24 19 12 21L10 29Z"),
)
LENGTHS = (
    "M6 17Q1 19 3 27Q0 35 8 38L15 38L33 38Q48 37 45 26Q47 19 42 17Z",
    "",
    "M5 17Q3 32 1.5 39Q1 47 10 47H38Q47 47 46.5 39L43 18Z",
)
CURLS = (
    (
        "M5 24Q-2 18 5 13Q5 6 12 6Q15 0 22 3Q28 -1 33 4Q41 3 41 11Q49 15 43 23"
        "Q42 26 38 25Q33 24 33 18Q27 20 24 16Q18 21 14 17Q13 24 5 24Z"
    ),
    (
        "M6 22Q0 17 6 13Q4 6 11 6Q15 -1 21 3Q28 -1 32 4Q41 1 41 9Q47 14 42 22"
        "L38 22L36 15Q30 17 27 13Q21 18 17 14Q11 18 10 15L9 22Z"
    ),
    (
        "M5 26Q-2 19 5 13Q4 7 11 7Q13 0 21 4Q26 -1 33 4Q41 2 42 11Q49 15 43 24"
        "Q45 31 38 29Q32 27 34 20Q29 21 27 15Q23 21 17 19Q16 25 10 23Z"
    ),
)
LONG_CURLS = (
    "M6 16Q-1 22 5 28Q-2 34 6 39Q7 47 17 44L25 37L32 44Q41 47 42 40Q49 36 43 30Q50 23 40 17Z"
)
OVAL = "M7 22C7 1 41 1 41 22Q47 22 45 28Q44 32 40 32C36 50 12 50 8 32Q4 32 3 28Q1 22 7 22Z"
SMILE = "M17 33Q24 38 31 33C30 41 18 41 17 33Z"
EYES = "M14 26C14 21.5 19 21.5 19 26S14 30.5 14 26ZM29 26C29 21.5 34 21.5 34 26S29 30.5 29 26Z"
BEARD = "M8 24Q11 33 17 31Q24 27 31 31Q37 33 40 24Q42 42 24 47Q6 42 8 24Z"


def features(color, expression):
    match expression:
        case "smile":
            return path(color, EYES + SMILE)
        case "frown":
            return path(color, EYES + "M16 38Q24 26 32 38Q24 35 16 38Z") + line(
                color, 2.4, "M13 21L18 19M35 21L30 19"
            )
        case "pout":
            return path(color, EYES) + line(color, 3, "M13 19L20 22M35 19L28 22M19 35H29")
        case "sleep":
            return line(color, 3, "M13 25Q17 29 20 25M28 25Q31 29 35 25M21 35H27")
        case "calm":
            return path(color, SMILE) + line(color, 3, "M13 25Q17 29 20 25M28 25Q31 29 35 25")
        case "laugh":
            return path(color, "M16 31H32Q24 47 16 31Z") + line(
                color, 3, "M13 27Q17 20 20 27M28 27Q31 20 35 27"
            )
        case "sing":
            return path(color, EYES) + oval(color, 24, 35, 3.6, 4.2)
        case "stern":
            return path(color, EYES + "M19 34H29V37H19Z")
        case "kiss":
            return line(
                color, 3, "M13 24Q17 28 20 24M28 24Q31 28 35 24M25 31Q32 33 26 35Q31 38 24 39"
            )
        case _:
            raise ValueError(expression)


def portrait(
    tone, gender=0, *, hair="", expression="smile", beard=False, age="adult", complexion=None
):
    skin, _ = complexion or SKIN[tone]
    features_color = INK if tone < 4 else "#230F21"
    color = {"red": "#E95938", "white": ICE, "blond": "#FFE58C"}.get(hair, HAIR[tone])
    cut, back = CUTS[gender], LENGTHS[gender]
    if hair == "curly":
        cut = CURLS[gender]
        if gender == 2:
            back = LONG_CURLS
    if hair == "bald":
        cut = back = ""
    if age == "child":
        back = ""
    face = path(color, back) if back else ""
    face += path(skin, OVAL)
    if age == "baby":
        return (
            face
            + line(color, 3.8, "M20 12C30 13 32 5 24 4Q19 3 18 7")
            + features(features_color, expression)
            + dot(CORAL, 12, 32, 2.7)
            + dot(CORAL, 36, 32, 2.7)
        )
    if age == "child":
        face += both(dot(CORAL, 12, 32, 2.3))
        if gender == 0:
            cut = (
                "M5 23Q1 10 13 7Q19 4 24 7Q33 4 35 2Q38 3 36 8Q44 12 42 23"
                "L37 20Q34 17 32 13Q29 19 18 18L20 14Q14 19 9 19Z"
            )
    if age == "child" and gender == 2:
        face = both(dot(color, 8, 12, 6.5) + dot(PINK, 11, 14, 3.5)) + face
    if age == "child" and gender == 1:
        cut = (
            "M5 25Q2 16 9 11L4 8Q12 5 17 6L15 2Q26 1 33 7Q46 9 42 25"
            "L38 23L35 14Q30 19 23 19L26 14Q21 19 11 18L10 24Z"
        )
    if age == "elder":
        color = ICE
        cut = (
            "M5 24Q0 12 12 5Q24 -1 37 6Q46 12 43 25L37 21L34 15Q24 18 14 15L10 22Z",
            "M5 24Q0 13 12 8Q14 15 10 24ZM43 24Q48 13 36 8Q34 15 38 24Z",
            "M5 25Q-1 9 17 6Q24 4 31 6Q47 9 43 25L38 24Q30 21 24 13Q18 21 10 24Z",
        )[gender]
        face = (oval(STEEL, 24, 8, 11, 6.3) if gender == 2 else "") + path(skin, OVAL)
        face += line(color, 3.5, "M13 20L18 19M30 19L35 20")
    if cut:
        face += path(color, cut)
    if hair == "blond":
        face += line(AMBER, 2.5, "M14 10Q20 6 26 7")
    elif hair == "white":
        face += line(STEEL, 2.5, "M14 10Q20 6 26 7")
    if hair == "bald" or gender == 1 and age == "adult":
        if gender == 1 and expression != "kiss":
            face += line(features_color, 2.5, "M13 20L19 20M29 20H35")
        if gender == 2 and not cut:
            face += both(dot(TEAL, 6, 32, 3))
            face += line(features_color, 2, "M13 20Q15 18 19 19M29 19Q33 18 35 20")
    if beard:
        face += path(color, BEARD) + path(features_color, EYES) + path(WHITE, SMILE)
    else:
        face += features(features_color, expression)
    if age == "elder":
        if gender == 1:
            face += path(ICE, "M11 35Q15 28 24 30Q33 28 37 35Q29 38 24 34Q19 38 11 35Z")
        else:
            face += line(
                INK,
                2.3,
                "M23 26A6.5 6.5 0 1 1 10 26A6.5 6.5 0 1 1 23 26H25"
                "A6.5 6.5 0 1 0 38 26A6.5 6.5 0 1 0 25 26",
            )
    return face


def drawings():
    for tone in range(6):
        yield colored(points("👶"), tone), portrait(tone, age="baby")
        for gender, adult in enumerate(ADULTS):
            render = partial(portrait, tone, gender)
            yield colored(points(adult), tone), render()
            yield colored(points("🧒👦👧"[gender]), tone), render(age="child")
            yield colored(points("🧓👴👵"[gender]), tone), render(age="elder")
            yield colored(points("🧔", GENDER[gender]), tone), render(beard=True)
            yield colored(points("👱", GENDER[gender]), tone), render(hair="blond")
            for mark, hair in zip("🦰🦱🦳🦲", ("red", "curly", "white", "bald")):
                yield colored(points(adult, mark), tone), render(hair=hair)
    for mark, color, cut in [
        ("🦰", "#E95938", CUTS[2]),
        ("🦱", BROWN, CURLS[0]),
        ("🦳", ICE, CUTS[1]),
    ]:
        yield points(mark), transform_hair(mark, color, cut)
    yield (
        points("🦲"),
        path(GOLD, "M3 32Q4 9 24 9Q44 9 45 32Q45 36 41 36H7Q3 36 3 32Z")
        + line(WHITE, 4, "M12 22Q14 17 20 16"),
    )


def transform_hair(mark, color, cut):
    glint = line(STEEL, 3, "M13 10L20 7M23 8L27 8") if mark == "🦳" else ""
    return transform("translate(0 8)", path(color, cut) + glint)
