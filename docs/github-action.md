# GitHub Action

```yaml
# .github/workflows/curator.yml
name: curator
on: pull_request
jobs:
  curator:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0          # --changed compares against the base branch
      - uses: codecurator-dev/curator@v0   # or a local copy: ./path/to/curator
        with:
          command: check          # or: report
          # paths: src app
          # changed-only: "false"
          # args: --level report
          # curator-path: ./bin/curator
```

`check` runs `curator check --format github`: each file Curator would change becomes an error annotation
with the start of the diff, and each warning an annotation at the line its message names (lines refer to the
curated text). On pull requests only changed files are checked unless `changed-only: "false"`. The step fails
when a file would change or a warning remains, like `curator check` locally.

Without `curator-path` and with no `curator` on `PATH`, the action builds the CLI from its own source with
`cargo install` (about a minute on a GitHub runner; cache `~/.cargo` to speed it up).

The same annotations work in any workflow: `curator check --format github`.
