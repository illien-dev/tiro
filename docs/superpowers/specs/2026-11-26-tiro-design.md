# Tiro: local dictation for the desktop (design)

Date: 2026-11-26. Status: approved in conversation (the owner delegated the remaining calls).

## Intent

A public, free, local alternative to Wispr Flow. A global shortcut opens a small floating
widget; the user speaks; text appears live; on stop a final pass and an optional polish run,
a floating modal shows the result and the user inserts it into the app they were in, copies it
or discards it. Every dictation is kept in a history, discarded ones too.

Why: speaking instead of typing, for anyone, with no cloud and no cost. Later the owner may
sell a cloud tier (remote models) to people whose machine is too small; the local app stays
public.

## Goals

- Windows 10 1809+/11 (x86_64) and macOS 14+ on Apple Silicon, from the first version.
- CPU first: every model must feel immediate on a mid-range laptop CPU. A GPU (Vulkan on a
  discrete card on Windows, Metal on Apple Silicon) is used when present.
- The least code, build size and memory for each feature (performance is the first rule of
  the repo, see `CLAUDE.md`).
- A configuration dashboard: what is set up, which models, the microphone and its level, a
  sandbox to try the voice mode as the shortcut will run it, and the switches (polish,
  formatting, live text, launch at login).
- The floating widget: bars that follow the microphone in real time and rest at their base
  height in silence (no scrolling history of levels), optional live text of at most 2-3 lines.
- A confirmation modal after each dictation: Insert, Copy, Discard. All kept in history.
- Launch at login offered at install (Windows installer task, on by default) and at first run
  (both systems), with the warning that without it the app must be opened before each use.

## Non-goals (v1)

- Linux, Intel Macs.
- Cloud models (the engine traits keep the seam: `Streamer`, `Transcriber`, `Polisher`).
- Push-to-talk hold mode: NSH's global shortcut reports a press, not a release. v1 is toggle
  (press to start, press to stop). Hold mode needs a keyboard hook per OS, later.
- Auto-update, code signing (macOS notarization needs the owner's Apple Developer account).

## Anti-goals

- A heavy app: Electron/web views, a resident multi-GB process when idle, a JS VM.
- A polish that answers, translates or rewrites what was said. The guard stays.
- Losing a dictation: cancelling never deletes it.

## Approaches considered

UI framework: NSH (chosen by the owner) vs Tauri vs egui. NSH: native views, ~14 MB, and it
already has overlay windows (`kind: overlay`, transparent, click-through, above the
taskbar), popups, a tray, global shortcuts and launch at login. Pre-1.0: kept to the `tiro`
app crate so a breaking change touches one crate.

Polish runtime: `llama-server` child process (chosen) vs llama.cpp linked in. The child
reuses tested code (`argoz-voice/src/llama.rs`), isolates crashes and frees ~3 GB when it
exits after the keep-warm time.

Engine placement: a separate worker process (chosen, as in Argoz) vs threads in the UI
process. The worker holds ~1.5 GB of speech models; it exits when idle, so the resident app is
only the UI. A crash in native model code never takes the UI down.

Licence: AGPL-3.0-only + a CLA (chosen) vs PolyForm Noncommercial. AGPL keeps every
distributed or hosted fork public and attributed; the CLA keeps the owner able to license
the cloud tier differently. No open source licence can forbid private modification or sale;
that trade-off was explained to the owner.

## Architecture

```
tiro (NSH app, resident, small)            tiro-engine (worker, on demand)
 ├ tray, global shortcut, windows    stdin  ├ microphone (cpal)
 ├ settings (TOML), history (SQLite) ─────► ├ live: Nemotron 3.5 streaming 0.6B (transcribe.cpp)
 ├ overlay: bars + live lines        ◄───── ├ final: Parakeet TDT 0.6B v3 (transcribe.cpp)
 └ insert: focus + clipboard + paste stdout └ polish: llama-server + Gemma 4 E4B (+MTP)
                                              └ model downloads (SHA-256, resumable)
```

Crates:

- `crates/tiro-engine`: the dictation worker, ported from `claude-harness/crates/argoz-voice`
  (audio, capture, transcribe FFI, pipeline, improve, polish, llama, install, manifest,
  wire, worker). `argoz-proto` types are copied in (`types.rs`). The project glossary
  (`git ls-files`) is dropped. Adds band levels (below). Binary `tiro-engine`.
- `crates/tiro`: the NSH app (Rust template, no TSX): engine client, settings, history,
  windows, insertion. Binary `tiro`.

Bars: the worker computes, per 20 ms of audio, the energy of 7 log-spaced bands (100 Hz-4 kHz)
with `realfft`, sends them as `levels` events (~50/s, a few bytes each). The overlay maps each
band to a bar height with a fast attack and a fast release toward the base height, gated by
the voice activity so background noise rests at base.

Insertion: at start the app records the foreground window (Windows `GetForegroundWindow`,
macOS frontmost `NSRunningApplication`). Insert closes the modal, restores that window,
puts the text on the clipboard, sends Ctrl+V / Cmd+V (`enigo`), and restores the previous
clipboard after a short delay. macOS needs the Accessibility permission; without it the text
is copied and the user is told.

History: SQLite (`rusqlite`, bundled), table `dictations(id, started_at, duration_ms, raw,
final, polished, inserted, cancelled, language)`. Text only in v1; audio retention later.

Settings: `settings.toml` in the OS config dir: shortcut, polish (off / clean / clean +
format), live text on/off, microphone device, threads, keep-warm minutes, launch at login.

Default shortcut: `Ctrl+Alt+Space` (Windows), `Ctrl+Option+Cmd+Space` (macOS). While a
dictation runs, `Esc` is registered globally to cancel and released after.

Models (v1 ships the ones Argoz benchmarked): Nemotron 3.5 ASR Streaming 0.6B Q8_0 (live),
Parakeet TDT 0.6B v3 Q8_0 (final), Gemma 4 E4B-it Q4_K_M + MTP head (polish). Downloaded on
first use from Hugging Face, verified by SHA-256. A `tiro-engine bench` mode measures WER,
latency and memory of candidates on the owner's recordings (later work: Moonshine Streaming,
Whisper large-v3-turbo, Qwen3-ASR, Granite Speech 5.0, Canary 1B Flash; Gemma 4 E2B,
Qwen3.5-4B), each licence checked first.

Runtimes, pinned by SHA-256 and fetched by `tools/fetch-runtimes`: transcribe.cpp 0.4.0
native (Windows cpu+vulkan; macOS arm64 metal) and llama.cpp b11669 (Windows CPU and Vulkan;
macOS arm64). Placed next to the binaries in `runtime/`.

Packaging: `nsh package`; on Windows the generated Inno Setup script is patched by
`tools/package` to add a "Start Tiro when I sign in" task (checked) that writes the same
`Run` value NSH's `set_launch_at_login` writes.

## Left to the builder

Exact visuals (sizes, colours, animation constants), the dashboard's layout, error copy,
CI matrix details.

## Changes made while building v1 (2026-11-26)

- **NSH built-ins instead of extra crates:** NSH 0.7.1 already has overlay windows, popups,
  the tray, global shortcuts and launch at login, so `global-hotkey`, `tray-icon` and a
  hand-made Win32 window were not needed. The overlay needs the `windows.overlay` capability
  (`nsh.json`, and `Root::capabilities_json` in `main.rs` for `cargo run`).
- **Own executable:** `tools/package.ps1` ships the 9 MB `tiro.exe` that `cargo build` makes.
  The 30 MB runner `nsh package` makes carries QuickJS and modules Tiro never uses.
- **History and settings as JSON**, not SQLite/TOML: `history.jsonl` (appended, rewritten on
  edit) and `settings.json`. A few thousand dictations fit in memory, and serde_json was
  already a dependency.
- **Review keys are global** while the review shows (`Ctrl/Cmd+Enter` insert, `Esc`
  discard): the review window floats without taking the keyboard from the target app, so
  the paste lands where the owner was typing.
- **Alt is masked when the shortcut fires:** releasing Alt after Ctrl+Alt sends the app in
  front (Notepad, browsers) to its menu bar and the paste is lost. Releasing and pressing
  Ctrl again while Alt is down cancels that (measured with UI Automation on Notepad); neutral
  keys (vkE8, Shift, F24) do not. Default stays `Ctrl+Alt+Space` (the owner's Argoz uses
  `Ctrl+Shift+Space`).
- **Escape ends the dictation** (its text goes on to the review or the insertion) and
  discards during the review; the overlay has a stop button (it takes clicks, never the
  focus) whose tooltip names the keys (Esc and the shortcut set). A setting turns the review off to insert at once.
- **Insert waits for the target:** the review closing lets the system activate another
  window; the paste goes only after the target is back in front, else the text is copied.
  The review shows where the text will go.
- **The first dictation waits for the polisher:** a stop while `llama-server` is still
  starting waits for it (at most its 30 s start limit) instead of skipping the polish.
- **Polish prompt generalised** from "a message to a coding agent" to "text for any app";
  `format: false` asks for prose without lists.
- **Toggle only** in v1 (hold-to-talk needs a keyboard hook per OS).
- **Models:** v1 ships the ones Argoz benchmarked; the comparison of candidates is later
  work and needs the owner's own recordings (no Spanish voice is installed for synthetic
  tests on this machine).
- **macOS:** the code paths (capture, `libtranscribe.dylib`, Metal offload, clipboard and
  Cmd+V through Core Graphics, `.app` packaging) are written behind `cfg` but were neither
  compiled nor run.
