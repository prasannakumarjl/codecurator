# eslint-plugin-curator

Reports files that Curator would organise or clean, and fixes them with `eslint --fix`. Needs the `curator`
binary (on `PATH`, `CURATOR_BIN`, or the `curatorPath` option).

```js
// eslint.config.js
import curator from 'eslint-plugin-curator';

export default [
  curator.configs.recommended,
  // or: { plugins: { curator }, rules: { 'curator/curated': ['warn', { passes: 'clean', findings: false }] } }
];
```

Options of `curator/curated`:

| option | default | |
|---|---|---|
| `passes` | `"all"` | `"organise"` or `"clean"` to run only one part |
| `findings` | `true` | also report Curator's warnings (unused props, lint suppressions, large files, …) |
| `curatorPath` | `curator` | path to the binary |

Curator's own config (`curator.config.json`) decides the rules and levels, as for the CLI.
