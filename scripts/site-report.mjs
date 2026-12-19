// Writes the website's release report (report.json): the release version, and for each benchmark app
// (bench/budgets.json, pinned commits) run with that release's binary: file counts from `curator report`
// and the time of `curator check <folder>` (what the CI budget measures); plus the version each
// distribution channel serves. The page reads it on load; its built-in numbers are the fallback.
//
// node scripts/site-report.mjs <curator binary> <corpus dir> <out file>
// Needs the corpus (sh bench/fetch.sh). No dependencies (Node 20+).
import { execFileSync, spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const [binArg, corpusDir, out] = process.argv.slice(2);
if (!binArg || !corpusDir || !out) {
  console.error("usage: node scripts/site-report.mjs <curator> <corpus dir> <out file>");
  process.exit(2);
}

// Each app runs in its own folder: the binary path must not be relative.
const bin = binArg.includes("/") ? resolve(binArg) : binArg;

const LABELS = { bluesky: "Bluesky", mattermost: "Mattermost Mobile", dub: "Dub" };
const RUNS = 3; // the fastest of three, like a warm editor

const version = "v" + execFileSync(bin, ["--version"], { encoding: "utf8" }).trim().split(/\s+/).pop();
const budgets = JSON.parse(readFileSync("bench/budgets.json", "utf8"));

const apps = [];
for (const c of budgets.corpus) {
  const cwd = join(corpusDir, c.name);
  const report = JSON.parse(
    execFileSync(bin, ["report", "--json", "--no-history", c.path], { cwd, encoding: "utf8", maxBuffer: 64 << 20 }),
  ).report;
  // `check` exits 1 when files would change: that is expected here.
  let best = Infinity;
  for (let i = 0; i < RUNS; i++) {
    const t = process.hrtime.bigint();
    const r = spawnSync(bin, ["check", c.path], { cwd, stdio: "ignore" });
    if (r.status !== 0 && r.status !== 1) throw new Error(`${c.name}: curator check exited ${r.status}`);
    best = Math.min(best, Number(process.hrtime.bigint() - t) / 1e6);
  }
  apps.push({
    name: c.name,
    label: LABELS[c.name] || c.name,
    path: c.path,
    commit: c.commit.slice(0, 7),
    files: report.files,
    organised: report.organised,
    unorganisedPct: Math.round((100 * (report.files - report.organised)) / report.files),
    ms: Math.round(best),
  });
  console.log(`${c.name}: ${report.files} files, ${report.organised} organised, ${Math.round(best)} ms`);
}

// What each channel serves now (null when it cannot be read: the page keeps its own label).
async function json(url, init) {
  try {
    const r = await fetch(url, { ...init, signal: AbortSignal.timeout(15000) });
    return r.ok ? await r.json() : null;
  } catch {
    return null;
  }
}
const ver = (v) => (typeof v === "string" && /^\d+\.\d+\.\d+/.test(v) ? v : null);
const channels = {
  npm: ver((await json("https://registry.npmjs.org/codecurator/latest"))?.version),
  vscode: ver((await json("https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery", {
    method: "POST",
    headers: { "Content-Type": "application/json", Accept: "application/json;api-version=3.0-preview.1" },
    body: JSON.stringify({ filters: [{ criteria: [{ filterType: 7, value: "codecurator.curator" }] }], flags: 1 }),
  }))?.results?.[0]?.extensions?.[0]?.versions?.[0]?.version),
  openvsx: ver((await json("https://open-vsx.org/api/codecurator/curator"))?.version),
  jetbrains: ver(((await json("https://plugins.jetbrains.com/api/plugins/37480/updates?size=10")) || []).find((u) => u.approve)?.version),
};
console.log("channels:", channels);

const result = {
  version,
  generated: new Date().toISOString().slice(0, 10),
  machine: process.env.RUNNER_OS ? `GitHub-hosted ${process.env.RUNNER_OS} runner` : "local machine",
  runs: RUNS,
  apps,
  channels,
};
writeFileSync(out, JSON.stringify(result, null, 2) + "\n");
console.log(`wrote ${out}`);
