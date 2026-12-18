# Curator for JetBrains IDEs

IntelliJ IDEA, WebStorm, Android Studio and other IDEs on platform 2024.3 (build 243) or later.

- **Code | Curate File** (also in the editor's right-click menu): runs Curator on the open file and applies
  the result as one undo step. Warnings and errors Curator reports appear as a notification.
- **Curate on save** (off by default): Settings | Tools | Curator. The change is applied just before the
  file is written, like "strip trailing spaces on save".
- Settings: path to the `curator` binary (empty: the project's `node_modules/.bin/curator`, else `curator`
  on the PATH), passes (`all`, `organise`, `clean`).

Files: `.js .jsx .mjs .cjs .ts .tsx .mts .cts .vue .svelte .dart .swift .kt .py .java .go` (not `.d.ts`). The plugin pipes
the document through `curator [passes] --stdin-filepath <file> --json`, like the Prettier and ESLint plugins,
so the project's `curator.config.json` applies.

## Build and test

Needs JDK 17 and Gradle 8.13+ (no wrapper is checked in yet):

```sh
cargo build --release     # at the repository root: the tests run the real binary
cd packages/jetbrains
gradle test               # headless IDE: Curate File, curate on save, unsupported files
gradle buildPlugin        # → build/distributions/curator-jetbrains-0.0.1.zip (27 KB)
gradle runIde             # a sandbox IDE with the plugin
gradle verifyPlugin       # Plugin Verifier: IC 2024.3.5 and IntelliJ IDEA 2026.3.2
gradle verifyPlugin -PverifyIdes=/path/to/android-studio   # plus an unpacked IDE (e.g. the Linux .tar.gz)
```

Install the zip with Settings | Plugins | ⚙ | Install Plugin from Disk.

**Status:** builds against IntelliJ IDEA Community 2024.3.5 (Kotlin stdlib not bundled; the IDE ships it)
and passes `verifyPluginStructure`. Its tests run a headless 2024.3 IDE against the real binary and walk through
what a user does: Curate File on a fixture of every language (React, Angular, Vue, Svelte, Flutter, SwiftUI,
Compose, Kotlin, Python, Java, Go) giving the expected output, a second run reporting "already curated",
clean + organise then one undo, curate on save only when enabled, the settings page, a missing binary (one
error; on save, at most one warning), and the action hidden for other files.

The Plugin Verifier finds it **Compatible**, with no deprecated, experimental or internal API use, on
IntelliJ IDEA Community 2024.3.5 (243), IntelliJ IDEA 2026.3.2 (263) and Android Studio 2026.2.3 Rabbit (262).
Tried by hand in a `runIde` sandbox (2024.3.5): Curate File on React, Angular, Compose, SwiftUI and Go
files gave the expected output. Not yet run inside Android Studio itself.
