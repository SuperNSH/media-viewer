# AGENTS.md

Hard rules for humans and coding agents in this repo.

- Never build, test, or run Docker, emulators or simulators on a developer's machine. GitHub Actions compiles and tests everything. Commit, push to `master`, and read the results with `gh run`.
- Load the `code-comments` skill before writing, editing, or reviewing code.
- Commit small changes, each with a short conventional message and no attribution lines.
- Docs read like a competent human wrote them: direct, concrete, no marketing filler.
- Dead code is deleted. No speculative abstractions.
- Keep the Rust and TypeScript versions' semantics the same. A behavior change lands in both, with a test in both.
- A show call resolves exactly once: a viewer result or a coded failure. It never hangs.
- One show at a time; a second call is refused with `ERR_MEDIA_VIEWER_IN_PROGRESS`.
- The allow list in `src/viewer.rs` and `tsx/viewer.ts` is a security rule. Change it only with a maintainer's agreement, and never add a type the system would run as a program.
- Error codes are stable and identical in Rust and TypeScript.
- No device or emulator has run the platform bridges. Docs say so instead of claiming runtime behavior.
- The main branch is `master`.

## Releasing

Add a `## [X.Y.Z] - YYYY-MM-DD` entry at the top of `CHANGELOG.md` and push to `master`. The Changelog Release workflow bumps the versions, tags `vX.Y.Z`, creates the GitHub release with that entry as its notes and publishes to crates.io. Do not bump versions or push tags by hand. A crates.io version cannot be replaced, so CI must be green before the entry lands. While `CHANGELOG.md` has only `## [Unreleased]`, the workflow exits without publishing. To finish a release that stopped halfway: `gh workflow run changelog-release.yml`, or `gh workflow run publish.yml -f tag=vX.Y.Z` for an older tag.
