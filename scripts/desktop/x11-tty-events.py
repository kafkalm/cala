"""Record bytes read by the foreground program on a private alternate screen."""
import json
import os
from pathlib import Path
import select
import termios
import time
import tty

root = Path(__file__).parent
old = termios.tcgetattr(0)
events = []
try:
    tty.setraw(0)
    os.write(1, b'\x1b[?1049h\x1b[?1l\x1b[HAlternate screen')
    (root / 'tty-ready').touch()
    until = time.monotonic() + 5
    while time.monotonic() < until and len(events) < 2:
        if select.select([0], [], [], 0.15)[0]:
            events.append(os.read(0, 1000).hex())
    # A single wheel tick must not generate extra arrow presses.
    if select.select([0], [], [], 0.48)[0]:
        events.append(os.read(0, 1000).hex())
finally:
    os.write(1, b'\x1b[?1049l')
    termios.tcsetattr(0, termios.TCSADRAIN, old)
    (root / 'tty-result.json').write_text(json.dumps({'events': events}))
