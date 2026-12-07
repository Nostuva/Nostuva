# Contributing to Nostuva

Thank you for looking. Nostuva is source-available under [FSL-1.1-ALv2](LICENSE), maintained by one developer, Yoltic Cruz Tello.

## How this repository is published

Nostuva is developed in a private repository. This GitHub repository gets one snapshot commit for each release, tagged with that release's version, holding the app's source and what is needed to build it. The work between two releases is not published, so `main` moves only when a release comes out.

## Reporting a bug

- Email [contact@nostuva.com](mailto:contact@nostuva.com). This works for everyone, with or without a GitHub account.
- Or open an issue on [GitHub](https://github.com/Nostuva/Nostuva/issues).

Include the app version (Settings → About), your platform and what you expected to happen. Settings → About → Save diagnostics writes a zip of recent logs; review it before you attach it, because crash dumps can contain private data.

Please report security problems by email, not in a public issue.

## Contributing a change

Changes are taken as patches, not merged on GitHub:

1. Open a pull request against `main`. If you plan a large change, open an issue first so the design can be agreed before you invest time.
2. The maintainer reviews it on GitHub.
3. An accepted change is applied to the development repository, where the full test suite runs, and ships in the next release's snapshot. The pull request is then closed with a link to that release.
4. You are credited in that release's notes.

Before a change can be applied, its author must sign a contributor licence agreement (CLA). The agreement lets the maintainer license your contribution under FSL-1.1-ALv2 today, under the Apache License 2.0 when each release converts, and under other terms in the future. The agreement text and the way to sign it are still being finalised; until they are published here, pull requests can be opened and reviewed but not applied.

Changes to the build and packaging scripts get extra scrutiny and may be declined for security reasons.

## Working on the code

Read [README.md](README.md) to build the app, then [AGENTS.md](AGENTS.md) for the rules the codebase follows and [docs/agents/architecture.md](docs/agents/architecture.md) for how it fits together.

- Use Bun, never npm or pnpm.
- Rust owns all functionality, including the database. New features go behind Rust commands in `src-tauri/src/`, registered in `generate_handler!` in `src-tauri/src/lib.rs`.
- Frontend: Svelte 5 runes, `function foo()` over arrow constants, named exports only, Tailwind classes first.
- Comment only what the code cannot say.
- Before opening a pull request, run:

  ```bash
  bun run check
  bun run lint
  (cd src-tauri && cargo test <your module>)   # when you changed Rust
  ```

- Use `bun run format` to apply Prettier to `src/`.

## What is not open to contribution

The Nostuva name, the lotus mark and the painted scenes are reserved (see [NOTICE](NOTICE)). Changes that fix bugs in how they are shown are welcome; new artwork under those names is not accepted.
