# Reading benchmark: tokens an agent reads, with and without Curator

How many tokens does a coding agent read to do a task, when it opens files the usual way and when it uses
Curator's MCP tools? This benchmark replays the reading deterministically. No model is called, so anyone can
rerun it for free and get the same numbers.

## Method

- **Apps:** Bluesky (`src`), Mattermost Mobile (`app`) and Dub (`apps/web`) at the commits in
  [`../budgets.json`](../budgets.json).
- **Tasks:** 50 components and hooks per app, chosen at random with a fixed seed (tests and stories
  excluded). Two tasks for each:
  - **Change one section** (state, effects, handlers, return …, picked at random). Three ways to read it:
    - *Whole file*: search for the name (file list), then read the defining file. This is how agents
      usually work.
    - *Whole component*: a careful agent. Same search, then read exactly the component's lines.
    - *With Curator*: same search, then the MCP `outline` of the file, then only that section's lines and
      the component's first lines.
  - **Find where it is used:** `grep -rnw` (every matching line) against the MCP `map` of the file (who
    imports it).
- **Counting:** tokens are estimated as characters ÷ 4 for every side. Reads are counted with their
  line-number prefix, as agents see them.

## Results (Curator 0.1.5, 2026-12-21)

| App | Whole file | Whole component | With Curator | Saved vs whole file | Saved vs whole component |
|---|---|---|---|---|---|
| Bluesky | 173,328 | 38,853 | 25,843 | 85% | 33% |
| Mattermost Mobile | 73,311 | 42,264 | 16,722 | 77% | 60% |
| Dub | 100,472 | 26,706 | 16,713 | 83% | 37% |
| **All (150 tasks)** | **347,111** | **107,823** | **59,278** | **83%** | **45%** |

- **Per task vs whole file:** median saving 78%; the middle half of tasks save 53–89%.
- **Against the careful agent:** Curator read more in 65 of 150 tasks. On small components the outline
  costs more than it saves.
- **Finding usages:** 79,156 tokens with grep, 11,873 with the map (85% fewer). The map answer was the
  bigger one in 44 of 150 tasks; the total saving comes from names used in many places.
- **Fixed cost per session:** about 1,800 tokens (MCP tool list ≈ 880, rules in `CLAUDE.md` ≈ 900–1,000).
  Against whole-file reading, one task repays it; against the careful agent, about six.
- **Organising first barely changes reading cost** (58,746 instead of 59,278 tokens): the saving comes from
  the outline and the map.

## Limits

This measures reading cost, not agent behaviour. It does not show whether agents succeed more often or
need fewer turns, nor how often reading one section leads to a second read. A benchmark with real agent runs
would measure that, at the cost of model usage.

## Rerun

```sh
bench/fetch.sh /tmp/apps
CURATOR=target/release/curator python3 bench/reading/reading_bench.py bluesky /tmp/apps/bluesky src 50 > bluesky.json
python3 bench/reading/summary.py   # tables from results.json
```
