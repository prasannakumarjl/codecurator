"""Print the tables of bench/reading/README.md from results.json."""
import json, os, statistics as st

d = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "results.json")))


def saved(a, b):
    return f"{100 * (1 - b / a):.0f}%"


sec_all, use_all = [], []
print("| App | Whole file | Whole component | With Curator | Saved vs whole file | Saved vs whole component |")
print("|---|---|---|---|---|---|")
for app in d["apps"]:
    sec = [r for r in app["results"] if r["task"] == "section"]
    use = [r for r in app["results"] if r["task"] == "usages"]
    sec_all += sec
    use_all += use
    w, c, k = (sum(r[x] for r in sec) for x in ("without", "without_careful", "with"))
    print(f"| {app['app']} | {w:,} | {c:,} | {k:,} | {saved(w, k)} | {saved(c, k)} |")
w, c, k = (sum(r[x] for r in sec_all) for x in ("without", "without_careful", "with"))
print(f"| **all ({len(sec_all)} tasks)** | **{w:,}** | **{c:,}** | **{k:,}** | **{saved(w, k)}** | **{saved(c, k)}** |")
per = [100 * (1 - r["with"] / r["without"]) for r in sec_all]
q = st.quantiles(per, n=4)
print(f"\nPer task vs whole file: median {st.median(per):.0f}%, middle half {q[0]:.0f}–{q[2]:.0f}%.")
more = sum(1 for r in sec_all if r["with"] > r["without_careful"])
print(f"Curator read more than the whole component in {more} of {len(sec_all)} tasks.")
u, uk = sum(r["without"] for r in use_all), sum(r["with"] for r in use_all)
more = sum(1 for r in use_all if r["with"] > r["without"])
print(f"Usages: grep {u:,}, map {uk:,} ({saved(u, uk)} saved); map bigger in {more} of {len(use_all)} tasks.")
org = sum(r["with_organised"] for r in sec_all)
print(f"After organising: {org:,} (was {k:,}).")
