# prettier-plugin-curator

Runs [Curator](../../README.md) (clean, then organise) on JS / TS files before Prettier formats them, so
format-on-save also puts code in the standard order.

```json
// .prettierrc
{ "plugins": ["prettier-plugin-curator"] }
```

Needs the `curator` binary: the `curatorPath` option, the `CURATOR_BIN` variable, or `curator` on `PATH`.
Without it, files are formatted as usual and a warning is printed once.

| Option | Default | |
| --- | --- | --- |
| `curatorPath` | — | path to `curator` |
| `curatorPasses` | `all` | `all` (clean + organise), `organise`, `clean`, `off` |

Wraps the `babel`, `babel-ts` and `typescript` parsers. Curator reads `curator.config.json` next to the
file as usual; files it ignores are only formatted. Tests: `cargo build && npm test`.
