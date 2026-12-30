"""The strokes and heights that the added letters share, measured on the approved ones."""
from types import SimpleNamespace


def measures(bold):
    """Lowercase first, capitals with a large letter.

    l, s   side and width of an upright          b   a level stroke at the x-height
    x      flat x-height, o its overshoot        d   how deep p and q reach
    L, S   the same for the capitals of H        B   the arms of E, M its middle arm
    t      an upright where three or more stand together, T among capitals
    """
    if bold:
        return SimpleNamespace(l=43, s=122, x=547, o=559, u=-12, b=89, d=-231, t=112,
                               L=51, S=129, H=716, O=728, B=101, M=99, T=118)
    return SimpleNamespace(l=55, s=75, x=536, o=547, u=-11, b=57, d=-226, t=72,
                           L=63, S=78, H=716, O=727, B=64, M=64, T=74)
