// The landing page's installer: pick a stack and a place to use Curator, get the exact steps.
// State lives in the URL (?stack=flutter&use=vscode) so a link can open the right steps.
(() => {
  // The release this page was last updated for. On load the page asks GitHub for the newest
  // release and uses that instead, so versions and download links follow each release.
  let VERSION = "v0.1.4";
  const REPO = "prasannakumarjl/codecurator";
  const SITE = "https://prasannakumarjl.github.io/codecurator";
  const release = () => `https://github.com/${REPO}/releases/download/${VERSION}`;

  const STACKS = [
    { id: "react", label: "React · RN · Next", js: true, dir: "src" },
    { id: "angular", label: "Angular", js: true, dir: "src" },
    { id: "vue", label: "Vue", js: true, dir: "src" },
    { id: "svelte", label: "Svelte", js: true, dir: "src" },
    { id: "flutter", label: "Flutter", dir: "lib" },
    { id: "swift", label: "SwiftUI", dir: "Sources" },
    { id: "kotlin", label: "Kotlin · Compose", dir: "app/src" },
    { id: "python", label: "Python", dir: "." },
    { id: "java", label: "Java", dir: "src" },
    { id: "go", label: "Go", dir: "." },
  ];
  const USES = [
    { id: "terminal", label: "Terminal" },
    { id: "vscode", label: "VS Code" },
    { id: "cursor", label: "Cursor" },
    { id: "jetbrains", label: "JetBrains" },
    { id: "claude", label: "Claude Code" },
    { id: "prettier", label: "Prettier", js: true },
    { id: "eslint", label: "ESLint", js: true },
    { id: "github", label: "GitHub Actions" },
  ];

  // Ways to install. A project install is per repo (JS projects); a machine install puts `curator` on PATH,
  // which editors and agents need.
  const PMS = [
    { id: "npm", add: "npm i -D", run: "npx curator" },
    { id: "pnpm", add: "pnpm add -D", run: "pnpm exec curator" },
    { id: "yarn", add: "yarn add -D", run: "yarn curator" },
    { id: "bun", add: "bun add -d", run: "bunx curator" },
  ];
  const MACHINE = [
    { id: "unix", label: "macOS / Linux", code: `curl -fsSL ${SITE}/install.sh | sh` },
    { id: "windows", label: "Windows", code: `irm ${SITE}/install.ps1 | iex`, shell: "PowerShell" },
    { id: "node", label: "npm (global)", code: "npm i -g codecurator" },
    { id: "cargo", label: "Cargo", get code() { return `cargo install --locked --git https://github.com/${REPO} --tag ${VERSION} curator_cli`; } },
  ];

  const os = (() => {
    const p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent;
    return /win/i.test(p) ? "windows" : "unix";
  })();

  const params = new URLSearchParams(location.search);
  const state = {
    stack: STACKS.some((s) => s.id === params.get("stack")) ? params.get("stack") : "react",
    use: USES.some((u) => u.id === params.get("use")) ? params.get("use") : "terminal",
    pm: "npm",
    machine: os,
  };

  // ---- tiny DOM helpers (textContent only: nothing here is parsed as HTML)
  const el = (tag, props = {}, ...kids) => {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === "class") n.className = v;
      else if (k === "on") for (const [e, f] of Object.entries(v)) n.addEventListener(e, f);
      else n.setAttribute(k, v);
    }
    for (const k of kids.flat()) if (k != null && k !== false) n.append(k);
    return n;
  };

  // A code block. Lines starting with "$ " get a prompt; text after "  # " is a comment. Copy takes the commands only.
  const code = (text, { file, prompt = true } = {}) => {
    const lines = text.split("\n");
    const copyText = lines
      .map((l) => (prompt ? l.replace(/\s+# .*$/, "") : l))
      .filter((l) => !(prompt && /^\s*#/.test(l)))
      .join("\n");
    const parts = lines.map((l) => (prompt ? l.match(/^(.*?)(?:\s+(# .*))?$/) : [l, l, ""]));
    const width = Math.max(0, ...parts.filter((m) => m[2]).map((m) => m[1].length)); // line comments up
    const pre = el("pre", {}, ...lines.flatMap((l, i) => {
      const out = [];
      const m = parts[i];
      if (prompt && m[1] && !/^\s*#/.test(l)) out.push(el("span", { class: "p" }, "$ "));
      if (prompt && /^\s*#/.test(l)) out.push(el("span", { class: "c" }, l));
      else {
        out.push(m[2] ? m[1].padEnd(width) : m[1]);
        if (m[2]) out.push(el("span", { class: "c" }, "   " + m[2]));
      }
      if (i < lines.length - 1) out.push("\n");
      return out;
    }));
    const btn = el("button", { type: "button", class: "copy", "aria-label": "Copy to clipboard" }, "Copy");
    btn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(copyText);
        btn.textContent = "Copied";
        btn.classList.add("done");
        setTimeout(() => { btn.textContent = "Copy"; btn.classList.remove("done"); }, 1600);
      } catch { /* clipboard blocked: the text stays selectable */ }
    });
    return el("div", { class: "code" }, file ? el("span", { class: "file" }, file) : null, pre, btn);
  };

  const tabs = (items, current, onPick, labelOf = (x) => x.label || x.id) =>
    el("div", { class: "tabs", role: "tablist" }, items.map((it) =>
      el("button", {
        type: "button", class: "tab", role: "tab", "aria-selected": String(it.id === current),
        on: { click: () => onPick(it.id) },
      }, labelOf(it))));

  const button = (label, href, primary) =>
    el("a", Object.assign({ class: "btn" + (primary ? " primary" : ""), href }, /^https?:/.test(href) ? { target: "_blank", rel: "noopener" } : {}), label);

  const step = (title, ...body) => el("li", { class: "step" }, el("div", {}, el("h3", {}, title), ...body));
  const p = (...parts) => el("p", {}, ...parts.map((x) => (typeof x === "string" ? x : x)));
  const c = (t) => el("code", {}, t);

  // ---- the steps for the current choice
  function steps() {
    const stack = STACKS.find((s) => s.id === state.stack);
    const use = state.use;
    const project = stack.js && ["terminal", "vscode", "prettier", "eslint", "claude"].includes(use);
    const pm = PMS.find((x) => x.id === state.pm);
    const run = project ? pm.run : "curator";
    const dir = stack.dir;
    const out = [];

    // 1. install
    if (use === "github") {
      // CI downloads the release binary itself.
    } else if (project) {
      const extra = use === "prettier" ? " prettier-plugin-curator" : use === "eslint" ? " eslint-plugin-curator" : "";
      out.push(step("Add Curator to your project",
        p(use === "vscode"
          ? "Prebuilt for macOS, Linux and Windows. The extension finds it in node_modules, so the whole team uses the same version."
          : "Prebuilt for macOS, Linux and Windows. Nothing to compile."),
        tabs(PMS, state.pm, (id) => set({ pm: id }), (x) => x.id),
        code(`${pm.add} codecurator${extra}`)));
    } else {
      const m = MACHINE.find((x) => x.id === state.machine);
      out.push(step("Install the curator command",
        p(stack.js
          ? "Editors and agents find it on your PATH, so install it once for your machine."
          : "One small binary, checked against the release's checksums and put on your PATH. No Node needed."),
        tabs(MACHINE, state.machine, (id) => set({ machine: id })),
        code(m.code, { file: m.shell })));
    }

    // 2. connect
    if (use === "terminal") {
      out.push(step("Set it up (optional)",
        p("Writes ", c("curator.config.json"), " with your stack. By default Curator only touches files changed on your branch."),
        code(`${run} init`)));
    } else if (use === "vscode") {
      out.push(step("Add the VS Code extension",
        el("div", { class: "buttons" },
          button("Install in VS Code", "vscode:extension/codecurator.curator", true),
          button("Marketplace page", "https://marketplace.visualstudio.com/items?itemName=codecurator.curator")),
        p("Curate on save (optional), in ", c("settings.json"), ":"),
        code('"editor.codeActionsOnSave": { "source.fixAll.curator": "explicit" }', { prompt: false })));
    } else if (use === "cursor") {
      out.push(step("Add the extension to Cursor",
        p("Download it, then in Cursor run ", c("Extensions: Install from VSIX…"), " from the command palette (⇧⌘P / Ctrl+Shift+P)."),
        el("div", { class: "buttons" }, button("Download curator-vscode.vsix", `${release()}/curator-vscode.vsix`, true))));
      out.push(step("Curate every file the agent edits",
        p("Adds the after-edit hook and writes Curator's layout into Cursor's rules."),
        code("curator hooks install --cursor\ncurator rules export --target cursor")));
    } else if (use === "jetbrains") {
      out.push(step("Add the plugin",
        p("In your IDE: ", c("Settings → Plugins → Marketplace"), ", search for ", c("Curator"),
          " and install. Works in IntelliJ IDEA, WebStorm, Android Studio, PyCharm, GoLand and every other JetBrains IDE."),
        el("div", { class: "buttons" },
          button("JetBrains Marketplace", "https://plugins.jetbrains.com/plugin/37480", true),
          button(`Download curator-jetbrains-${VERSION.slice(1)}.zip`, `${release()}/curator-jetbrains-${VERSION.slice(1)}.zip`))));
    } else if (use === "claude") {
      out.push(step("Add the plugin in Claude Code",
        p("Type these in Claude Code. Every file Claude edits is curated, and Claude gets outline, map, context and why tools."),
        code("/plugin marketplace add prasannakumarjl/codecurator\n/plugin install curator@codecurator", { prompt: false })));
      out.push(step("Teach Claude the layout (optional)",
        p("Writes the layout into ", c("CLAUDE.md"), " inside a managed block; the rest of the file is kept."),
        code(`${run} rules export --target claude`)));
    } else if (use === "prettier") {
      out.push(step("Turn on the plugin",
        p("Format-on-save now curates too. Prettier stays your formatter."),
        code('{ "plugins": ["prettier-plugin-curator"] }', { file: ".prettierrc", prompt: false })));
    } else if (use === "eslint") {
      out.push(step("Add the recommended config",
        p("Files Curator would change are reported, and ", c("eslint --fix"), " curates them."),
        code("import curator from 'eslint-plugin-curator';\n\nexport default [\n  // …your config\n  curator.configs.recommended,\n];",
          { file: "eslint.config.js", prompt: false })));
    } else if (use === "github") {
      out.push(step("Add the workflow",
        p("Pull requests get an annotation on every file Curator would change. The action downloads the release binary; nothing to install."),
        code(`name: curator
on: pull_request
jobs:
  curator:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0   # compare against the base branch
      - uses: ${REPO}@${VERSION}
        with:
          command: check   # or: report`, { file: ".github/workflows/curator.yml", prompt: false })));
    }

    // 3. try it
    if (use !== "github") {
      const where = dir === "." ? "" : ` ${dir}`;
      const tip = use === "vscode" || use === "cursor"
        ? p("Or in the editor: ", c("Curator: Organise and Clean This File"), ".")
        : use === "jetbrains" ? p("Or in the IDE: ", c("Code → Curate File"), ".") : null;
      out.push(step("See it work",
        p("Check first: it shows what would change and writes nothing. Then curate."),
        code(`${run} check --all${where}   # what would change\n${run}${dir === "." ? " ." : where}   # organise and clean`),
        tip));
    }
    return out;
  }

  // ---- render
  const root = document.getElementById("install");
  if (!root) return;
  const stackChips = root.querySelector('[data-group="stack"]');
  const useChips = root.querySelector('[data-group="use"]');
  const list = root.querySelector(".steps");

  function chips(box, items, key) {
    box.replaceChildren(...items.map((it) =>
      el("button", {
        type: "button", class: "chip", "aria-pressed": String(state[key] === it.id),
        on: { click: () => set({ [key]: it.id }) },
      }, it.label)));
  }

  function set(change) {
    Object.assign(state, change);
    const stack = STACKS.find((s) => s.id === state.stack);
    if (!stack.js && USES.find((u) => u.id === state.use).js) state.use = "terminal";
    render();
    const q = new URLSearchParams(location.search);
    q.set("stack", state.stack);
    q.set("use", state.use);
    history.replaceState(null, "", `?${q}#install`);
  }

  function render() {
    const stack = STACKS.find((s) => s.id === state.stack);
    chips(stackChips, STACKS, "stack");
    chips(useChips, USES.filter((u) => !u.js || stack.js), "use");
    list.replaceChildren(...steps());
  }

  // Language links lower on the page set the stack without a reload.
  document.querySelectorAll('a[href^="?stack="]').forEach((a) => a.addEventListener("click", (e) => {
    e.preventDefault();
    set({ stack: new URLSearchParams(a.getAttribute("href").split("#")[0]).get("stack") });
    root.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }));

  render();
  showVersion();

  // ---- the newest release (prereleases included, as install.sh does)
  function showVersion() {
    document.querySelectorAll("[data-version]").forEach((n) => { n.textContent = VERSION; });
    document.querySelectorAll("[data-version-link]").forEach((a) => { a.href = `https://github.com/${REPO}/releases/tag/${VERSION}`; });
  }
  fetch(`https://api.github.com/repos/${REPO}/releases?per_page=1`, { headers: { Accept: "application/vnd.github+json" } })
    .then((r) => (r.ok ? r.json() : []))
    .then((list) => {
      const tag = list[0] && list[0].tag_name;
      if (/^v\d+\.\d+\.\d+$/.test(tag || "") && tag !== VERSION) {
        VERSION = tag;
        render();
        showVersion();
      }
    })
    .catch(() => { /* offline or rate-limited: keep the built-in version */ });
})();
