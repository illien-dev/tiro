<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.svg">
    <img src="assets/hero-light.svg" alt="Tiro, dictation software for Windows: you press Ctrl, Alt and Space and talk, Tiro cleans up what it heard, and the sentence is typed into the message you were writing" width="100%">
  </picture>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<h1 align="center">Tiro: dictation software for Windows</h1>

<p align="center"><b>Voice typing for Windows in any app. What you say never leaves your PC.</b></p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20and%2011-14161a" alt="Runs on Windows 10 and 11">
  <img src="https://img.shields.io/github/v/release/illien-dev/tiro?label=version&color=6f7d12" alt="Latest version">
  <img src="https://img.shields.io/badge/runs-offline-14161a" alt="Runs offline">
  <img src="https://img.shields.io/badge/licence-AGPL--3.0-6f7d12" alt="Licence AGPL-3.0">
</p>

<p align="center"><a href="#what-it-does-to-what-you-say">Before and after</a> · <a href="#what-you-get">What you get</a> · <a href="#how-it-works">How it works</a> · <a href="#install-tiro-on-windows">Install</a> · <a href="#voice-typing-for-windows-your-first-dictation">First dictation</a> · <a href="#tiro-vs-windows-voice-typing-vs-wispr-flow">Compare</a> · <a href="#questions-people-ask">Questions</a></p>

---

**Tiro is free dictation software for Windows.** It is open source speech to text software that runs on your own PC: press a shortcut, talk, and what you said is typed into the app you were writing in, be it an email, a chat or a document.

It is made for people who write all day and would rather talk. Tiro takes out the ums, the repeats and the changes of mind, and it asks for no account, no subscription and no word limit.

## What it does to what you say

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/demo-dark.svg">
  <img src="assets/readme/demo-light.svg" alt="Before and after: the words um so like I can't make it on Tuesday you know can we move it to Thursday have their fillers struck out, pass through Tiro and are typed as I can't make it on Tuesday. Can we move it to Thursday?" width="100%">
</picture></p>

Nobody talks the way they write. Before Tiro types a dictation, it does three things to it:

- **Fillers and repeats go.** "um so like I can't make it on Tuesday you know can we move it to Thursday" is typed as "I can't make it on Tuesday. Can we move it to Thursday?"
- **A change of mind keeps the last version.** "we should meet on Monday, no wait, on Wednesday at ten" is typed as "We should meet on Wednesday at ten."
- **A misheard word is put right.** "the restaurant by the see" is typed as "the restaurant by the sea".

Each example is a real result from Tiro. Cleanup is optional: your words can also be typed exactly as you said them.

## What you get

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/features-dark.svg">
  <img src="assets/readme/features-light.svg" alt="Four things Tiro does besides listening, lit one at a time: review the text and press Insert or Discard; say my email and your address is typed; say change Tuesday to Thursday and the word changes; say press enter and the Enter key is pressed" width="100%">
</picture></p>

- **It works in any app.** The text lands wherever your cursor was: mail, chat, documents, the browser, even a terminal.
- **You see the words as you talk.** Live text follows your voice, and a second pass tidies it when you stop.
- **You review before it types.** Insert the text or discard it. Everything stays in a history, also what you discarded.
- **You teach it your words.** Add names it should spell right, and saved texts: say "my email" and your address is typed.
- **You fix things by talking.** "Change Tuesday to Thursday", "make it shorter", "make it more formal".
- **You can say the keys.** End a dictation with "press enter" and it is sent.

## How it works

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-dark.svg">
  <img src="assets/readme/how-light.svg" alt="How it works: your voice goes into your PC and through three steps inside it, where Tiro hears you, cleans the text up and types it; a crossed-out cloud stands apart, with no cloud and no account" width="100%">
</picture></p>

1. **It hears you.** A speech model on your PC turns your voice into text while you talk. A second, more careful one then goes over the same audio.
2. **It cleans the text up.** A small language model, also on your PC, removes the fillers and fixes misheard words. It never answers what you dictate: a question stays a question.
3. **It types it.** Tiro pastes the text into the app you were in, then puts your clipboard back as it was.

The models and the measurements behind each choice are in the [design document](docs/superpowers/specs/2026-11-26-tiro-design.md).

## Install Tiro on Windows

1. Download the `-setup.exe` file from the [latest release](https://github.com/illien-dev/tiro/releases/latest).
2. Run it and open Tiro.
3. Answer eight short questions (the language of the app, your microphone, the shortcut) while the models download.

| You need | |
|---|---|
| System | Windows 10 (version 1809 or later) or Windows 11, 64-bit |
| Disk | 1.3 GB for the voice models. 5 GB more for the cleanup model, which is what takes out fillers and is optional |
| Internet | Only for that download |
| Graphics card | Not needed. If your PC has one, Tiro uses it to go faster |

> [!IMPORTANT]
> The installer is not signed with a paid certificate yet, so Windows may show "Windows protected your PC". Choose "More info" and then "Run anyway".

A Mac with Apple Silicon (macOS 14 or later) uses the `-macos.zip` file, not yet tested on a Mac: see the [questions](#questions-people-ask). To build Tiro from its source, see [docs/development.md](docs/development.md).

## Voice typing for Windows: your first dictation

1. Put the cursor where you want the text.
2. Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> and talk.
3. Press it again to finish. The text appears for you to check.
4. Press <kbd>Ctrl</kbd>+<kbd>Enter</kbd> to insert it, or <kbd>Esc</kbd> to discard it.

| To | Press |
|---|---|
| Dictate, and finish | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> |
| Dictate with no cleanup | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd> |
| Paste the last dictation again | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> |
| Change the selected text by voice | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> |

> [!TIP]
> You can also hold the shortcut down: talk while you hold it, and let go to finish.

You can change the shortcut and skip the review in Settings. Your own words, settings for each app and everything else are in the [guide](docs/guide.md).

## Tiro vs Windows voice typing vs Wispr Flow

| | Tiro | Windows voice typing | Wispr Flow | Superwhisper |
|---|---|---|---|---|
| Your voice is processed | On your PC | In Microsoft's cloud | In Wispr's cloud | On your device or in the cloud |
| Price | Free, no word limit | Free with Windows | Free with a weekly word limit, then $15 a month | Free version, paid Pro |
| Works with no internet | Yes | No | No | With its local models |
| Takes out fillers | Yes | Only on Copilot+ PCs | Yes | Yes |
| Open source | Yes | No | No | No |
| Runs on | Windows; Mac untested | Windows | Windows, Mac, phones | Windows, Mac, phones |

### A Wispr Flow alternative for Windows

Windows voice typing (<kbd>Win</kbd>+<kbd>H</kbd>) is already on your PC and is fine for a quick line. Wispr Flow and Superwhisper are polished and also run on phones. If you want your voice to stay on your own computer and to pay nothing, Tiro is a Windows voice typing alternative that also takes out your fillers, and a Wispr Flow alternative for Windows that needs no cloud.

> [!NOTE]
> Checked in December 2026 against [Microsoft's page on voice typing](https://support.microsoft.com/en-us/accessibility/windows/use-voice-typing-to-talk-instead-of-type-on-your-pc) and [Wispr Flow's plans](https://docs.wisprflow.ai/articles/9559327591-flow-plans-and-what-s-included). Prices change.

## What stays on your computer

Everything. Your voice is heard, turned into text and cleaned up by programs running on your PC. There is no account to create and no server of ours to send anything to.

- **Your dictations** are kept in a history on your PC, so you can paste one again or retry one that failed.
- **The internet** is used once, to download the models. After that Tiro works with the network off.
- **The models** are files in your user folder. You can delete them from Tiro at any time.

## Questions people ask

<details><summary><b>Is Tiro really free?</b></summary>

Yes. It is free dictation software with no trial, no word limit and no paid tier. Its code is public under the AGPL-3.0 licence.

</details>

<details><summary><b>Is there offline speech to text for Windows?</b></summary>

Yes, this is it. Once the models are downloaded, Tiro is speech to text software for Windows that works with the network off: voice to text for PC with nothing sent anywhere.

</details>

<details><summary><b>Does it work in Microsoft Word, Outlook, Gmail or WhatsApp?</b></summary>

Tiro types wherever you can paste text, so it works as speech to text for Microsoft Word and for mail, chat and browser apps alike. You do not install anything inside those apps. One limit: Windows does not let Tiro type into a window opened as administrator unless Tiro was started as administrator too, which is an option in Settings.

</details>

<details><summary><b>Is it a Whisper dictation app for Windows?</b></summary>

No. Tiro does not use Whisper. It listens with NVIDIA Nemotron 3.5 ASR Streaming and Parakeet Ultra, and cleans up with Google Gemma 4. On a PC with a dedicated graphics card of 12 GB or more it offers a higher-quality pair, Cohere Transcribe and a larger Gemma 4, as an extra 8.5 GB download.

</details>

<details><summary><b>Is this Superwhisper for Windows, or an app from Wispr Flow?</b></summary>

No. Tiro is an independent project and is not related to Superwhisper or Wispr Flow. It is an AI dictation app with the same aim, talk and get clean text, built to run entirely on a Windows PC.

</details>

<details><summary><b>Windows voice typing not working: will Tiro work?</b></summary>

Tiro does not depend on Windows voice typing or on Microsoft's speech service, so it works when <kbd>Win</kbd>+<kbd>H</kbd> does not. It needs a working microphone and nothing else.

</details>

<details><summary><b>Can it record meetings or transcribe audio files?</b></summary>

No. Tiro is not AI dictation for meetings and does not transcribe recordings or video. It does one thing: it lets you talk to type on your computer, live.

</details>

<details><summary><b>Is it good for long texts, for writers?</b></summary>

Yes. There is no time or word limit, a long dictation is split into paragraphs and lists if you ask for formatting, and every dictation is kept in the history. That makes it usable as dictation software for writers, for mail and for notes.

</details>

<details><summary><b>Which languages does it understand?</b></summary>

Tiro recognises the 33 languages its speech models declare, without you choosing one. Its quality was measured in Spanish and English. The app itself is in English or Spanish.

</details>

<details><summary><b>Does Tiro work on a Mac?</b></summary>

There is a build for Macs with Apple Silicon and macOS 14 or later, but nobody has tested it on a Mac yet, so expect rough edges and [open an issue](https://github.com/illien-dev/tiro/issues) with what you find. Apple has not signed it, so macOS blocks it the first time you open it: allow it in System Settings, under Privacy & Security, with Open Anyway. The shortcut there is <kbd>Control</kbd>+<kbd>Option</kbd>+<kbd>Command</kbd>+<kbd>Space</kbd>.

</details>

<details><summary><b>Does it clean up my words without the 5 GB download?</b></summary>

No. Taking out fillers and changing a text by voice need the cleanup model. Without it Tiro still types what you say, and your dictionary and saved texts still work.

</details>

## Licence

[AGPL-3.0](LICENSE): free to use, study, change and share. Whoever distributes a changed version, or offers one as a service, must publish its source under the same licence and keep the credit to this project. The name Tiro and its logo are not part of the licence. See [NOTICE.md](NOTICE.md) and, to contribute, the [contributor agreement](CLA.md).
