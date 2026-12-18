# Shared presets and community packs

## Presets: one configuration for many projects

```jsonc
// curator.config.json
{
  "preset": ["@acme/curator-config", "./config/curator.base.json"],
  "clean": { "level": "safe" }          // the project's own settings go over the presets
}
```

A preset is a whole configuration: a path (`./…`, `../…`, absolute) or an installed npm package. In a
package Curator reads, in order, `curator.config.json`, `.curatorrc.json`, `.curatorrc`, `curator-preset.json`,
the `"curator"` key of `package.json`, or a `.json` `main`.

- Presets merge in the order listed; the file naming them merges last and wins.
- Objects merge key by key; other values are replaced. `ignore` and `overrides` lists are joined (preset
  entries first), with globs relative to the project's configuration file.
- A preset may name presets and packs of its own (paths relative to the preset's file). A preset that
  names itself, directly or not, is an error.
- Built-in names (`react`, `react-native`, `expo`, `next`, `remix`, `react-redux`, `redux-toolkit`,
  `zustand`, `react-query`, `jest`, `vitest`, `storybook`, `vue`, `svelte`, `angular`, `flutter`, `swiftui`,
  `compose`) are accepted and change nothing: Curator detects these stacks from the code.

Publishing one: an npm package (e.g. `@acme/curator-config`) whose `package.json` has a `"curator"` key or
which ships a `curator.config.json`.

## Packs: what a library's hooks are

```jsonc
// curator.config.json
{ "packs": ["curator-pack-mobx", "./tools/curator-pack.json"] }
```

```jsonc
// curator-pack.json
{
  "name": "tanstack-router",
  "description": "TanStack Router: route state and loader data",
  "sections": {
    "routing": ["useSearch", "useMatchRoute"],        // or { "hooks": [...] }
    "data": ["useLoaderData"]
  },
  "lazyCallbacks": [],                                  // hooks whose function arguments run later
  "aliasPatterns": []                                   // import specifiers that are project aliases
}
```

Sections: `props`, `routing`, `store`, `data`, `state`, `derived`, `effects`, `handlers`, `render`. A pack's
lists are **added** to the configuration's (each name once): a project that lists its own hooks keeps the
pack's, and pack alias patterns are added to the defaults (`^@/`, `^~/`, …). Unknown keys or sections are
errors.

A pack is a path or an installed package holding `curator-pack.json` (or a `"curatorPack"` key in
`package.json`). Examples in this repository: [`packs/`](../packs) (MobX, Valtio, XState, TanStack Router);
the built-in tables already know React, React Native, Redux, Zustand, Jotai, react-query, react-hook-form,
i18n and theming hooks.
