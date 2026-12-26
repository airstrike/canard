"""Recipes for Unicode people sequences, without presentation selectors."""

from itertools import product

ADULTS = "🧑👨👩"
GENDER = ("", "♂", "♀")


def points(*parts):
    return tuple(map(ord, "\u200d".join(p for p in parts if p)))


def colored(key, tone):
    return (key[0], 0x1F3FA + tone, *key[1:]) if tone else key


def pairs(left, right, *join, mixed_only=False):
    """The first modifier belongs to the person at the viewer's left."""
    if not mixed_only:
        yield points(left, *join, right), 0, 0
    for a, b in product(range(1, 6), repeat=2):
        if a != b or not mixed_only:
            key = colored(points(left, *join, right), a)
            yield (*key, 0x1F3FA + b), a, b
