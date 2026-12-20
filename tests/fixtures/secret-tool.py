#!/usr/bin/python3
"""Private fake libsecret client. Accept only synthetic portal fixture values."""

import os
from pathlib import Path
import sys

assert sys.argv[-6:-1] == ["application", "ydodesk", "interface", "RemoteDesktop", "devices"]
path = Path(os.environ["XDG_RUNTIME_DIR"]) / ("fixture-" + sys.argv[-1])
if sys.argv[1] == "lookup":
    if not path.exists():
        sys.exit(1)
    sys.stdout.write(path.read_text())
elif sys.argv[1] == "store":
    token = sys.stdin.read()
    assert token in ("fixture-first", "fixture-next")
    path.write_text(token)
elif sys.argv[1] == "clear":
    path.unlink()
else:
    sys.exit(2)
