# One layout for every file

Inside components and hooks: props → routing & context → store → server data → state & refs → derived
values → effects → handlers → `render*` functions → `return`. Imports grouped: react / react-native →
packages → aliases → relative → styles → assets.

Unused imports, variables and empty effects are removed. When Curator isn't sure a change is safe, it leaves
the code as it is and says why.

```sh
curator               # files changed on this branch
curator check         # what would change, without writing
```
