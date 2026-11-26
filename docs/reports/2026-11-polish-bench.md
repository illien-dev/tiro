# Dictation polish: which local model (2026-11-08)

- **Question:** which model can turn a dictation into the text the owner would have typed, the
  way Wispr Flow does (punctuation, filler words and self-corrections out, misheard terms
  fixed, enumerations as lists, paragraphs), fast enough to feel immediate on a CPU without a
  GPU?
- **Answer:** Gemma 4 E4B-it (Q4_K_M, Apache-2.0) with its MTP drafting head. It was the only
  model that cleaned every kind of dictation without answering or translating it. With the MTP
  head it writes a one-line prompt in about 1 s, a paragraph in about 3 s and a long message in
  about 10 s, and shows its first words in 0.5-1 s when streamed. Qwen3.5-2B, the model it
  replaces, kept fillers, self-corrections and repetitions, and answered an order with code.
- **Evidence:** [`polish-bench-data/`](polish-bench-data/) holds the script (`bench.py`), the
  12 dictations (`inputs.json`), the guard calibration (`calib.py`), and every output with its
  timings (`results/*.json`; the `v2-` runs use the final prompt).

## Setup

- llama.cpp b11669 `llama-server`, the build Argoz ships, with the AVX-512 and Zen 4 CPU
  backends removed so that it ran on the AVX2 one, and `-t 4`, to stand for a typical
  laptop. The machine is a Ryzen 9 7950X3D; a mid-range laptop is likely 1.5-2 times slower.
- Thinking off, temperature 0, the system prompt cached (`cache_prompt`), one warm-up request.
- The same prompt for every model (the one in `crates/argoz-voice/src/polish.rs`), the
  transcript between `<dictado>` tags.
- 12 dictations written as the final ASR text comes out: short orders, a question and an order
  addressed to the agent (the polish must not answer them), announced and unannounced
  enumerations, a self-correction with fillers, a Spanish-English mix with misheard terms,
  redundancy, an English one, and the owner's own long message.
- Timings vary by about 20 % between runs on this machine; read them as orders of magnitude.

## Results (final prompt)

Median wall time per request. "Short": the five one-line dictations; "paragraph": the four
enumerations and cleanups plus the mix; "long": the owner's 180-word message.

| Model | Short | Paragraph | Long | RSS (private) | Licence | Quality |
|---|---|---|---|---|---|---|
| Qwen3.5-2B | 0.7 s | 3.3 s | 4.3 s | 2.0 GB (1.2) | Apache-2.0 | Keeps fillers, self-corrections and repetitions; answered the order with code (first prompt) and the long message |
| Gemma 4 E2B + MTP | 0.6 s | 1.3 s | 5.2 s | 3.0 GB (1.7) | Apache-2.0 | Cleans well, never answered; translated English into Spanish, no list without "first, second" |
| **Gemma 4 E4B + MTP** | **0.9 s** | **2.8 s** | **10 s** | **5.7 GB (2.9)** | **Apache-2.0** | **Lists unannounced enumerations, keeps English, trims redundancy, paragraphs; never answered** |
| Gemma 4 E4B | 1.6 s | 4.7 s | 17 s | 5.5 GB (2.7) | Apache-2.0 | Same text as with MTP |
| Qwen3.5-4B | 1.7 s | 3.3 s | 20 s | 4.4 GB (2.3) | Apache-2.0 | Condenses most, but changes the tone ("Por favor", impersonal voice) |

Dropped after the first prompt: Granite 4.2 3B (answered the dictation and the long message),
LFM2.5-1.2B (rewrote or answered almost every one), LFM2.5-8B-A1B (wrote nothing: its whole
budget went to hidden reasoning; it also reprocesses the system prompt on every request,
about 3 s), LFM3-1.7B (does not load in b11669). The LFM models are under the LFM 1.0 licence,
not Apache-2.0.

## Speed levers

- **MTP drafting** (`--spec-type draft-mtp -md mtp-gemma-4-E4B-it.gguf`, 99 MB): the same
  output, 1.6x faster on E2B and 1.7x on E4B; 72 % of the drafted tokens accepted on E2B.
- **N-gram lookup drafting** (`--spec-type ngram-simple`, n = 3, m = 16) on Qwen3.5-2B: faster
  only where the output copies the input word for word, slower elsewhere (the long message
  went from 6.6 s to 10.3 s). Not used.
- **Streaming** does not shorten the work but moves what the owner waits for to the first
  words: prompt processing of the transcript, 0.2-1.5 s.
- **A discrete GPU** (added 2026-11-15): the Vulkan build of the same release
  (`llama-b11669-bin-win-vulkan-x64.zip`), `-ngl 99 --device <the discrete GPU>`, the MTP head
  on it too, on an RX 7900 XTX beside the 7950X3D's integrated GPU, against the CPU build at
  `-t 8`: short 670 ms -> 170 ms, paragraph 2.0 s -> 0.35 s, long 7.7 s -> 1.1 s; the load is
  about 5 s either way (13 s the first time, while the GPU's shaders are compiled). Without
  `--device` the model is split onto the integrated GPU too and runs 20-30 % slower, so the
  server picks the first Vulkan device that does not share the system's memory (`uma: 0` in
  `llama-server --verbose --list-devices`) and stays on the CPU with none (`llama.rs`). The
  outputs matched the CPU's in 9 of 12 and differed in 3 by a word or a sentence split.

## Guards

The guards in `polish.rs` were set on these outputs (`calib.py`). The share of an output's
words (runs of letters and digits, so `settings.json` counts as `settings` and `json`; four
letters or more) close to a word the owner said, or part of one, was 0.78 or more for every accepted polish,
and 0.57 or less for every translation and answer, so the threshold is 0.65. Accepted polishes
were 0.57-1.02 times the input's length; the bounds are 0.3 and 1.3 (plus 24 characters for
the list markers a short input gains).

## Not settled

- No model turns "WhisperFlow" into "Wispr Flow": a name the sentence does not imply needs the
  glossary.
- Memory: about 8 GB with the ASR models while both are warm, heavy on an 8 GB machine.
- Timings come from one fast desktop; a run on a mid-range laptop would confirm them.
