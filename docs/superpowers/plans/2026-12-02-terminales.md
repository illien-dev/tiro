# Dictating into terminals and TUIs: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A dictation lands whole in a terminal and in Claude Code or Codex inside it, with nothing set by hand and without administrator rights.

**Architecture:** A table of known terminals in `settings.rs` gives the paste keys and sets `Settings::terminal`; `insert.rs` pastes a long text in pieces when the target is a terminal and refuses a window opened as administrator; `elevate.rs` holds the optional start as administrator (a Task Scheduler task and a hand-over file).

**Tech Stack:** Rust 1.99.0, `windows-sys` 0.61 (no new feature), NSH 0.7.1.

**Spec:** `docs/superpowers/specs/2026-11-26-tiro-design.md`, section "Terminals and TUIs (2026-12-02)".

## Global Constraints

- No new crate and no new `windows-sys` feature; a Win32 function outside the features in use is declared by hand, as `paths.rs` does.
- Every child process on Windows is spawned with `CREATE_NO_WINDOW` (0x0800_0000).
- Interface texts are written in Spanish through `tr`/`trf`, with their English in `lang.rs`.
- Build only into `target/`; tests: `cargo test -p tiro`.
- A piece: 150 UTF-16 units and 1 line break inside at most, not counting the line breaks it ends with, and 2 line breaks in all (opencode folds sooner than Claude Code and Codex). Wait after a piece: 80 ms + 0.7 ms per unit. Enter in a terminal: 200 ms + 0.7 ms per unit of the last piece; elsewhere 120 ms.

## Review Focus

- A text of one word longer than 700 units (a URL, a base64 blob): cut inside the word, nothing lost.
- A text of line breaks only, or starting with several: every piece still holds two breaks at most and the pieces joined are the text.
- The target stops being in front between two pieces: the whole text is left on the clipboard and the result is `Copied`, never a piece.
- The owner's `apps` line for a known terminal names other keys or `sin terminal`: it wins over the table.
- `settings.json` written before this change: loads with `elevated: false` and `terminal` never saved.

---

### Task 1: Known terminals in the settings

**Files:** Modify `crates/tiro/src/settings.rs`; Test `crates/tiro/tests/voice.rs`.

**Interfaces — Produces:**
- `pub fn terminal_keys(exe: Option<&str>, class: Option<&str>) -> Option<PasteKeys>`: `exe` compared in lower case without `.exe`. `windowsterminal`, `alacritty`, `wezterm-gui`, `wezterm`, `kitty`, `ghostty`, `warp`, `terminal`, `iterm2` → `CtrlShiftV`; `mintty` → `ShiftInsert`; class `ConsoleWindowClass` → `CtrlV` (its prompt's; `insert` pastes into it through its menu, `WM_COMMAND` 0xFFF1); else `None`.
- `Settings::terminal: bool`, `#[serde(skip)]`, and `Settings::elevated: bool` (saved, default `false`).
- `Settings::for_app(&self, exe: Option<&str>, class: Option<&str>) -> Settings`: first the table (`terminal = true`, its keys), then the app's line, which also takes `terminal` and `sin terminal` / `no terminal`.

- [ ] Tests `a_known_terminal_brings_its_paste_keys`, `the_line_of_an_app_wins_over_the_table`, `an_app_can_be_called_a_terminal`, `what_the_target_is_never_reaches_the_file`; the two existing `for_app` tests take `None` as class. Run, see them fail, implement, see them pass, commit.

### Task 2: Pieces and waits

**Files:** Modify `crates/tiro/src/insert.rs`; Create `crates/tiro/tests/insert.rs`.

**Interfaces — Produces:**
- `pub fn pieces(text: &str) -> Vec<&str>`: the pieces joined are `text`; each has at most `PIECE_UNITS = 150` UTF-16 units and `PIECE_BREAKS = 1` `'\n'` before the line breaks it ends with, and `PIECE_BREAKS_IN_ALL = 2`; a cut for length falls after the last white space of the piece when there is one past its first half, else at the limit on a character boundary; a piece with too many lines ends where a line does, its line breaks with it, and none starts at a `'\n'` (Codex drops it).
- `pub fn piece_wait(piece: &str) -> Duration` (80 ms + 0.7 ms per unit) and `pub fn enter_wait(last: &str, terminal: bool) -> Duration` (200 ms + 0.7 ms per unit, or 120 ms).

- [ ] Tests `a_short_text_is_one_piece`, `a_long_text_is_cut_after_a_space`, `a_word_longer_than_a_piece_is_cut_inside`, `a_piece_holds_two_line_breaks_at_most`, `the_pieces_joined_are_the_text` (accents, emoji, breaks only), `the_waits_grow_with_the_piece`. Fail, implement, pass, commit.

### Task 3: Inserting into a terminal, and the window opened as administrator

**Files:** Modify `crates/tiro/src/insert.rs`, `crates/tiro/src/app.rs`, `crates/tiro/src/lang.rs`.

**Interfaces — Produces:**
- `pub fn class_name(target: Target) -> Option<String>` (Windows; `None` on macOS).
- `Inserted::Blocked`: on the clipboard only, the target runs as administrator and Tiro does not.
- `pub fn insert(target: Option<Target>, text: &str, keys: PasteKeys, then: Option<Key>, terminal: bool) -> Inserted`: the whole text goes on the clipboard first; a blocked target returns `Blocked`; in a terminal each piece is put on the clipboard and pasted, with `piece_wait` between; the front lost between pieces puts the whole text back and returns `Copied`.
- `elevate::elevated(pid: Option<u32>) -> Option<bool>` (`TokenElevation`; own process for `None`; `None` when Windows does not say), used as `blocked = elevated(self) != Some(true) && elevated(target) != Some(false)`.
- `app.rs`: `for_app(exe, class)` at the three call sites; `paste_last` uses the target's settings; `edit_selection` in a terminal flashes "En una terminal no se puede cambiar la selección por voz." and returns; `Said::Order` of `Undo`, `Redo` or `SelectAll` in a terminal flashes "Esa orden no se usa en una terminal." and presses nothing; `Blocked` flashes "Copiado: esa ventana se abrió como administrador y Tiro no puede escribir en ella. Pégalo tú."

- [ ] Implement; `cargo test -p tiro`; `cargo build --release -p tiro`; commit.

### Task 4: Starting as administrator

**Files:** Create `crates/tiro/src/elevate.rs`; Modify `crates/tiro/src/lib.rs`, `main.rs`, `app.rs`, `ui/setup.rs`, `ui/dashboard.rs`, `lang.rs`; Test `crates/tiro/tests/insert.rs`.

**Interfaces — Produces:**
- `elevate::elevated(None) -> Option<bool>`, `elevate::can_elevate() -> bool` (`TokenElevationType == 3`), both `false` off Windows.
- `elevate::task_xml(exe: &str, user: &str) -> String` (pure): `RunLevel` `HighestAvailable`, `LogonType` `InteractiveToken`, `MultipleInstancesPolicy` `Parallel`, `ExecutionTimeLimit` `PT0S`, both battery rules `false`, `Priority` 4, the command XML-escaped.
- `elevate::enable() -> bool`: writes the XML (UTF-16 with BOM) to `<home>/task.xml`, runs `schtasks /create /tn <name> /xml <file> /f` through `ShellExecuteExW` `runas` (no message of the shell's own), waits up to 60 s for its exit code, and writes the program's path to `<home>/elevated`. The task runs Tiro with `--elevated`. `elevate::disable() -> bool` deletes it. Task name `Tiro elevated (<user>)`.
- `elevate::at_start()`: called first in `main`. Not elevated, without `--elevated`, `settings.elevated` and `<home>/elevated` naming this program: writes the arguments, one per line, to `<home>/launch-<pid>`, runs the task, exits when that worked. Elevated with `--elevated`: takes the oldest `<home>/launch-*`; `--after <pid>` waits for that process to end; other arguments start `current_exe` with them and exit.
- `app::set_elevated(app, on: bool, now: bool)`: enables or disables, saves the setting, and on enabling hands `--after <own pid>` over, runs the task and quits.

- [ ] Tests `the_task_runs_tiro_with_the_highest_privileges` (the six values above, a path with `&`), `the_arguments_are_handed_over_and_taken_once`. Implement, UI in the text step (`check`) and in "Inserción" (`row` + `toggle`), shown when `elevate::can_elevate()` (and, in the settings, when Tiro already runs elevated). Commit.

### Task 5: Proof in the real terminals, and the record

**Files:** Create `tools/probe/paste.ps1`, `tools/probe/keys.ps1`; Modify the spec with what the proof shows.

- [ ] `tools/dev-install.ps1`-like build into `target/`, run with `TIRO_HOME` of its own, and with `tiro --paste-last` paste a text of 2 500 characters with five line breaks into Claude Code and Codex in Alacritty and Windows Terminal: a screenshot of each shows the text whole.
- [ ] Task Manager (elevated without a prompt) as target: `Blocked`, the text on the clipboard.
- [ ] Merge into `master`.
