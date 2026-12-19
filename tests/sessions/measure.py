"""Compare two local ydodesk builds with the same isolated Krita workload."""

import argparse
import json
from pathlib import Path
import subprocess as sp
import sys
import time

import tiktoken

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("before", type=Path)
parser.add_argument("after", type=Path)
parser.add_argument("--approve-test-dialogs", required=True, action="store_true")
args = parser.parse_args()
encoding = tiktoken.get_encoding("o200k_base")


def count(text):
    return len(encoding.encode_ordinary(text))


def measure(label, binary):
    runner = Path(__file__).with_name("portals.py")
    started = time.monotonic()
    run = sp.run(
        [
            sys.executable,
            str(runner),
            "kde",
            str(binary.resolve(strict=True)),
            "--approve-test-dialogs",
            "--" + label,
        ],
        stdout=sp.PIPE,
        text=True,
        check=True,
        timeout=120,
    )
    lines = run.stdout.splitlines()
    assert "PASS --" + label in lines
    (trace,) = [json.loads(line[6:]) for line in lines if line.startswith("TRACE ")]
    totals = [
        sum(count(json.dumps(pair[i], separators=(",", ":"), ensure_ascii=False)) for pair in trace)
        for i in (0, 1)
    ]
    skill = sp.check_output([str(binary.resolve()), "--skill"], text=True)
    return {
        "calls": len(trace),
        "commands": sum(len(cmd.get("steps", [cmd])) for cmd, _ in trace),
        "request": totals[0],
        "reply": totals[1],
        "json_tokens": sum(totals),
        "core_skill_separately": count(skill),
        "lab_seconds": round(time.monotonic() - started, 2),
    }


if not __debug__:
    sys.exit("Test assertions must be enabled")
for label in ("before", "after"):
    print(json.dumps({label: measure(label, getattr(args, label))}), flush=True)
