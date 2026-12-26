"""Anatomy, prosthetics, and expressions in close-up."""

from .ink import (
    BLUE,
    COBALT,
    CORAL,
    DEEP,
    ICE,
    MINT,
    NAVY,
    RED,
    ROSE,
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
    rect,
)
from .variants import colored, points


def anatomy():
    for tone, (skin, shade) in enumerate(SKIN):
        yield (
            colored(points("🦵"), tone),
            (
                path(
                    skin,
                    "M14 3H31Q35 9 31 18Q34 23 31 31L29 38L32 42Q34 46 28 46H13"
                    "C8 46 8 42 12 41L19 37L17 22Q14 17 14 3Z",
                )
                + line(shade, 2.5, "M17 21Q19 24 23 22M27 38L29 38")
            ),
        )
        yield (
            colored(points("🦶"), tone),
            (
                path(
                    skin,
                    "M10 5H28L27 20L34 29L40 28C46 27 48 32 44 35C46 39 41 43 37 43"
                    "H27Q24 42 22 39L17 34C12 32 3 33 4 25Q4 22 8 19Z",
                )
                + line(
                    shade, 2.2, "M44 35Q40 37 36 36M39 37L39 41M34 37V42M29 37L28 41M13 21L14 24"
                )
            ),
        )
        ear = path(skin, "M7 20C7 1 30 -4 39 12Q44 22 32 31Q28 34 25 41C21 49 11 46 10 38Z") + line(
            shade, 3.6, "M14 20C14 5 36 6 33 20Q32 24 26 28M15 19Q27 17 21 26Q17 29 18 33"
        )
        yield colored(points("👂"), tone), ear
        yield (
            colored(points("🦻"), tone),
            (
                path(NAVY, "M10 16C10 -3 43 -4 44 17Q44 30 34 35L25 32Z")
                + ear
                + line(DEEP, 4, "M23 26Q15 20 19 13C26 1 42 9 39 20")
                + dot(BLUE, 21, 27, 5.5)
                + dot(ICE, 21, 27, 2)
                + line(TEAL, 7, "M41 17Q41 24 36 29")
            ),
        )
        yield (
            colored(points("👃"), tone),
            (
                path(
                    skin,
                    "M18 6C19 .5 29 1 30 6L34 23Q47 26 43 36Q41 41 31 41Q24 48 17 41"
                    "Q6 41 5 34Q4 26 14 23Z",
                )
                + path(
                    shade,
                    "M12 38Q9 34 13 33Q19 32 21 42Q17 39 12 38ZM36 38Q39 34 35 33Q29 32 27 42Q31 39 36 38Z",
                )
            ),
        )


def drawings():
    yield from anatomy()
    yield (
        points("🦾"),
        (
            path(NAVY, "M3 30L12 11L22 12L16 24L37 27L42 34L32 42H11Q1 40 3 30Z")
            + path(ICE, "M4 28L11 12L19 16L13 30Z")
            + path(STEEL, "M15 28Q22 16 31 24L41 26V37L15 38Z")
            + path(NAVY, "M9 12L12 6L22 3L29 9L25 17L17 18Z")
            + line(STEEL, 3, "M17 6L23 11M14 10L19 15M25 7L26 12")
            + dot(DEEP, 11, 34, 8)
            + dot(MINT, 11, 34, 4)
            + rect(NAVY, 37, 19, 8, 22, 2)
        ),
    )
    yield (
        points("🦿"),
        (
            path(STEEL, "M14 3H35L30 19L18 20Z")
            + rect(NAVY, 12, 3, 25, 6, 2)
            + line(NAVY, 7, "M24 19V38")
            + dot(DEEP, 24, 20, 8)
            + dot(MINT, 24, 20, 4)
            + path(STEEL, "M18 28H30L28 40H20Z")
            + path(COBALT, "M19 37L28 36L32 42Q33 46 29 46H10Q5 45 9 41Z")
        ),
    )
    yield (
        points("🧠"),
        both(
            path(
                CORAL, "M22.7 10C23 2 12 2 10 10Q3 10 4 20Q-1 26 4 33Q4 39 11 39C14 46 23 45 23 37Z"
            )
            + path(ROSE, "M22.6 12Q23 3 16 4Q11 4 10 10Q3 10 4 20C-3 29 9 34 12 28Q16 33 22.6 30Z")
            + line(
                RED, 2.75, "M11 10Q9 16 15 17Q19 17 19 22M4 20Q9 18 11 23M11 38Q10 33 16 32L16 28"
            )
        ),
    )
    yield (
        points("🫀"),
        (
            line(COBALT, 7, "M10 5L13 20L37 10")
            + line(RED, 5, "M20 4V12M28 4L26 12M36 6L32 15")
            + line(CORAL, 9, "M19 16Q24 2 35 15")
            + line(RED, 5, "M35 19L43 17M35 25L43 24")
            + path(RED, "M7 23C12 11 33 11 38 22Q43 33 39 44Q37 48 24 43C12 38 4 31 7 23Z")
            + path(CORAL, "M17 16C1 32 28 44 38 45L30 32Q26 20 17 16Z")
            + line(BLUE, 6, "M16 20Q25 11 41 10")
            + line(WINE, 2, "M20 21Q21 29 32 36M24 30L22 35M27 32L33 32")
        ),
    )
    yield (
        points("🫁"),
        (
            both(path(CORAL, "M20 14C20 7 13 11 9 16Q1 27 2 41Q3 46 10 43L19 38Q21 37 21 30Z"))
            + line(ROSE, 6, "M24 5V20")
            + line(WINE, 3.4, "M24 19L14 26L10 34M24 19L34 26L38 34M13 28L10 27M35 28L38 27")
        ),
    )
    yield (
        points("🦷"),
        (
            path(
                STEEL,
                "M5 18C-1 2 14 1 24 6C35 1 48 4 43 19C39 30 39 45 33 46C27 46 29 30 24 30"
                "C19 30 21 46 15 46C9 46 9 30 5 18Z",
            )
            + path(
                ICE,
                "M6 17C2 4 13 3 24 8C33 3 45 3 41 17L35 36C32 47 32 25 24 25C14 25 15 47 12 35Z",
            )
            + line(WHITE, 4, "M11 16Q10 9 17 11")
        ),
    )
    yield (
        points("🦴"),
        (
            path(
                STEEL,
                "M10 28L28 10C25 1 39 -2 39 8C49 8 49 22 39 20L20 39C23 49 9 49 9 40C0 40 0 26 10 28Z",
            )
            + path(
                ICE,
                "M11 29L29 10C27 3 37 1 38 10C48 11 45 20 38 17L17 37C20 47 10 46 10 37C1 37 2 27 11 29Z",
            )
        ),
    )
    yield (
        points("👅"),
        (
            oval(WINE, 24, 18, 21, 14)
            + path(WHITE, "M8 10Q24 1 40 10L37 15Q24 19 11 15Z")
            + path(CORAL, "M11 25Q24 18 37 25V34C37 49 11 49 11 34Z")
            + line(RED, 3, "M24 24V34")
        ),
    )
    for mark, biting in [("👄", False), ("🫦", True)]:
        lips = path(RED, "M2 23L14 13Q19 9 24 14Q29 9 34 13L46 23Q37 38 24 38Q11 38 2 23Z") + path(
            WINE, "M5 23Q24 17 43 23Q24 34 5 23Z"
        )
        if biting:
            lips += (
                path(CORAL, "M5 24Q18 29 27 22Q35 18 43 23Q36 36 23 36Q12 35 5 24Z")
                + path(WHITE, "M10 21Q20 18 34 21L31 29Q22 31 19 26L14 26Z")
                + line(RED, 2.3, "M19 28Q25 33 32 30")
            )
        else:
            lips += path(WHITE, "M10 23Q24 19 38 23Q24 29 10 23Z")
        yield points(mark), lips
