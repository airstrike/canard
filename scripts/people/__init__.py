"""Canard people, gestures, activities and hair components."""

from . import body, fantasy, gestures, groups, hands, heads, ink, motion, roles, sports

__all__ = ["drawings", "ink"]


def drawings():
    yield from hands.drawings()
    yield from body.drawings()
    yield from heads.drawings()
    yield from gestures.drawings()
    yield from roles.drawings()
    yield from fantasy.drawings()
    yield from motion.drawings()
    yield from sports.drawings()
    yield from groups.drawings()
