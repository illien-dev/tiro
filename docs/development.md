# Building Tiro

How to build, test and package Tiro from its source, and what each part of the repository does.

## Build

You need Rust 1.99.0 (pinned in `rust-toolchain.toml`). The Windows installer also needs Inno Setup 6.

```powershell
tools\fetch-runtimes.ps1      # transcribe.cpp and llama.cpp, pinned by SHA-256
cargo test --workspace         # the client's test needs first: cargo build -p tiro-engine --features testing
tools\package.ps1              # target\package\Tiro-<version>-setup.exe and the zip
sh tools/package.sh            # on a Mac: target/package/Tiro-<version>-macos.dmg and the zip
```

The engine has tests of its own:

```powershell
cargo test -p tiro-engine --features testing
```

On macOS, `tools/fetch-runtimes.sh` and `tools/package.sh` make `Tiro.app`. GitHub builds and packs it on its macOS runners.

## Structure

- `crates/tiro-engine`: the process that listens to the microphone, transcribes with transcribe.cpp and cleans up with `llama-server`. It talks to the app over stdin and stdout, one JSON object per line, and closes itself after a few minutes without use to free the memory of the models.
- `crates/tiro`: the app, written in Rust with [NSH](https://nsh.dev). It runs the tray, the shortcut, the floating indicator, the review, the dashboard, the history (`history.jsonl`) and the settings (`settings.json`).
- `docs/superpowers/specs` and `docs/superpowers/plans`: the design and the plans.
- `docs/reports`: the model tests the choices rest on.

## Driving the app from outside

`tiro --toggle`, `tiro --cancel`, `tiro --paste-last` and `tiro --edit` drive the running app from a pedal, a mouse button or a script.
