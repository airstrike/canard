"""Hand silhouettes, finger folds, and the two sides of a handshake."""

from .ink import (
    BLUE,
    CORAL,
    INK,
    MINT,
    NAVY,
    SKIN,
    TEAL,
    WHITE,
    both,
    dot,
    line,
    mirror,
    oval,
    path,
    rect,
    transform,
)
from .variants import colored, pairs, points


def palms(skin, fold):
    open_palm = path(
        skin,
        "M11 24V9C11 4 18 4 18 9V6C18 1 25 1 25 6V5C25 .6 32 .7 32 5V10"
        "C32 5.5 39 5.5 39 10V27Q39 34 35 38V43Q35 46 32 46H19Q16 46 16 43V41"
        "Q11 37 9 33L3 21C1 16 7 14 9 19Z",
    )
    creases = line(fold, 2.2, "M18 9V19M25 6V18M32 10V20")
    lifeline = line(fold, 2.4, "M11 24Q20 24 21 33")
    yield "✋", open_palm + creases + lifeline
    yield "🤚", mirror(open_palm + creases + line(fold, 2, "M18 27L20 34M25 26V33M32 27L30 34"))
    yield (
        "🖐",
        (
            path(
                skin,
                "M11.5 25L7 10C5.6 5.5 11.6 4 13.4 8L19 21L17 5.6C16.4 1 23 .4 23.7 5L26 20"
                "L29 7C30 2 36.3 3.4 35.4 8L33 22L39.5 13C42.2 9.3 47 12.4 45 16.4L38 31"
                "C36 36 33 38 32 42Q31 46 27 46H17Q13 46 12 42L10 36L2.5 24C.3 20 5 17 8 21Z",
            )
            + line(fold, 2.4, "M11 25Q18 26 19 34")
        ),
    )
    yield (
        "🖖",
        (
            path(
                skin,
                "M12 25L6 11C4.2 6.6 10 4 12.2 8L11.8 7C10 2.3 16.1 .4 18 4.7L25 21L31 5"
                "C32.8 .8 38.6 2.1 37.6 7L37 9C39 4.8 45 7.2 43.6 11.5L37 32Q36 36 32 40V43"
                "Q32 46 29 46H17Q14 46 14 43V40Q10 38 7 33L2.5 24C.5 19 6 17 8.5 21Z",
            )
            + line(fold, 2.2, "M12.4 8.4L18 21M37 9L32 22M11 25Q18 26 19 34")
        ),
    )
    reach = (
        path(
            skin,
            "M3 19H10Q13 19 17 15L27 7C31 4 35 9 32 12L27 17H41C46 17 46 23 42 23H43"
            "C47 23 47 29 43 29H41C45 30 44 35 40 35H36C39 36 38 41 34 41H21Q15 41 10 37H3Z",
        )
        + line(fold, 2.1, "M41 23H29M41 29H29M36 35H28M27 17Q19 17 18 24")
        + rect(TEAL, 2, 18, 8, 20, 2)
    )
    yield "🫱", reach
    yield "🫲", mirror(reach)
    up = (
        path(fold, "M17 26L33 22L40 16C43 13 47 17 44 20L35 30Z")
        + path(
            skin,
            "M4 23L12 25L26 17C31.5 14 34 19 30 22L25 25H33L40 20C44 17 48 22 44 25"
            "L35 33Q33 35 29 35L18 36Q12 37 5 35Z",
        )
        + line(fold, 2, "M25 25L20 28")
        + rect(TEAL, 2, 21, 8, 17, 2)
    )
    yield "🫴", up
    yield "🫳", transform("rotate(180 24 24)", up)
    push = (
        path(fold, "M19 17L13 7Q11 2 16 3Q18 3 20 6L27 18Z")
        + path(
            skin,
            "M44 28L36 26Q32 25 27 18L23 12C20 8 15 11 18 16L20 21Q17 20 16 17"
            "L10 6C7 1.7 2 4 3 9L9 29Q11 36 21 38L43 43Z",
        )
        + line(fold, 2.4, "M20 21Q23 26 21 30")
        + path(TEAL, "M37 27Q38 25 41 26L46 27V43Q46 45 43 44L34 42Z")
    )
    yield "🫷", push
    yield "🫸", mirror(push)


def gestures(skin, fold):
    yield (
        "🤌",
        (
            path(fold, "M9 24L19 7Q24 1 27 5L39 23L29 38H16Z")
            + path(
                skin,
                "M13 40Q8 37 7 32L5 24Q4 21 7 19L20 7C23 4 27 8 24 11L15 21L26 10"
                "C29 7 33 11 30 14L21 24L29 17C32 14 36 18 33 21L26 29L24 43H16Z",
            )
            + line(fold, 2.2, "M24 11L14 21L16 28M30 14L21 24L22 31")
            + path(skin, "M34 40Q43 31 40 22L32 6C30 2 24 4 25 9L31 23L26 26Q19 29 18 38L16 46H32Z")
            + line(fold, 2.4, "M25 9L31 23Q18 27 18 36")
        ),
    )
    yield (
        "🤏",
        (
            path(
                skin,
                "M13 16C8 16 6 10 11 8L24 5Q29 4 32 8L43 21Q47 26 43 32L38 39Q35 43 30 43"
                "H19Q15 43 11 40L5 34C1 30 6 25 10 28L18 33H24L26 28L21 25C17 22 19 17 24 17H29"
                "L26 13Z",
            )
            + line(fold, 2.6, "M29 17L35 22M26 28L30 31M15 32Q19 26 24 30M24 33L29 35")
        ),
    )
    yield (
        "🫰",
        (
            path(
                skin,
                "M9 37L5 26C3 21 8 18 12 21Q12 16 17 17L24 20L30 6C32 1 39 3 37 8L32 21"
                "Q43 22 40 32L37 39V44Q37 46 34 46H16Q13 46 13 43V41Z",
            )
            + line(fold, 2.4, "M12 21L15 28C17 34 24 31 22 26L19 19M15 28Q16 35 10 32")
            + line(fold, 10, "M28 18L33 24")
            + line(skin, 8, "M21 9L34 24")
            + line(fold, 2.3, "M28 18L33 24Q27 26 26 34")
        ),
    )
    yield (
        "🤟",
        (
            path(
                skin,
                "M8 33L3 15C2 10 8 9 10 13L14 23C14 18 20 17 21 21Q22 16 28 19L29 6"
                "C29 1 36 1 36 6L35 26L40 20C43 16 48 20 45 24L36 39C30 49 12 48 8 33Z",
            )
            + line(
                fold,
                2.3,
                "M14 23L16 30Q20 35 23 30L21 21M23 30Q29 33 29 27L28 19M35 26Q30 28 29 35",
            )
        ),
    )
    yield (
        "🤙",
        (
            path(
                skin,
                "M13 39L4 27C1 23 5 19 9 22L14 26Q13 21 18 21Q16 16 22 16Q21 10 27 11"
                "L31 13L36 5C39 1 45 4 42 9L36 22Q35 32 29 37L21 44Q18 46 15 42Z",
            )
            + line(
                fold,
                2.4,
                "M22 16L29 21C34 24 37 18 33 15L31 13M18 21L25 26Q31 29 30 22"
                "M14 26L20 31Q25 34 25 26",
            )
        ),
    )
    yield (
        "🖕",
        (
            path(
                skin,
                "M6 30V24C6 19 11 18 13 21Q14 16 20 18V6C20 1 28 1 28 6V18Q34 16 35 21"
                "C38 18 42 20 42 24V31Q42 36 36 40V43Q36 46 33 46H15Q12 46 12 43V40Q6 36 6 30Z",
            )
            + line(fold, 2.3, "M13 21V27M20 18V24M28 18V24M35 21V27M22 13H26")
        ),
    )
    yield (
        "🫵",
        (
            path(
                skin,
                "M6 24Q6 17 13 14L21 9Q25 6 31 9L41 14Q45 16 44 21L42 32Q40 39 33 39H14Q4 38 6 24Z",
            )
            + path(fold, "M7 25L14 24L22 34Q17 44 9 37Z")
            + line(skin, 8, "M15 15L7 24Q3 30 10 31L16 29")
            + line(fold, 2.6, "M21 30V38M31 26V38M40 21L38 29")
            + oval(fold, 22, 22, 12, 12)
            + dot(skin, 22, 21, 9.3)
            + line(fold, 2, "M18 20Q22 17 26 20")
        ),
    )
    thumb = (
        path(
            skin,
            "M8 14C8 9 15 8 16 12C16 7 24 6 25 11C27 7 34 9 33 14L31 23L41 16"
            "C45 13 49 19 44 23L30 35Q27 38 22 38H12Q4 38 3 31L2 19C2 14 5 13 8 14Z",
        )
        + line(fold, 2.3, "M8 14L9 23Q12 28 16 23V12M16 23Q20 29 25 23V11M31 23Q24 26 23 31")
        + rect(TEAL, 7, 35, 22, 8, 2.7)
    )
    yield "🫺", transform("rotate(25 24 24) translate(-.5 -1)", thumb)
    yield "🫹", mirror(transform("rotate(25 24 24) translate(-.5 -1)", thumb))
    fist = (
        path(
            skin,
            "M4 17Q4 10 11 10H23Q27 10 30 13L36 17H44V35H35L27 38Q24 40 20 40H10"
            "C6 40 5 37 6 34C3 33 2 29 4 27Q1 24 4 21Z",
        )
        + line(fold, 2.3, "M5 21H13M4 27H12M6 34H13M15 16L24 20L20 26L19 32Q21 39 27 33L29 27")
        + rect(TEAL, 37, 15, 9, 22, 3)
    )
    yield "🤛", fist
    yield "🤜", mirror(fist)


def together(skin, fold):
    yield (
        "🫶",
        both(
            path(
                skin,
                "M2 29L5 17Q6 14 10 11C16 5 22 7 24 13V21C21 18 19 13 15 17C9 23 18 31 24 35V41"
                "Q18 40 11 34L4 34Q1 34 2 29Z",
            )
            + line(fold, 2, "M6 21L9 17M5 27L8 24M15 32L12 27")
        )
        + line(fold, 2, "M24 14V19M24 36V40"),
    )
    yield (
        "👐",
        both(
            path(
                skin,
                "M2 27L3 15C3 12 7 12 7 15V10C7 7 11 6 11 10V6C11 3 15 3 15 6V10"
                "C15 6 20 6 20 10V24L21 21C22 18 25 19 24 23L22 34Q21 37 18 39V44H8V39Q2 34 2 27Z",
            )
            + line(fold, 1.7, "M7 15V22M11 10V21M15 10V21M20 24Q15 24 13 30")
            + rect(TEAL, 6, 39, 14, 7, 2)
        ),
    )
    yield (
        "🤲",
        both(
            path(
                skin,
                "M3 21L5 16C6 13 9 13 9 16L10 11C11 8 14 8 15 11L17 7C19 3 23 4 23 8V32"
                "Q23 40 13 41Q3 40 3 29Z",
            )
            + line(fold, 2, "M9 16L8 23M15 11L13 21M20 13L18 21")
            + path(skin, "M3 31L1.7 20Q1.7 15 6 18L11 28Z")
            + line(fold, 2, "M6 18L11 28L15 31")
        ),
    )
    yield (
        "✍",
        (
            path(skin, "M45 29L35 21Q30 17 24 18L13 20Q9 21 9 26V35Q10 40 15 37L17 30L26 29L41 40Z")
            + path(INK, "M3 44L6 34L31 5Q36 1 39 7L12 40Z")
            + path(TEAL, "M6 34L28 8L34 14L12 40Z")
            + path(CORAL, "M28 8L32 3Q34 1 37 4Q41 6 39 9L34 14Z")
            + line(fold, 8, "M32 30L22 27L16 34")
            + line(skin, 7, "M33 30L23 28L16 35")
            + line(skin, 8, "M39 29L35 37H24")
            + line(fold, 2.1, "M24 33L30 31M29 37L32 35")
            + path(BLUE, "M45 29Q48 30 46 34L40 43Q38 46 35 43L31 40L40 26Z")
        ),
    )
    yield (
        "🤳",
        (
            path(skin, "M29 46L22 34L10 29L7 20Q7 12 12 11L24 14L34 31L42 41Z")
            + transform(
                "rotate(-14 18 16)",
                rect(INK, 9, 3, 19, 29, 3)
                + rect(NAVY, 11, 5, 15, 25, 2)
                + dot(MINT, 15, 9, 2.3)
                + dot(WHITE, 20, 9, 1.2),
            )
            + line(skin, 5, "M32 30L29 18M7 20L11 19M9 25L14 24M12 30L16 29")
            + path(TEAL, "M22 39L36 31L45 42Q47 46 42 46H27Z")
        ),
    )


def handshake(left, right):
    """Meet along the same diagonal as Canard's single-tone handshake."""
    a, crease = SKIN[left]
    b, _ = SKIN[right]
    return (
        path(crease, "M7 16L23 12L41 26L27 39H20L7 29Z")
        + path(
            a, "M7 14L17 12Q21 11 25 14L39 27Q42 32 36 31Q36 36 31 35Q31 39 27 38Q25 42 21 39L6 27Z"
        )
        + line(crease, 2, "M36 31L32 27M31 35L27 31M27 38L24 35")
        + path(b, "M39 13L31 11Q28 10 24 12L16 17C13 20 16 24 20 22L26 19Q31 22 39 28Z")
        + line(b, 5, "M10 29L12 27M14 32L16 30M18 35L20 33M22 38L23 37")
        + path(TEAL, "M2 13Q2 10 5 9L9 8Q11 8 12 11L16 19L6 30Q2 30 2 27Z")
        + path(BLUE, "M46 13Q46 10 43 9L39 8Q37 8 36 11L32 19L42 30Q46 30 46 27Z")
    )


def drawings():
    for tone, pair in enumerate(SKIN):
        for group in (palms, gestures, together):
            for mark, drawing in group(*pair):
                yield colored(points(mark), tone), drawing
    for key, left, right in pairs("🫱", "🫲", mixed_only=True):
        yield key, handshake(left, right)
