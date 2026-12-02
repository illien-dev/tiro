<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.svg">
    <img src="assets/hero-light.svg" alt="Tiro, dictation software for Windows and Mac: you press Ctrl, Alt and Space and talk, Tiro cleans up what it heard, and the sentence is typed into the message you were writing" width="100%">
  </picture>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<h1 align="center">Tiro: dictation software for Windows and Mac</h1>

<p align="center"><b>Voice typing for Windows and Mac in any app. What you say never leaves your computer.</b></p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20and%2011-14161a" alt="Runs on Windows 10 and 11">
  <img src="https://img.shields.io/badge/macOS-14%20or%20later-14161a" alt="Runs on macOS 14 or later">
  <img src="https://img.shields.io/github/v/release/illien-dev/tiro?label=version&color=6f7d12" alt="Latest version">
  <img src="https://img.shields.io/badge/runs-offline-14161a" alt="Runs offline">
  <img src="https://img.shields.io/badge/licence-AGPL--3.0-6f7d12" alt="Licence AGPL-3.0">
</p>

<p align="center"><a href="#what-it-does-to-what-you-say">Before and after</a> · <a href="#what-you-get">What you get</a> · <a href="#how-it-works">How it works</a> · <a href="#install-tiro-on-windows-and-mac">Install</a> · <a href="#voice-typing-for-windows-and-mac-your-first-dictation">First dictation</a> · <a href="#tiro-vs-windows-voice-typing-vs-wispr-flow">Compare</a> · <a href="#questions-people-ask">Questions</a></p>

---

**Tiro is free dictation software for Mac and Windows.** It is open source speech to text software that runs on your own computer: press a shortcut, talk, and what you said is typed into the app you were writing in, be it an email, a chat or a document.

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
  <img src="assets/readme/how-light.svg" alt="How it works: your voice goes into your computer and through three steps inside it, where Tiro hears you, cleans the text up and types it; a crossed-out cloud stands apart, with no cloud and no account" width="100%">
</picture></p>

1. **It hears you.** A speech model on your computer turns your voice into text while you talk. A second, more careful one then goes over the same audio.
2. **It cleans the text up.** A small language model, also on your computer, removes the fillers and fixes misheard words. It never answers what you dictate: a question stays a question.
3. **It types it.** Tiro pastes the text into the app you were in, then puts your clipboard back as it was.

The models and the measurements behind each choice are in the [design document](docs/superpowers/specs/2026-11-26-tiro-design.md).

## Install Tiro on Windows and Mac

1. Download from the [latest release](https://github.com/illien-dev/tiro/releases/latest): the `-setup.exe` file for Windows, the `-macos.zip` file for a Mac.
2. Run the installer on Windows; on a Mac, open the zip and drag Tiro to Applications.
3. Open Tiro and answer eight short questions (the language of the app, your microphone, the shortcut) while the models download.

| You need | |
|---|---|
| System | Windows 10 (version 1809 or later) or 11, 64-bit; macOS 14 or later on Apple Silicon |
| Disk | 1.3 GB for the voice models. 5 GB more for the cleanup model, which is what takes out fillers and is optional |
| Internet | For that download, and to look for new versions of Tiro |
| Graphics card | Not needed. If your computer has one, Tiro uses it to go faster |

> [!IMPORTANT]
> Tiro is not signed with a paid certificate yet. If Windows warns you, choose "More info" and then "Run anyway". On a Mac, allow it in System Settings, under Privacy & Security, with Open Anyway.

To build Tiro from its source, see [docs/development.md](docs/development.md).

## Voice typing for Windows and Mac: your first dictation

1. Put the cursor where you want the text.
2. Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> (on a Mac, <kbd>Control</kbd>+<kbd>Option</kbd>+<kbd>Command</kbd>+<kbd>Space</kbd>) and talk.
3. Press it again to finish. The text appears for you to check.
4. Press <kbd>Ctrl</kbd>+<kbd>Enter</kbd> (on a Mac, <kbd>Command</kbd>+<kbd>Return</kbd>) to insert it, or <kbd>Esc</kbd> to discard it.

<details><summary><b>More shortcuts</b></summary>

| To | On Windows | On a Mac |
|---|---|---|
| Dictate with no cleanup | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd> | <kbd>Control</kbd>+<kbd>Option</kbd>+<kbd>Command</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd> |
| Paste the last dictation again | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> | <kbd>Control</kbd>+<kbd>Option</kbd>+<kbd>Command</kbd>+<kbd>V</kbd> |
| Change the selected text by voice | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> | <kbd>Control</kbd>+<kbd>Option</kbd>+<kbd>Command</kbd>+<kbd>E</kbd> |

On Windows you can also hold the main shortcut down: talk while you hold it, and let go to finish.

</details>

You can change the shortcut and skip the review in Settings. Your own words, settings for each app and everything else are in the [guide](docs/guide.md).

## Tiro vs Windows voice typing vs Wispr Flow

| | Tiro | Windows voice typing | Mac Dictation | Wispr Flow | Superwhisper |
|---|---|---|---|---|---|
| Your voice is processed | On your computer | In Microsoft's cloud | On your Mac or at Apple | In Wispr's cloud | On your device or in the cloud |
| Price | Free, no word limit | Free with Windows | Free with macOS | Free with a weekly word limit, then $15 a month | Free version, paid Pro |
| Works with no internet | Yes | No | When processed on your Mac | No | With its local models |
| Takes out fillers | Yes | Only on Copilot+ PCs | No | Yes | Yes |
| Open source | Yes | No | No | No | No |
| Runs on | Windows, Mac | Windows | Mac | Windows, Mac, phones | Windows, Mac, phones |

### A Wispr Flow alternative for Windows and Mac

Windows voice typing and Mac Dictation come with your computer and are fine for a quick line. Wispr Flow and Superwhisper are polished and also run on phones. To keep your voice on your own computer and pay nothing, Tiro is a Windows voice typing alternative that takes out your fillers, and a Wispr Flow alternative for Mac and Windows that needs no cloud.

> [!NOTE]
> Checked in December 2026 against [Microsoft's page on voice typing](https://support.microsoft.com/en-us/accessibility/windows/use-voice-typing-to-talk-instead-of-type-on-your-pc), [Apple's page on Dictation](https://support.apple.com/guide/mac-help/use-dictation-mh40584/mac) and [Wispr Flow's plans](https://docs.wisprflow.ai/articles/9559327591-flow-plans-and-what-s-included). Prices change.

## What stays on your computer

Everything. Your voice is heard, turned into text and cleaned up by programs running on your computer. There is no account to create and no server of ours to send anything to.

- **Your dictations** are kept in a history on your computer, so you can paste one again or retry one that failed.
- **The internet** is used to download the models, once, and to ask GitHub every hour whether there is a new version of Tiro, which you can turn off in the settings. Nothing you say is sent, and Tiro works with the network off.
- **The models** are files in your user folder. You can delete them from Tiro at any time.

## Questions people ask

<details><summary><b>Is Tiro really free?</b></summary>

Yes. It is free dictation software with no trial, no word limit and no paid tier. Its code is public under the AGPL-3.0 licence.

</details>

<details><summary><b>Is there offline speech to text for Windows and Mac?</b></summary>

Yes, this is it. Once the models are downloaded, Tiro works with the network off, as voice to text for PC and as a voice typing Mac app: nothing you say is sent anywhere.

</details>

<details><summary><b>Does it work in Microsoft Word, Outlook, Gmail or WhatsApp?</b></summary>

Tiro types wherever you can paste text, so it works as speech to text for Microsoft Word and for mail, chat and browser apps alike. You do not install anything inside those apps. One limit: Windows does not let Tiro type into a window opened as administrator unless Tiro was started as administrator too, which is an option in Settings.

</details>

<details><summary><b>Is it a Whisper dictation app?</b></summary>

No. Tiro does not use Whisper. It listens with NVIDIA Nemotron 3.5 ASR Streaming and Parakeet Ultra, and cleans up with Google Gemma 4. On a PC with a dedicated graphics card of 12 GB or more it offers a higher-quality pair, Cohere Transcribe and a larger Gemma 4, as an extra 8.5 GB download.

</details>

<details><summary><b>Is this Superwhisper for Windows, or an app from Wispr Flow?</b></summary>

No. Tiro is an independent project and is not related to Superwhisper or Wispr Flow. It is an AI dictation app with the same aim, talk and get clean text, and an open source Superwhisper alternative that runs entirely on your Windows PC or Mac.

</details>

<details><summary><b>Mac dictation not working, or Windows voice typing not working: will Tiro work?</b></summary>

Yes. Tiro does not depend on Mac Dictation, on Windows voice typing or on their speech services, so it works when they do not. It needs a working microphone and nothing else.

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

Yes. Tiro is a dictation app for Mac as much as for Windows: it runs on Macs with Apple Silicon and macOS 14 or later. Download the `-macos.zip` file and dictate with <kbd>Control</kbd>+<kbd>Option</kbd>+<kbd>Command</kbd>+<kbd>Space</kbd>. macOS asks once for the microphone, and Tiro needs the Accessibility permission to type into other apps; until you give it, the text is copied for you to paste. Intel Macs are not supported.

</details>

<details><summary><b>Does it clean up my words without the 5 GB download?</b></summary>

No. Taking out fillers and changing a text by voice need the cleanup model. Without it Tiro still types what you say, and your dictionary and saved texts still work.

</details>

## Licence

[AGPL-3.0](LICENSE): free to use, study, change and share. Whoever distributes a changed version, or offers one as a service, must publish its source under the same licence and keep the credit to this project. The name Tiro and its logo are not part of the licence. See [NOTICE.md](NOTICE.md) and, to contribute, the [contributor agreement](CLA.md).
