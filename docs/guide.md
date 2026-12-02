# Tiro guide

Everything Tiro can do once it is installed: the shortcuts, the settings, your own words, and where it keeps its files. En español: [guide.es.md](guide.es.md).

## Shortcuts

| | Windows | macOS |
|---|---|---|
| Dictate / finish | `Ctrl+Alt+Space` | `⌃⌥⌘Space` |
| Finish (also the ■ button beside the bars; hovering it shows the keys) | `Esc` | `Esc` |
| Insert the reviewed text | `Ctrl+Enter` | `⌘↩` |
| Discard the reviewed text (it stays in the history) | `Esc` | `Esc` |
| Dictate with no cleanup | `Ctrl+Alt+Shift+Space` | `⌃⌥⌘⇧Space` |
| Paste the last dictation again | `Ctrl+Alt+Shift+V` | `⌃⌥⌘V` |
| Change the selected text by voice | `Ctrl+Alt+Shift+E` | `⌃⌥⌘E` |

The shortcut is changed in **Settings**. **Home** has a test area that dictates as the shortcut does, without inserting anything.

On Windows the shortcut also works held down: you talk and, when you let go, the dictation ends. In **Settings** you can make it end by itself after a few seconds of silence, press Enter after inserting, and choose the keys it pastes with (some terminals ask for `Ctrl+Shift+V`).

## Cleanup

Three modes: as spoken, clean, and formatted (lists and paragraphs). Cleanup removes fillers, repeats and changes of mind, and corrects misheard words. It needs the cleanup model, which is an optional download.

## Review

By default the text waits for you: `Ctrl+Enter` inserts it and `Esc` discards it. Turn the review off in Settings to have the text inserted at once. Everything is kept in the history, also what you discarded. If the text of a dictation could not be made, its audio stays in the history with a **Retry** button.

## Your words

In **Vocabulary**:

- **Dictionary:** one word per line. If Tiro hears it another way, write that after `=` and it is always corrected: `Claude=clawed|cloud`.
- **Saved texts:** `my email => ana@example.com`. Say only "my email" and Tiro types the text.
- **Spoken keys:** "press enter" at the end of a dictation sends it; "stop dictation" ends it; "new paragraph" opens a paragraph; a dictation that only says "undo that", "select all" or "press tab" presses that key.

## Changing a text by voice

With the text in review, press the shortcut again and say the change: "change Tuesday to Thursday", "make it shorter", "make it more formal". The earlier text is one click away. For a text already written in another app, select it and press `Ctrl+Alt+Shift+E`. Free changes need the cleanup model.

## Per app

In Settings, one line per program changes how Tiro dictates into it: `Code: raw, enter`.

Tiro types into terminals and into the programs that run in them. A window opened as administrator takes no keys from a program that is not: Tiro tells you, and Settings has an option to start Tiro as administrator.

## Theme

Light, dark or the system's, in Settings. The floating indicator wears the opposite one, to be seen over any background.

## First run and models

The first time, Tiro asks in eight steps for the language of the interface (English or Spanish), the microphone, the shortcut and what to do with the text, and downloads the models: about 1.3 GB for the voice and 5 GB for the cleanup, which is optional. If the PC has a dedicated graphics card with 12 GB of memory or more, or the Mac has 24 GB of memory or more, it also offers a top-quality level (8.5 GB more); otherwise it does not offer it. On a Mac that level runs on the Apple chip itself, which shares the computer's memory with everything else: that is why it asks for more.

When you dictate, Tiro recognises the 33 languages its models declare, without choosing one (its quality was measured in Spanish and English). The setup can be repeated from **Settings → System**, and the models are managed afterwards in **Models**.

Tiro uses the processor by default. If there is a graphics card it uses it: Vulkan with a dedicated card on Windows, Metal on Apple Silicon. On PCs with no dedicated card, the cleanup also keeps on disk the instructions it has already read (about 100 MB per kind of text), so it does not read them again at every start.

The models are kept in `%LOCALAPPDATA%\Tiro\models` (Windows) or in `~/Library/Application Support/Tiro/models` (macOS).
