## Notes for this project

- **Scope.** Tiro is for writing by voice and nothing else. Meeting recording, transcribing audio or video files, and an assistant that answers what you dictate are out of scope and will be declined.
- **Performance comes first.** The least code, the smallest build and the least memory that does the job: std before a crate, one crate before two, no feature flag that is not used.
- **Toolchain.** Rust is pinned in `rust-toolchain.toml`; build with that version and only into `target/`.
- **NSH.** The `nsh-*` crates are pinned to one exact version with `default-features = false`, and their API stays inside `crates/tiro`.
- **Windows.** Every child process (`tiro-engine`, `llama-server`) is spawned with `CREATE_NO_WINDOW`, or a console flashes.
- **Architecture.** Read `docs/superpowers/specs/2026-11-26-tiro-design.md` before changing it, and [docs/development.md](docs/development.md) for building, testing and the layout of the code.
- **Changelog in Spanish.** Tiro shows what changed in each version in English or Spanish. A `feat`, `fix` or `perf` PR ends with the folded block of the template, `<details><summary>Changelog (es)</summary>`, holding the change in one Spanish sentence; reviewers read the English above it. When the version is published, `release-notes-es.yml` adds those sentences to its release notes.
- **Both platforms.** A pull request that touches the code is built and packed for Windows and macOS by the `Build` workflow.
- **Licence.** Tiro is AGPL-3.0-only with the additional terms in [NOTICE.md](NOTICE.md). By opening a pull request you accept the [contributor agreement](CLA.md).
