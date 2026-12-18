# Curator brand

Dark theme only: every page, image and icon is designed on a dark background. There are no light variants.

## Logo

| File | Use |
|---|---|
| [`brand/logo-dark.svg`](../../brand/logo-dark.svg) | Symbol + wordmark, transparent, for dark backgrounds (primary) |
| [`brand/banner.svg`](../../brand/banner.svg) | Logo on its own dark panel: README, places whose background you don't control |
| [`brand/symbol-dark.svg`](../../brand/symbol-dark.svg) | Symbol only, transparent, for dark backgrounds |
| [`brand/icon-dark.svg`](../../brand/icon-dark.svg) | App icon: symbol on a Deep Ink rounded square (VS Code, JetBrains, app stores) |
| [`brand/favicon.svg`](../../brand/favicon.svg), `favicon.ico` | Favicon, with heavier lines so they stay apart at 16 px |
| [`brand/wordmark-dark.svg`](../../brand/wordmark-dark.svg) | Wordmark only |
| [`brand/logo-mono.svg`](../../brand/logo-mono.svg), `symbol-mono.svg` | One colour (`currentColor`): documentation and print |
| `brand/png/` | `icon-dark-{16…512}.png`, `social-card.png` (1280×640, link previews) |

The symbol is a geometric C with three lines of organised code: violet, cyan and amber. The wordmark is
lowercase `curator` in Inter ExtraBold, converted to outlines (no font needed). Keep clear space around the logo
of at least the height of one line, don't recolour the lines, and don't put the logo on a light background.

## Colour

| Name | Hex | Role |
|---|---|---|
| Black | `#05070D` | Site and playground background |
| Deep Ink | `#0B1220` | Icons, panels, the logo's own background |
| Canvas | `#F8FAFC` | Text, the C |
| Violet | `#8B5CF6` | Primary brand, main buttons |
| Cyan | `#22D3EE` | Secondary, supporting headline |
| Amber | `#F59E0B` | Accent |
| Slate | `#94A3B8` | Body text on dark |

## Type

Inter: wordmark ExtraBold, headlines Bold / ExtraBold, body Regular. JetBrains Mono for code and commands.
Inter is bundled with the site (`site/fonts/`, SIL Open Font Licence).

## Words

- Name: **curator** (lowercase in the logo, "Curator" in sentences). Command `curator`, npm `codecurator`.
- Tagline: **No more chaos.**
- Supporting headline: **A codebase humans and AI can navigate.**
- Signature: **Organise. Clean. Curate.**
- Closing line: **One predictable structure. For developers and AI agents.**

Official description:

> Curator is a fast, safe codebase organiser that brings consistency and clarity to your projects. It
> standardises source-file structure, removes unused code, and keeps notes and TODOs connected to your code.
> Built for developers and AI coding agents, Curator provides predictable code organisation, project context
> and tools that make every codebase easier to navigate and understand.

Claim only what Curator does today (the README and DESIGN are the source); no invented numbers, users or quotes.

Launch posts: [launch.md](launch.md). Landing page: [`site/`](../../site), deployed with GitHub Pages
(`.github/workflows/pages.yml`).
