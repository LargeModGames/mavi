# Contributing to mavi

Thanks for your interest in mavi! You do not need to write code to help: bug reports, docs and testing on your setup all count.

- [Ways to help](#ways-to-help)
- [Report a bug](#report-a-bug)
- [Set up](#set-up)
- [Where things live](#where-things-live)
- [Before you open a PR](#before-you-open-a-pr)
- [Presets and other visualizers](#presets-and-other-visualizers)
- [After you open a PR](#after-you-open-a-pr)
- [Using AI Tools](#using-ai-tools)
- [Questions](#questions)

## Ways to help

- **Report a bug** or ask for a feature in the [issues](https://github.com/LargeModGames/mavi/issues).
- **Test on your setup.** Try mavi on your OS, GPU, terminal and audio device and tell us what breaks.
- **Write code.** Open an issue first for a new feature or a large refactor.

## Report a bug

Tell us the mavi version (`mavi --version`), your OS, your terminal, your GPU and the audio device or player you listen with.

When a preset renders wrong, name the preset. Engine bugs (a preset that renders differently from MilkDrop) belong in [tidewarp](https://github.com/LargeModGames/tidewarp/issues). Attach the `.milk` file only when you may share it: most preset packs have no licence.

## Set up

1. Install Rust with [rustup](https://rustup.rs). The minimum version is the `rust-version` in `Cargo.toml`.
2. Fork the repo, clone your fork, and make a branch from `main`.

## Where things live

| Path | What it is |
|---|---|
| `crates/mavi/` | The terminal app: audio capture, terminal output, keys |
| [tidewarp](https://github.com/LargeModGames/tidewarp) | The visualizer engine mavi uses |
| `.github/workflows/` | CI |

## Before you open a PR

Run the local gate. CI runs the same three commands:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Also run any cargo command after you edit a `Cargo.toml`, so `Cargo.lock` updates. CI builds with `--locked` and fails on a stale lock.

CI then runs clippy and the tests on Linux, Windows and macOS, and checks that the minimum Rust version still builds ([`ci.yml`](.github/workflows/ci.yml)).

A `v*` tag that names the workspace version builds the archives and publishes the GitHub release. Then it updates the AUR and winget packages and publishes mavi to crates.io ([`release.yml`](.github/workflows/release.yml), [`packages.yml`](.github/workflows/packages.yml)). A tag with `-` stays a draft.

Add or update tests when you change behavior, and add a line under `Unreleased` in [`CHANGELOG.md`](CHANGELOG.md) for a change users notice.

## Presets and other visualizers

- Never commit a third-party preset, texture or preset pack, also not as a test fixture: most preset packs have no licence.
- Do not copy code from other visualizers (cava, projectM, butterchurn, lactea, MilkDrop 3 and others).

## After you open a PR

- **Title:** `type(scope): subject`, with a type in use here (`feat`, `fix`, `perf`, `refactor`, `docs`, `chore`, `ci`, `test`), for example `fix(audio): reopen the device after it disappears`.
- **Description:** what changed and why, and the commands you ran under Testing.
- **`Fixes #N`:** only when the PR fixes the whole issue, because the issue closes on merge. For part of an issue, write `Part of #N`.
- A maintainer reviews and squash-merges the PR.

### Using AI Tools

AI tools are welcome. How you wrote the code matters less than whether you checked it. You are the author of your PR, whatever wrote the first draft:

- Read your whole diff before you open the PR, and be ready to explain any line of it.
- Run the checks yourself and paste their output under Testing. Do not claim a check you did not run.
- Change only what the issue is about. No unrelated rewrites or deletions.
- Write the description yourself: what changed and why. A copy of the issue text or generic filler tells a reviewer nothing.

PRs that ignore the issue, delete unrelated content, or claim checks that were never run are closed without a detailed review.

## Questions

Ask in [Discussions](https://github.com/LargeModGames/mavi/discussions), or open an [issue](https://github.com/LargeModGames/mavi/issues) for a bug. We are happy to help.
