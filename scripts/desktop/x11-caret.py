"""Check the real focused line on the disposable X display after a keyboard edit."""
from PIL import ImageGrab, ImageChops
import sys
import time

x, y = map(int, sys.argv[1:3])
area = (x + 988, y + 751, x + 1250, y + 788)


def frames():
    result = []
    for _ in range(9):
        result.append(ImageGrab.grab(bbox=area).convert("L"))
        time.sleep(.16)
    return result


# The typed line is static apart from the caret. Both phases should appear.
before = frames()
dark = before[0]
light = before[0]
for frame in before[1:]:
    dark = ImageChops.darker(dark, frame)
    light = ImageChops.lighter(light, frame)
rect = ImageChops.difference(light, dark).point(lambda p: 255 if p > 32 else 0).getbbox()
assert rect, "No blink after typing or moving"
left, top, right, bottom = rect
assert 1 <= right - left <= 3 and 12 <= bottom - top <= 26, rect

if sys.argv[3] == "idle":
    time.sleep(5)
    for frame in frames():
        delta = ImageChops.difference(dark, frame)
        assert delta.getextrema()[1] < 16, "Caret did not rest in its visible phase"
print(left + x + 988)
