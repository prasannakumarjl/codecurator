#!/bin/sh
# Fetch the benchmark corpus (bench/budgets.json) at its pinned commits into $1 (default: bench/corpus).
set -eu
dir=${1:-bench/corpus}
mkdir -p "$dir"
python3 - "$dir" <<'PY'
import json, os, subprocess, sys, time
dest = sys.argv[1]
for c in json.load(open("bench/budgets.json"))["corpus"]:
    d = os.path.join(dest, c["name"])
    if not os.path.isdir(os.path.join(d, ".git")):
        subprocess.run(["git", "init", "-q", d], check=True)
        subprocess.run(["git", "-C", d, "remote", "add", "origin", c["repo"]], check=True)
    head = subprocess.run(["git", "-C", d, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    if head != c["commit"]:
        subprocess.run(["git", "-C", d, "fetch", "-q", "--depth", "1", "origin", c["commit"]], check=True)
        subprocess.run(["git", "-C", d, "checkout", "-q", "--force", c["commit"]], check=True)
    # Rewrite the index as any `git status` does in a working copy: right after a checkout every
    # entry is "racily clean" and each `git diff` re-hashes all files (240 ms instead of 30 ms).
    # The index must be written at least a second after the files for that to stick.
    time.sleep(1.1)
    subprocess.run(["git", "-C", d, "status", "--short"], check=True, capture_output=True)
    print(c["name"], c["commit"][:7])
PY
