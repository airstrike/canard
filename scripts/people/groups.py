"""Pairs, families and people symbols. All pair arguments are in reading order."""

from .heads import SHIRTS, portrait
from .ink import (
    BLUE,
    COBALT,
    DEEP,
    INK,
    NAVY,
    ORANGE,
    PINE,
    PLUM,
    RED,
    TEAL,
    dot,
    heart,
    line,
    mirror,
    path,
    place,
    rect,
    transform,
)
from .motion import Figure
from .variants import ADULTS, colored, pairs, points


def hand_in_hand(left, right):
    def side(person):
        return (
            line(NAVY, 4.6, "M9 29L8 42M15 29L16 42")
            + line(DEEP, 3.5, "M8 44H5M16 44H19")
            + line(person.skin, 4, "M4 28L8 19M16 19L24 27")
            + person.body(12, 22)
            + person.head(12, 10, 18)
        )

    return side(left) + mirror(side(right))


def couple(left, right, kiss):
    def half(person):
        expression = "kiss" if kiss else "smile"
        face = portrait(person.tone, person.gender, expression=expression)
        x, angle = (14, -25) if kiss else (12, 5)
        return path(person.shirt, "M1 45Q2 33 13 33Q22 33 25 46H2Z") + place(
            face, x, 25 if kiss else 27, 24 if kiss else 22, angle
        )

    art = half(left) + mirror(half(right))
    if kiss:
        return art + place(heart(), 24, 9, 19) + path(RED, "M21 31L24 30L27 31L24 34Z")
    return art + place(heart(), 24, 9, 21)


def relationships(left, right, together, kiss=False):
    """Use the single-codepoint form where Unicode has one for matching tones."""
    a, b = ADULTS.index(left), ADULTS.index(right)
    if together:
        join = ("🤝",)
        single = {"👩👨": "👫", "👨👨": "👬", "👩👩": "👭"}.get(left + right)
    else:
        join = ("❤", "💋") if kiss else ("❤",)
        single = ("💏" if kiss else "💑") if a == 0 else None

    def render(tone_left, tone_right):
        first, second = Figure(tone_left, a), Figure(tone_right, b)
        if together:
            return hand_in_hand(first, second)
        return couple(first, second, kiss)

    if single:
        for tone in range(6):
            yield colored(points(single), tone), render(tone, tone)
    for key, tone_left, tone_right in pairs(left, right, *join, mixed_only=bool(single)):
        yield key, render(tone_left, tone_right)


def family(parents, children):
    def row(group, child):
        size, y = (20, 32) if child else (28 if len(group) == 1 else 24, 14)
        positions = [24] if len(group) == 1 else [13, 35]
        art = ""
        for member, x in zip(group, positions):
            gender = ("🧒👦👧" if child else ADULTS).index(member)
            color = (TEAL, ORANGE, PLUM)[gender] if child else SHIRTS[gender]
            torso = path(
                color,
                "M-11 46Q-11 36 0 36Q11 36 11 46Z"
                if child
                else "M-8 46Q-12 46-12 42V33Q-12 21 0 21Q12 21 12 33V42Q12 46 8 46Z",
            )
            art += transform(f"translate({x} 0)", torso)
            art += place(portrait(0, gender, age="child" if child else "adult"), x, y, size)
        return art

    return row(parents, False) + row(children, True)


def silhouette(color):
    return path(
        color,
        "M2 43Q2 35 14 31L19 29V26Q12 22 12 13Q12 2 24 2Q36 2 36 13Q36 22 29 26"
        "V29L34 31Q46 35 46 43Q46 46 42 46H6Q2 46 2 43Z",
    )


def neutral_family(adults, children):
    art = ""
    for x in [24] if adults == 1 else [13, 35]:
        art += place(silhouette(NAVY), x, 17, 33 if adults == 1 else 25)
    for x in [24] if children == 1 else [15, 33]:
        art += place(silhouette(BLUE), x, 36, 22)
    return art


def symbols():
    yield (
        "🗣",
        (
            path(
                COBALT, "M2 44L8 32Q5 25 5 15C5 -2 31 -2 31 14L36 21L31 23V30Q31 35 21 34L25 45H2Z"
            )
            + dot(INK, 24, 15, 2.3)
            + line(TEAL, 3, "M38 21L43 16M39 27H45M38 33L43 38")
        ),
    )
    yield "👤", silhouette(COBALT)
    yield "👥", place(silhouette(NAVY), 30, 21, 36) + place(silhouette(BLUE), 18, 29, 36)
    yield (
        "🫂",
        (
            place(silhouette(NAVY), 18, 21, 30, 17)
            + place(silhouette(COBALT), 30, 22, 30, -17)
            + rect(COBALT, 7, 23, 34, 22, 6)
            + line(NAVY, 8, "M11 25Q15 33 35 38")
            + line(BLUE, 8, "M38 24Q33 31 14 36")
        ),
    )
    yield "👪", family("🧑🧑", "🧒")
    for adults in (1, 2):
        for children in (1, 2):
            yield "🧑" * adults + "🧒" * children, neutral_family(adults, children)
    yield (
        "👣",
        (
            path(NAVY, "M6 23C4 17 12 12 17 17Q21 21 20 26L18 38C17 46 8 47 8 39Q9 30 6 23Z")
            + line(NAVY, 5, "M5 16V15M11 11V10M18 10V8")
            + path(
                COBALT, "M42 18C43 13 35 10 30 14Q27 17 28 22L30 32C31 40 40 41 40 33Q39 25 42 18Z"
            )
            + line(COBALT, 5, "M43 12V11M37 7V6M30 6V4")
        ),
    )
    yield (
        "🫆",
        (
            line(
                COBALT,
                3.8,
                "M4 23C4 -3 44 -3 44 23V27M10 28V22C10 4 38 4 38 22Q38 34 42 35"
                "M8 35Q16 35 16 23C16 12 31 12 31 22Q31 37 38 40",
            )
            + line(PINE, 3.8, "M14 41Q22 36 22 23M26 31Q26 39 32 44M21 45L23 42")
        ),
    )


def drawings():
    for left, right in ("🧑🧑", "👩👨", "👨👨", "👩👩"):
        yield from relationships(left, right, together=True)
        yield from relationships(left, right, together=False)
        yield from relationships(left, right, together=False, kiss=True)
    for parents in ("👨👩", "👨👨", "👩👩", "👨", "👩"):
        for children in ("👦", "👧", "👧👦", "👦👦", "👧👧"):
            yield points(*parents, *children), family(parents, children)
    for mark, art in symbols():
        yield points(*mark), art
