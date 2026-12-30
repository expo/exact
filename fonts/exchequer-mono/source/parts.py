"""Carry the asymmetric stress of the O and o into bowls of different sizes."""
from draw import cut, join


def fit(path, x, y, right, top):
    left, low, high_x, high_y = path.bounds
    sx = (right - x) / (high_x - left)
    sy = (top - y) / (high_y - low)
    return path.transform(sx, 0, 0, sy, x - sx * left, y - sy * low)


def bowl(model, x, y, right, top, side, bar):
    body, eye = sorted(model.contours, key=lambda c: -abs(c.area))
    return cut(fit(body, x, y, right, top),
               fit(eye, x + side, y + bar, right - side, top - bar))


def portion(path, test):
    return join(*(c for c in path.contours if test(*c.bounds)))
