# Tiro: local dictation for the desktop (design)

Date: 2026-11-26. Status: approved in conversation (the owner delegated the remaining calls).

## Intent

A public, free, local alternative to Wispr Flow. A global shortcut opens a small floating
widget; the user speaks; on stop a final pass and an optional polish run,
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
  formatting, launch at login).
- The floating widget: bars that follow the microphone in real time and rest at their base
  height in silence (no scrolling history of levels). No live text on it (removed, see below).
- A confirmation modal after each dictation: Insert, Copy, Discard. All kept in history.
- Launch at login offered at install (Windows installer task, on by default) and at first run
  (both systems), with the warning that without it the app must be opened before each use.
- **The first run** (`ui::setup`, logic in `setup`) takes the window's place until
  `Settings::first_run_done`: eight steps (language, welcome, microphone, shortcut, text,
  models, download, a first dictation), each choice saved as a setting when it is made.
  Settings → System repeats it.
  - The interface is in Spanish or English (`Settings::lang`, the system's language until it
    is chosen). The app is written in Spanish; `lang::tr` looks the English up by the Spanish
    text, and the windows are made again when the language changes (`ui::in_language`). What
    is dictated does not depend on it: the first step says so and lists the 33 languages the
    models declare (`lang::SPOKEN`: the 25 Parakeet writes the final text of, and 8 more that
    Nemotron 3.5 hears and writes alone). Only Spanish and English were measured.
  - The microphone step listens with no model: `tiro-engine --meter [--device <name>]` sends
    the bands until its input closes.
  - The models step asks the engine for the dedicated GPU and its memory (`--gpu`: the name,
    then the MiB, from `llama-server --list-devices`; on a Mac, the chip and the computer's
    memory). The quality level is shown as a choice only when there is one with 11 000 MiB
    or more (a 12 GB card), or a Mac with 24 000 MiB or more (both taken from the sizes of
    the files, not measured on such a computer); otherwise it is shown as not for this
    computer and never downloaded, whatever the settings say.
  - The download brings the mode chosen, whole, one part after another (`app::download_plan`):
    the voice always, and then the usual polish for the fast mode or the quality level for the
    quality mode, whether the text is polished or not. The quality mode does not bring the
    usual polish: its own stands in for it. Changing mode in Models asks whether the models
    of the mode left behind stay, to come back without downloading, or go; they go only once
    the new mode is all on disk (`app::switch_mode`). Pausing ends the installer's process;
    its `.part` file is resumed. The last step is held back until every part is on disk and hashed. While a part comes down its
    bar has a lit tip and a band of light running along it, and the button that waits turns
    a ring: a large file moves the bar too slowly to show that it moves.
  - The last step dictates into its own field as the shortcut will (`Store::trying`).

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
 ├ overlay: bars + stop button       ◄───── ├ final: Parakeet Ultra (transcribe.cpp)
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
format), microphone device, threads, keep-warm minutes, launch at login.

Default shortcut: `Ctrl+Alt+Space` (Windows), `Ctrl+Option+Cmd+Space` (macOS). While a
dictation runs, `Esc` is registered globally to cancel and released after.

Models (v1 ships the ones Argoz benchmarked): Nemotron 3.5 ASR Streaming 0.6B Q8_0 (live),
Parakeet Ultra Q5_K_M (final), Gemma 4 E4B-it Q4_K_M + MTP head (polish). Downloaded on
first use from Hugging Face, verified by SHA-256. A `tiro-engine bench` mode measures WER,
latency and memory of candidates on the owner's recordings (later work: Moonshine Streaming,
Whisper large-v3-turbo, Qwen3-ASR, Granite Speech 5.0, Canary 1B Flash; Gemma 4 E2B,
Qwen3.5-4B), each licence checked first.

Runtimes, pinned by SHA-256 and fetched by `tools/fetch-runtimes`: transcribe.cpp 0.5.2
native (Windows cpu+vulkan; macOS arm64 metal) and llama.cpp b12904 (Windows CPU and Vulkan;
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
  the paste lands where the owner was typing. Superseded: there is no review, see below.
- **Alt is masked when the shortcut fires:** releasing Alt after Ctrl+Alt sends the app in
  front (Notepad, browsers) to its menu bar and the paste is lost. Releasing and pressing
  Ctrl again while Alt is down cancels that (measured with UI Automation on Notepad); neutral
  keys (vkE8, Shift, F24) do not. Default stays `Ctrl+Alt+Space` (the owner's Argoz uses
  `Ctrl+Shift+Space`).
- **Escape ends the dictation** (its text goes on to the review or the insertion) and
  discards during the review; the overlay has a stop button (it takes clicks, never the
  focus) whose tooltip names the keys (Esc and the shortcut set). A setting turns the review off to insert at once.
  Superseded: the text is always inserted at once, see below.
- **Insert waits for the target:** the review closing lets the system activate another
  window; the paste goes only after the target is back in front, else the text is copied.
  The review shows where the text will go.
- **The first dictation waits for the polisher:** a stop while `llama-server` is still
  starting waits for it (at most its 30 s start limit) instead of skipping the polish.
- **Polish prompt generalised** from "a message to a coding agent" to "text for any app";
  `format: false` asks for prose without lists.
- **Toggle only** in v1 (hold-to-talk needs a keyboard hook per OS). Superseded on Windows, see below.
- **Models:** v1 ships the ones Argoz benchmarked; the comparison of candidates is later
  work and needs the owner's own recordings (no Spanish voice is installed for synthetic
  tests on this machine).
- **macOS:** the code paths (capture, `libtranscribe.dylib`, Metal offload, clipboard and
  Cmd+V through Core Graphics, `.app` packaging) are written behind `cfg` but were neither
  compiled nor run.
- **No live text on the widget:** the bubble with the last words and its setting are gone;
  the widget is the bars, the stop button and a status line (window 380×76). The engine still
  streams the live pass: it decides the language of the final pass and what Escape keeps.
- **The "Matriz" look (v1.0 redesign):** graphite and dots, from `crates/tiro/theme.json` (also
  loaded by `main.rs`, since `cargo run` does not read `nsh.json`). The widget is a 32 pt pill:
  recording dot, the 7 bands as a 21×5 matrix of 2.5 pt dots (three columns per band, lit from
  the centre row; the edge dot comes in by its opacity, so a column grows without steps), the
  time and a 24 pt stop button; in silence a wave of light runs along the matrix. The matrix is
  one canvas drawn again when the levels move, its silent wave native animated values.
  The dashboard has its sections as tabs on top and its content in a centred column at most
  920 pt wide. Motion tokens and the styled controls are in `ui/widgets.rs`; looping animations
  run natively at 30 Hz and stop under the system's reduced motion. Fonts are the system's
  (Consolas / Menlo for the monospaced labels), so none ships.

## Changes after the competitor research (2026-11-30)

From `reports/Competencia de dictado por voz.md`, what fitted the scope (writing by voice, the
keyboard touched as little as possible) without a new crate. All of it is in `crates/tiro`
except the last item; the spoken text rules are pure and tested (`voice.rs`, `tests/voice.rs`).

- **Hold to talk without a hook:** NSH reports the press; the app then asks the system every
  30 ms whether the shortcut's keys are still down (`GetAsyncKeyState`). Held 400 ms or more,
  the release ends the dictation; released sooner, it toggles as before. macOS does not ask
  yet, so it toggles.
- **Stop on silence** (off, 2, 3 or 5 s): the app watches the `Bands` events it already gets;
  after a voice was heard, that long without one stops the dictation.
- **Two more shortcuts:** the main one with Shift dictates without the polish, and
  `Ctrl+Alt+Shift+V` pastes the last dictation again where the owner is.
- **Dictionary:** lines `Term` or `Term=heard|heard`. The engine gets them as `--glossary`
  (the polish is shown those that sound like what was said and protects the taught ones); the
  app writes each term where a heard form was said, with or without the polish.
- **Saved texts:** `trigger => text`; a dictation that is only the trigger writes the text.
- **Spoken keys:** "pulsa enter" at the end presses Enter after the paste; "punto y aparte"
  and "salto de línea" break the paragraph or the line; a dictation that is only an order
  ("deshaz eso", "selecciona todo", "pulsa tab") presses its key in the target and writes
  nothing. A setting turns them off. Another presses Enter after every insertion.
- **Insertion:** the paste keys can be Ctrl+Shift+V or Shift+Insert (terminals); the text is
  kept out of the clipboard history and the cloud clipboard; the previous clipboard comes
  back only if its sequence number shows nobody copied since; the paste waits for the
  modifiers to be released; the desktop and the taskbar are no target (the text is copied).
- **Review:** a button swaps the polished text and the one as heard; the history copies
  either. Superseded: the review is gone, the history still copies either.
- **Driven from outside:** `tiro --toggle`, `--cancel` and `--paste-last` reach the running
  app through the second-launch message, for a pedal or a mouse button.
- **Engine:** a dictation with no speech whose every sample stayed under -80 dBFS ends with
  `silent_microphone`, and the app says the microphone sends no sound.

## Second pass over the research (2026-11-30)

The rest of the list that fits the scope. The dictionary no longer goes to the engine as
`--glossary` (a change to it restarted the engine): each `Start` carries its `terms`.

- **A change dictated over a text.** With a text under review, the shortcut (or "Cambiar por
  voz") dictates a change instead of a new text. "Cambia X por Y", "en mayúsculas" and "en
  minúsculas" are made by the app (`voice::edit`); any other goes to the polish model as
  `Polish { instruction }` with its own prompt (`polish::EDIT`, `pipeline::edit_guarded`). No
  guard compares the answer with the text, since a change is what was asked: the review shows
  it and "Deshacer cambio" brings the text back. The session leaves `Review` while the change
  is dictated; `store.editing` keeps the review window open. Measured on this machine with
  Gemma 4 E4B warm: about 0.2 s per change. Superseded: removed with the review, see below.
- **The selection of another app** (`Ctrl+Alt+Shift+E`, `tiro --edit`): the selection is
  copied, opens in the review, the dictation that follows is the change, and Insert pastes
  over the selection.
- **Per-app settings** (`settings.apps`, `Settings::for_app`): a line per program name
  (`Code: sin pulir, enter`) changes the polish, the review, Enter after inserting and the
  paste keys for that app. The dictation going on uses `Core::active`.
- **The window's words:** the words of the target window's title go to the engine with the
  dictionary, as candidates by sound for the polish (a file, a project, a person).
- **Dictionary, all but the term:** one to three words in a row that sound all but like a
  term of six letters or more are written as the term (`voice::replace`, 0.8 alike).
- **Words learnt from the review:** a short run of words the owner changed before inserting,
  alike in sound, is offered in Vocabulario; accepting it adds `Term=heard` to the dictionary.
- **Fillers without the polish:** a text with no polished form loses "eh", "um" and a word
  said three times or more in a row, unless the owner asked for it as it is.
- **"Fin del dictado"** said ends the dictation (the app reads the live text).
- **The audio is kept while the text is made** (`pending.wav` in Tiro's home, removed once
  the final pass succeeds). When that fails or the engine dies, the app moves it to
  `audio/<id>.wav`, marks the history entry and offers "Reintentar", which runs
  `tiro-engine --transcribe`.
- **History kept for a time** (always, 30 or 7 days).
- **The owner's program** (`settings.hook`): each text goes through it (stdin to stdout, 5 s)
  before the review shows it.
- **Speakers muted while dictating**, through `IAudioEndpointVolume` called by its place in
  the object's table (`sound.rs`), since `windows-sys` carries no COM interface; and a short
  tone at start and stop, made in memory. Both off by default.

Left out, with the reason: pausing media in place of muting (needs the WinRT media session
API), live text on the widget and translation (ruled out by the owner above), pre-roll with
an open microphone (privacy, and a resident engine), triggers on a lone modifier or a mouse
button (a low-level hook; `tiro --toggle` covers pedals and mouse buttons), a wake word (a
model to train and always-on listening), paste with a read receipt, reading the focused field
through accessibility, a streaming final pass, typing live into the target, auto-update and
code signing (non-goals above), spelling by voice and chunked long dictations (no evidence of
the need here yet).

## Light and dark (2026-11-30)

`theme.json` holds both looks of "Matriz": paper and graphite for light, the graphite of v1
for dark. The owner chooses system, light or dark (`settings.look`); `main.rs` starts the app
in it and `set_color_scheme` changes it live. The floating widget wears the other look, so
it stands out on any desktop: its colours are tokens of their own (`widget`, `widget-fg`,
`widget-dot-on`...) whose light values are dark and whose dark values are light.

## The dashboard as a cockpit (2026-12-01)

The owner found the functions hidden behind tabs. The sections are now a menu down the left
(`dashboard::sidebar`), each with a line on what it holds, under the app's mark, with the
state of the engine at the foot. The first section, "Dictar", says what to do first, keeps
the sandbox, and shows what the voice can do as six pieces (`dashboard::skill`): what is
said, what gets written, how, and whether it is on; pressing one opens the section that sets
it up. The shortcuts that are on stay in sight at the foot. The status card and the recent
dictations left the first section: the state is in the menu and the history a press away.

The light look is white with a blue cast (`#f8fafd`), not the paper tone it had. The
executable carries `assets/tiro.ico` as icon 1 (`build.rs` writes the `.res` by hand), since
NSH gives the icon of `AppOptions` to the main window only and the dashboard is another.

One accent, lime (`primary` in `theme.json`: `#cfe05a` light, `#e6ef9a` dark, dark ink on
it): the main button, the switch that is on, the choice taken in a selector, the dot of the
section in view and the state of each function, a filled pill in bold. Text, cards and edges
stay black and white; red stays for recording and green for "ready".

The mark (2026-12-01) is no longer the five bars every dictation tool wears: it is a T
written with the gesture of the Tironian et, the one note of Tiro the scribe still in use,
with a dot before it, the spoken word. `brand/` holds the identity; `assets/tiro.ico`,
`tiro.png` and `tray.svg` come from it, and `widgets::mark` draws it on a canvas for the
menu, since `svg()` needs a feature of `nsh-core` the app does not carry.

## Fast on a CPU (2026-12-01)

Measured in `docs/reports/2026-12-cpu-speed.md`, on four laptop-like cores: a dictation of
80 s has its final text 0.5 s after the stop and its polish 8.6 s after it (before, about
18 s); one of 11 s, 0.6 s and 1.7 s. What changed:

- **The final pass is made in pieces** of 20 s at most (`pipeline::PIECE_MAX`), each cut at
  the quietest moment of its last five seconds and given to Parakeet, on a thread of its own
  (`pipeline::FinalPass`), as soon as two seconds follow it. A stop waits for the last piece
  alone. It is also what keeps a long dictation right: Parakeet over more than 20 s drifts
  into English and drops what was said. This takes back "a streaming final pass" and "chunked
  long dictations" from the list of what was left out: the evidence is in the report.
- **No second pass in the live text's language**: a language named to Parakeet does not
  change what it writes (48 passes of 48).
- **The final model is Parakeet Ultra at Q5_K_M** (Moondream's further training of Parakeet
  v3, CC-BY-4.0): fewer words wrong in Spanish, a fifth faster on a CPU, 190 MB smaller. The
  files of v3 are removed as obsolete.
- **The polish server keeps the instructions it has read** in `<home>/voice/instructions`, on
  a CPU only (`llama::LlamaClient::keeping`): a file of about 100 MB per form in use, written
  the first time and read back in a tenth of a second by every later server and before a
  text of another form. A server on a CPU reads the instructions in 7 s otherwise. The files
  are named after the model, the runtime, the context and the version, and those of another
  are removed. `improve::Ask::fixed` says which part of a system message is the same for
  every text (`polish::system_fixed`).
- **A stop while the polish server starts** no longer holds the final pass: it runs, its text
  is sent, and the polish follows when the server is up (`Pipeline::stop_awaiting_polisher`).
- **Threads**: the CPUs the process may use (its affinity counted), 16 at most, for the
  polish; for the final pass two CPUs fewer (one fewer under eight CPUs, none under four),
  and 8 at most of those for the live stream. More threads than CPUs made the final pass
  ten times slower, and so did another program at work on a CPU the speech models counted
  on: the CPUs left are for it.
- **Runtimes**: transcribe.cpp 0.5.2 (the models are mapped from their files: 1.6 GB less of
  the worker's own memory) and llama.cpp b12904 (it reads a prompt 65 % faster on a CPU).
  `tools/fetch-runtimes` writes `runtime/pins`; `dev-install` and `package` fetch and copy
  again when the pins change.
- **A quality level for a dedicated GPU** (`VoicePart::Quality`, 8.5 GB, never the default):
  Gemma 4 12B QAT for the polish (180 of 186 cases against 175, twice the time) and Cohere
  Transcribe for the final pass of a dictation whose language the live text names as Spanish
  or English (about a point fewer words wrong; Parakeet keeps the other languages and the
  pieces not named yet). The engine uses it with `--quality best` when its files are there
  and there is a dedicated GPU, and the fast models otherwise, which stay installed. The app
  asks the engine for the GPU (`--gpu`) and shows the level, its download and its choice
  (`Settings::best_quality`) only when there is one: on a CPU these models are several times
  slower than the fast ones.
- **On a Mac the quality level runs on the chip, from 24 GB of memory.** An Apple chip has no
  card: its GPU works on the memory of the computer, which Metal reaches (`-ngl 99` for the
  polish with no device named, `TRANSCRIBE_BACKEND_MASK_METAL` for Cohere; the fast level's
  speech stays on the processor). `--gpu` prints there the chip's name, the Mac's memory in
  MiB and a third line, `shared` (`sysctl -n machdep.cpu.brand_string hw.memsize`). With
  shared memory nothing fails when it is short, the rest of the computer just loses its room,
  so the rule is a number and both sides apply it (`manifest::QUALITY_SHARED_MIB`, 24 000
  MiB): the app does not offer the level under it and the worker does not load it
  (`worker::takes_quality`), whatever the settings say. It is the memory that decides, not
  the generation: an M1 with 16 GB is out, an M1 Pro with 32 GB is in. The rule comes from
  the files' sizes and from macOS lending Metal about three quarters of the memory; it was
  not measured on a Mac. Nor were the times the models step shows there, which it calls
  estimates: the card's times (0.4 s and 1.0 s on a Radeon RX 7900 XTX) by what llama.cpp's
  public tables give each machine on the same model (Llama 2 7B Q4_0, tokens written per
  second: 136 to 144 on that card with Vulkan, 31 to 38 on an M1 to M3 Pro, 61 to 66 on an
  M1 to M3 Max, 22 on an M2 with 24 GB), so about 1.5 s and 4 s on a Pro chip.
- **The worker runs above normal priority** on Windows (`worker::above_the_other_programs`).
  With another program on every CPU (32 busy processes on 32 logical CPUs), the text of a
  16 s dictation had not come five minutes after the stop at normal priority, with 8, 4 or 2
  threads for the live model; above it, it came 0.4 to 26 s after the stop. The threads of
  the speech runtime wait for each other in a loop at every step, so one that loses its CPU
  stops them all. It is a relief, not a cure: the live model is still 6 to 20 times slower
  than on idle CPUs, and the polish server (`llama-server`) stays at normal priority, since
  on a CPU it would hold every core above the other programs for seconds. Not measured: the
  polish on a CPU while another program keeps it busy.

Tried and left as they were: the polish model (24 models; none as exact as Gemma 4 E4B is
as fast on a CPU, where its MTP head makes it twice as fast as models half its size), its
quantization (Q4_0 and the QAT files are slower on a CPU), the speculation settings, the
live model and its quantization. The `bench` mode this document promised is the examples `improve_bench` and
`asr_bench` of `tiro-engine`.

## Terminals and TUIs (2026-12-02)

The owner dictates into Claude Code and Codex inside Alacritty, and the text never arrived:
Tiro pasted with Ctrl+V, which Alacritty does not take. A dictation has to land in a terminal
and in the TUI inside it with nothing set by hand, and without Tiro asking for administrator
rights. Linux stays a non-goal.

Approaches: a table of the terminals Tiro knows (chosen: a few lines, no dependency, the
owner's `apps` line still wins); typing the text key by key instead of pasting (Codex takes a
burst of keys for a paste anyway, a line break runs the line, long texts are slow); asking
UI Automation what the window is (more code and memory, and the terminals drawn on the GPU
do not answer).

Measured on this machine with `tools/probe` (Windows 11, Claude Code 2.1.334, Codex 0.171.0
and 0.173.0, opencode 2.1.1), at a shell's prompt:

| Terminal | Ctrl+V | Ctrl+Shift+V | Shift+Insert | Tiro sends |
|---|---|---|---|---|
| Alacritty | no | yes | yes | Ctrl+Shift+V |
| Windows Terminal | yes | yes | yes | Ctrl+Shift+V |
| Classic console (`ConsoleWindowClass`) | yes | no | yes | its menu's Paste |
| mintty (Git Bash) | yes | no | yes | Shift+Insert |

- **Known terminals** (`settings::terminal_keys`): by the program's name, or by the window's
  class for the classic console, whose program is the shell (`cmd`, `powershell`). WezTerm is
  there by its documentation (Ctrl+Shift+V), not measured. The macOS names (Terminal, iTerm2,
  Ghostty, kitty, WezTerm, Warp, Alacritty) are there for what follows; all paste with Cmd+V.
  An `apps` line can say `terminal` or `sin terminal` for a program the table does not know
  (an editor with a terminal inside, the owner's own app).
- **The classic console takes no paste keys once a program such as Claude Code runs in it**
  (none of the three; they work at its prompt only). Tiro posts it the Paste of its own menu
  (`WM_COMMAND` 0xFFF1), which works in both.
- **In a terminal** (`Settings::terminal`): the paste keys are the table's unless the app's
  line names others; the shortcut that changes the selection says it does not work there
  (its Ctrl+C would interrupt what runs, or clear the prompt of Claude Code); the spoken
  orders "deshaz eso", "rehaz eso" and "selecciona todo" are not pressed (Ctrl+Z, Ctrl+Y and
  Ctrl+A mean something else there). The shortcut that pastes the last dictation again now
  uses the target's settings too; it used the general ones.
- **A long text is pasted in pieces** (`insert::pieces`), sized for the program that folds
  soonest, since Tiro does not know which one runs in the terminal:

  | Program | Folds a paste of | Into |
  |---|---|---|
  | opencode | more than 150 characters (150 whole, 151 folded), or three lines | `[Pasted ~3 lines]` |
  | Claude Code | more than 800 characters (800 whole, 801 folded), or more than two line breaks | `[Pasted text #1 +3 lines]` |
  | Codex | more than 1000 characters | `[Pasted Content 1002 chars]` |

  opencode counts neither from the line breaks a paste ends with; Claude Code counts those
  too (`uno
dos

` folded). Codex drops the line break a paste starts with, and the three
  keep those it ends with. So a piece is 150 UTF-16 units and one line break inside at most,
  not counting the line breaks it ends with, and two line breaks in all: a piece too long is
  cut after a space, one with too many lines ends where a line does and takes the line
  breaks with it, and none starts at a line break (three in a row leave no other place).
  Codex on Windows gets a paste as keys and joins what comes too soon after a piece, then
  folds the lot: 300 ms after 700 characters joined and 400 ms did not; 10 ms after 150
  joined and 50 ms did not. The wait after a piece is 80 ms plus 0.7 ms per unit of it.
  870 characters go in 9 pieces and 2.8 s, 2 400 in 18 and 5.5 s (1.8 s for the first in the
  classic console); with pieces of 700, which opencode folded, they took 2.4 s and 3.3 s.
  A paste made in pieces is shown by the three as the same text typed is.
- **Enter after a paste** waits 200 ms plus 0.7 ms per unit of the last piece in a terminal:
  Codex took an Enter 300 ms after 650 characters as a line break, and ran it at 500 ms.
  Outside a terminal it stays at 120 ms.
- **A window opened as administrator** takes no keys from a program that is not (Windows
  blocks them and reports nothing). Tiro asks whether the target's process is elevated and
  its own is not (`TokenElevation`); the text then stays on the clipboard and the owner is
  told why (`Inserted::Blocked`). A process Windows does not let Tiro ask about (another
  account's) counts as elevated. Seen with Task Manager as the target.
- **Starting as administrator** (`Settings::elevated`, off; Windows, offered only to an
  account that can elevate, `TokenElevationTypeLimited`): asked in the first run's text step
  and in the settings, with why in plain words. Turning it on registers a task of the Task
  Scheduler that runs Tiro with the highest privileges (one confirmation by Windows, whose
  answer Tiro waits for); every later start that is not elevated hands its arguments over in
  a file of its own, `<home>/launch-<pid>`, and runs the task, so `tiro --toggle` still
  reaches the app and two launches in a row lose neither's arguments. The task starts Tiro
  with `--elevated`: only that start takes what was handed over, and it is never sent to the
  task again, so an account that lost its rights gets a Tiro that starts as before instead
  of one that starts itself for ever. `<home>/elevated` names the program the task runs: a
  Tiro in another folder (a build of the repository) starts as any program. Known cost, said in the interface: the
  engine, the polish server and the owner's program run elevated too, and since Tiro is
  installed in the owner's folder, another program of theirs could use it to act as
  administrator. The clean way is `uiAccess` with a signed installer in `Program Files`
  (code signing is a non-goal above).

Seen whole, with Tiro's own `insert` (`cargo run -p tiro --example paste`) and a picture of
the window: Claude Code, Codex and opencode in Alacritty, Windows Terminal and the classic
console (870 characters with a list and paragraphs, and 2 400 with seven line breaks).

Not measured: the start as administrator past the Task Scheduler taking the task and running
it at the least privileges (the highest ask the owner, which no test can answer); macOS;
WezTerm; mintty with a program inside; a slower machine (the waits are those of this one
with a margin of about two); the dashboard's new row on screen; a text with `
` line
breaks in a real terminal (the cut is tested, the paste is not).

Pasting is keys to whatever the program inside shows: a Codex that asks at its start whether
to update takes the text's Enter as "yes" (it happened while measuring).

## No review (2026-12-05)

The owner found the review not worth its place: the floating widget is the only window a
dictation shows, and the text is pasted as soon as it ends. Gone with the review:

- **The review window** (`ui/review.rs`), its keys (`Ctrl/Cmd+Enter`, `Ctrl+Shift+C`,
  `Ctrl+Z`/`Ctrl+Shift+Z`), the swap to the text as heard, and `Phase::Review`: a dictation
  goes from `Finishing` to `Idle`. Escape is held only while recording.
- **Changes dictated over a text:** `voice::edit`, the played change (`ui/change.rs`,
  `voice::changes`), `Changes`, the selection shortcut (`Ctrl+Alt+Shift+E`, `tiro --edit`),
  and in the engine `Polish { instruction }`, `pipeline::edit_guarded` and `polish::EDIT`.
  `Polish` itself stays, for a text said elsewhere.
- **Words learnt from the review** (`voice::correction`, `settings.suggestions`).
- **Settings:** `confirm`, `edit_shortcut` and `suggestions` are no longer read; the words
  `revisar`, `sin revisar`, `review` and `no review` in a per-app line are ignored.

The owner's program still has its say: the text is pasted when it answers (at most 5 s), into
the window and with the settings the dictation started with, even if another begins meanwhile.
