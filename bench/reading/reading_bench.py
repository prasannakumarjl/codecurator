"""Reading-cost benchmark: what an agent reads to do a task, without and with Curator. No model calls.

Tasks are sampled at random (fixed seed) from the components and hooks of each app.
- section: change one section (state, effects, handlers, return …) of component or hook X.
  without: find files naming X (grep, file list) → read the defining file whole (2000-line pages).
  with:    same file list → MCP `outline` of that file → read only that section's lines (+ the signature).
  with+organised: the same after `curator organise` (a section is one contiguous range).
- usages: which files use X.
  without: grep -rnw X (matching lines, as agents read them).
  with:    MCP `map` of the defining file (its `usedBy`).
Usage: CURATOR=path/to/curator python3 bench/reading/reading_bench.py <app> <checkout> <src> <tasks>
(the apps and commits of bench/budgets.json; bench/fetch.sh fetches them). It changes the checkout and resets
it with git afterwards. No model is called. Tokens ≈ characters / 4 for both sides. Read output is counted with its line-number prefix, as agents see it.
"""
import json, os, random, re, shutil, subprocess, sys

CUR = os.environ.get("CURATOR", "curator")
# Curator runs inside each app's checkout: make a relative path (`target/release/curator`) absolute first.
CUR = os.path.abspath(CUR) if os.sep in CUR else (shutil.which(CUR) or CUR)
ENV = dict(os.environ, CURATOR_NO_WELCOME="1")
PAGE = 2000


def tok(s):
    return (len(s) + 3) // 4


def read_lines(path, start=1, end=None):
    lines = open(path, errors="replace").read().split("\n")
    end = len(lines) if end is None else min(end, len(lines))
    return "".join(f"{i:>6}\t{lines[i - 1]}\n" for i in range(start, end + 1))


def read_whole(path):
    n = open(path, errors="replace").read().count("\n") + 1
    return "".join(read_lines(path, s, min(s + PAGE - 1, n)) for s in range(1, n + 1, PAGE))


class Mcp:
    def __init__(self, cwd):
        self.p = subprocess.Popen([CUR, "mcp"], cwd=cwd, env=ENV, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True)
        self.id = 0
        self.call_raw("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                     "clientInfo": {"name": "bench", "version": "0"}})
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        self.p.stdin.flush()

    def call_raw(self, method, params):
        self.id += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            msg = json.loads(self.p.stdout.readline())
            if msg.get("id") == self.id:
                return msg["result"]

    def tool(self, name, args):
        r = self.call_raw("tools/call", {"name": name, "arguments": args})
        return "".join(c.get("text", "") for c in r["content"])

    def close(self):
        self.p.kill()


def grep_files(root, name, src):
    r = subprocess.run(["grep", "-rlw", "--include=*.ts", "--include=*.tsx", "--include=*.js", "--include=*.jsx",
                        name, src], cwd=root, capture_output=True, text=True)
    return r.stdout


def grep_lines(root, name, src):
    r = subprocess.run(["grep", "-rnw", "--include=*.ts", "--include=*.tsx", "--include=*.js", "--include=*.jsx",
                        name, src], cwd=root, capture_output=True, text=True)
    return r.stdout


def outline_json(root, f):
    r = subprocess.run([CUR, "outline", "--json", f], cwd=root, env=ENV, capture_output=True, text=True)
    return json.loads(r.stdout)


def section_reads(root, f, name, label, mcp):
    """MCP outline + the section's line ranges + the symbol's first lines. None if the symbol has no such section."""
    o = outline_json(root, f)
    sym = next((s for s in o.get("symbols", []) if s["name"] == name), None)
    if not sym:
        return None
    ranges = [(s["start"], s["end"]) for s in sym.get("sections", []) if s["label"] == label]
    if not ranges:
        return None
    text = mcp.tool("outline", {"file": f})
    text += read_lines(os.path.join(root, f), sym["start"], min(sym["start"] + 2, sym["end"]))
    for a, b in ranges:
        text += read_lines(os.path.join(root, f), a, b)
    return text, len(ranges)


def run(app, root, src, n, seed):
    m = json.loads(subprocess.run([CUR, "map", "--stdout"], cwd=root, env=ENV, capture_output=True,
                                  text=True).stdout)
    cands = []
    for f, v in sorted(m.items()):
        if not f.startswith(src) or ".test." in f or ".stories." in f:
            continue
        for name in (v.get("components") or []) + (v.get("hooks") or []):
            cands.append((f, name))
    rng = random.Random(seed)
    rng.shuffle(cands)
    results = []
    mcp = Mcp(root)
    for f, name in cands:
        if len([r for r in results if r["task"] == "section"]) >= n:
            break
        o = outline_json(root, f)
        sym = next((s for s in o.get("symbols", []) if s["name"] == name), None)
        labels = sorted({s["label"] for s in (sym or {}).get("sections", [])})
        if not labels:
            continue
        label = rng.choice(labels)
        files = grep_files(root, name, src)
        without = files + read_whole(os.path.join(root, f))
        w = section_reads(root, f, name, label, mcp)
        if not w:
            continue
        careful = files + read_lines(os.path.join(root, f), sym["start"], sym["end"])
        results.append({"app": app, "task": "section", "file": f, "symbol": name, "section": label,
                        "without_careful": tok(careful),
                        "file_lines": o["lines"], "fragments": w[1],
                        "without": tok(without), "with": tok(files + w[0]), "reads_without": 1,
                        "reads_with": 1 + w[1]})
        used = grep_lines(root, name, src)
        mp = mcp.tool("map", {"path": f})
        results.append({"app": app, "task": "usages", "file": f, "symbol": name,
                        "without": tok(used), "with": tok(mp)})
    overhead = {"tools": tok(json.dumps(mcp.call_raw("tools/list", {})["tools"]))}
    mcp.close()
    return results, overhead


def run_organised(app, root, src, results):
    """Section tasks again after `curator organise` of each task's file (in place; caller resets the repo)."""
    files = sorted({r["file"] for r in results if r["task"] == "section"})
    subprocess.run([CUR, "organise", *files], cwd=root, env=ENV, capture_output=True)
    mcp = Mcp(root)
    for r in results:
        if r["task"] != "section":
            continue
        w = section_reads(root, r["file"], r["symbol"], r["section"], mcp)
        files_list = grep_files(root, r["symbol"], src)
        r["with_organised"] = tok(files_list + w[0]) if w else None
        r["fragments_organised"] = w[1] if w else None
    mcp.close()


if __name__ == "__main__":
    app, root, src, n = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
    res, overhead = run(app, root, src, n, seed=20261221)
    subprocess.run(["git", "checkout", "-q", "--", "."], cwd=root)
    run_organised(app, root, src, res)
    subprocess.run(["git", "checkout", "-q", "--", "."], cwd=root)
    subprocess.run(["git", "clean", "-qfd", ".curator"], cwd=root)
    print(json.dumps({"app": app, "overhead": overhead, "results": res}))
