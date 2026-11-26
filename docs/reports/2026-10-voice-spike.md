# Voice dictation spike: local streaming speech-to-text on CPU

- **Date:** 2026-10-18
- **Question:** can the desktop app offer Wispr Flow-style dictation (text appears while you speak, a quick correction when you stop, any language, any agent) with local models on the CPU?
- **Answer:** yes. Live text updates every 320 ms, the final text lands about 0.4 s after the key is released, and an optional LLM polish adds about 1 s (4 s in its worst case, so it needs a timeout).
- **Evidence:** [`voice-spike-data/`](voice-spike-data/) holds the three scripts and the raw results: `results.json` (language named), `results-auto.json` (language detected) and `results-cleanup.json` (LLM pass). Every figure below comes from those files, except the llama-server load time and memory figures in §4, which were measured by hand. The recordings and the models are not kept. The scripts expect the layout of `target\spike-voice\`: runtime and models next to `scripts\`, recordings in `audio\`.

Machine: AMD Ryzen 9 7950X3D (16 cores, 32 threads), 63 GB RAM, Windows 11. All runs are CPU only, with 8 threads unless stated otherwise. Audio: 7 phrases read by the owner (2 Spanish, 2 English, 3 Spanish mixed with technical English) plus 1 free dictation, recorded on the owner's microphone at 16 kHz. Accuracy is word error rate (WER) against the read text, with case and punctuation ignored. Seven short clips from one speaker show direction, not a benchmark.

## 1. Components

| Piece | Choice | Licence | Notes |
|---|---|---|---|
| ASR runtime | [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) 0.4.0 | MIT (ggml, miniz: MIT) | C API with push-PCM streaming (`stream_begin` / `feed` / `finalize`), an append-only `committed_text` and a volatile `tentative_text`. Prebuilt Windows CPU+Vulkan DLL. Python, TypeScript, Rust and Swift bindings |
| Live model | NVIDIA Nemotron 3.5 ASR Streaming 0.6B, GGUF Q8_0 (751 MB) | OpenMDW-1.1 (permissive: keep the licence and notices, no use restrictions) | Cache-aware streaming, 32 locales including `es-US` and `en-US`, auto language detection when no language is passed, native punctuation |
| Final model | NVIDIA Parakeet TDT 0.6B v3, GGUF Q8_0 (740 MB) | CC-BY-4.0 (attribution) | Offline only, 25 European languages, auto-detected |
| Polish model | Qwen3.5-2B-Instruct, GGUF Q4_K_M (1.28 GB), via llama.cpp b11669 | Apache-2.0 / MIT | Run with thinking off and temperature 0 |

Neither ASR model supports vocabulary biasing: transcribe.cpp ignores the `vocabulary` argument for both. Technical terms can only be fixed afterwards.

## 2. Live text (Nemotron streaming)

Audio fed in 160 ms blocks, as a microphone would deliver it. `R` is the trained lookahead (0, 3 or 6 frames of 80 ms).

| Setting | Text refresh | Compute per 160 ms block, mean / p95 | First word after speech starts | Mean WER of the live text |
|---|---|---|---|---|
| R=0 | 160 ms | 65-74 / 70-84 ms | 0.7-1.2 s | 15.2 % |
| **R=3** | **320 ms** | **23 / 50 ms** | **0.8-1.3 s** | **13.5 %** |
| R=6 | 560-640 ms | 16 / 57-65 ms | 0.7-1.3 s | 10.6 % |

The first-word figures cover 6 of the 8 clips. In `es1` and `free1` the onset detector fired 3-7 s before the first word appeared (cause not checked).

- All settings stay well inside real time (160 ms budget) on 4 threads as on 8.
- `committed_text` is append-only by API contract, so within the live phase it never flickers. That is guaranteed, not measured.
- The live text is still a draft. On release the final pass replaces it wholesale. In `mix1`, "World Tree … en Maine" became "worktree … en main". Text the user saw as committed will change at release, so the UI needs a deliberate swap animation for that moment. Treating only the tentative tail as provisional is not enough.
- R=3 is the best balance: about three times cheaper than R=0 and fast enough to feel live. Its lower accuracy does not matter because the final pass replaces it.
- Auto-detection performs about as well as naming the language (`es-US` / `en-US`). Live R=3: 14.4 % against 13.5 %. Offline Nemotron: 9.8 % against 11.4 %. The app can leave detection on and skip a language setting.

## 3. Final pass on release

Whole utterance, 7-14 s of audio.

| Model | Mean WER | Time after release (8 threads) |
|---|---|---|
| Nemotron, offline (R=13) | 11.4 % | 0.34-0.85 s |
| **Parakeet v3** | **8.0 %** | **0.26-0.72 s** |

Parakeet wins on Spanish and on code-switching: `mix1` 0 % against 35 % (Nemotron heard "World Tree", "clip on", "as commit en Maine"). Nemotron was better on two clips: `en1` ("session" against Parakeet's "station") and `mix2`, where Parakeet wrote "Settings.jon" and "Floer". A second model is justified by `mix1` alone: running one model would save about 1.1 GB of RAM and a download, but it would lose most of the accuracy on mixed dictation, which is the main use.

Load time is about 0.5-0.75 s per model and memory about 1.1 GB per model.

## 4. LLM polish

Input: the final ASR text. Prompt: fix misheard technical terms, dictated file names, punctuation and case, and change nothing else. The glossary is 42 project terms of the kind that can be built from the repository (file names, crate names, tools), deliberately broader than the test phrases.

| Model (Q4_K_M) | Parakeet WER, no glossary | Parakeet WER, with glossary | Time, mean / max |
|---|---|---|---|
| Qwen3.5-0.8B | 8.0 → 20.5 % (made it worse) | 8.0 → 7.2 % | 0.50 / 0.55 s |
| **Qwen3.5-2B** | 8.0 → 7.2 % | **8.0 → 3.8 %** | **0.95 / 1.15 s** (4.0 s on `free1`, see below) |
| Qwen3.5-4B | 8.0 → 8.0 % | 8.0 → 3.8 % | 2.14 / 2.38 s |

Time is measured with the server warm and the prompt cached. Starting llama-server and loading the model took 1.3 s for 0.8B and 2B and 2.4 s for 4B. With the 2B model loaded, the server's RSS was 1,954 MiB (1,196 MiB private).

- **The whole glossary gain comes from one clip.** With the 2B and 4B models, `mix2` went from 35.3 % to 5.9 % ("Settings.jon" → `settings.json`, "hotReload" → "hot reload") and every other clip stayed the same. "2B matches 4B" rests on that same clip. The glossary was broader than the test phrases, but it contained their terms verbatim ("session manager", "host", "hot reload", "file watcher", "payload"). A glossary built from the repository would plausibly hold `settings.json`, maybe "hot reload", and probably not the rest. Treat the gain as promising and unproven.
- Without a glossary the LLM gains almost nothing, and at 0.8B it makes things worse.
- Acoustic errors stay: "station manager", "house" for "host", "Floer" for "Flutter". The LLM cannot guess a word the glossary does not suggest and the sentence does not imply.
- The 2B model failed twice and needs guards:
  - On `free1` (no reference text) it echoed the whole prompt, glossary included, and took 4.0 s. That is the real worst case.
  - On `mix1` it wrapped words in Markdown backticks.

  The app must cap `max_tokens` to the input length plus a margin, enforce a hard timeout, strip Markdown, and reject any output that is much longer than its input or too far from it in edit distance. In each of those cases it keeps the ASR text.

## 5. Recommended pipeline

1. **While the key is held:** Nemotron streaming at R=3. A draft refreshed every 320 ms.
2. **On release:** Parakeet v3 on the whole utterance, after about 0.4 s. The draft is swapped for the final text with an animation on the words that change.
3. **Then, optional:** Qwen3.5-2B with a glossary built from the project, after about 1 s more, behind the guards in §4 (timeout, token cap, fallback to the ASR text). The UI again animates only the words that change. Whether to turn it on by default depends on a glossary test against real repository terms.

The pipeline ends at the composer's text field, so it works the same for any agent.

**Languages.** Parakeet covers 25 European languages. For the other languages Nemotron supports (Chinese, Japanese, Korean, Hindi, Arabic, Turkish, Vietnamese), the final pass falls back to Nemotron offline, using the language Nemotron detected.

**Memory and loading.** While dictation is active, the two ASR models take about 2.2 GB, and the polish server about 2.0 GB RSS more (1.2 GB private). Loading takes about 0.5-0.75 s for each ASR model and 1.3 s for the polish server. Models can be loaded at the first dictation and dropped after a quiet period, which keeps idle memory and the idle-CPU gate intact. The first dictation then waits about 1.5 s for loading. Preloading when the composer gains focus would hide that wait. First use downloads about 2.8 GB.

## 6. Open points for the design

- **Two ggml copies in one process.** transcribe.cpp and llama.cpp each ship their own ggml. Linking both into `argozd` may clash. Options: run the polish in `llama-server` as a child process (as this spike did), or use one shared ggml build. To be decided in the design.
- **Rust integration.** transcribe.cpp has Rust bindings in its repository. This spike measured through the Python binding over the same C library, so the Rust path is not yet tested.
- **Microphone capture** in the service (for example `cpal`), the hotkey and the push-to-talk vs toggle modes were not measured.
- **The model download** (where, when and with what progress UI) is a design question.
- **Vulkan GPU** was detected (Radeon RX 7900 XTX) but not measured. CPU is already fast enough, so the GPU is optional.

## 7. Method notes

- Downloads: svipall stores responses as text and corrupted a binary download (33.6 MB written for an 18.0 MB file), so binaries and models were fetched with `curl`. Every SHA-256 was checked against the digest that GitHub or Hugging Face publishes.
- Nemotron takes auto-detection as "no language". The string `"auto"` is rejected.
- Live-text latency is measured from the first block above the noise floor to the first non-empty text. It includes the model's first-chunk buffering.
