# Dictation on a CPU: what makes it fast (2026-12-01)

- **Question:** how fast can Tiro be on a computer without a discrete GPU, and which models
  and settings get it there, without losing accuracy in Spanish and English?
- **Answer:** on four laptop-like cores, a dictation of 80 s now has its final text 0.5 s
  after the stop and its polish 8.6 s after it; one of 11 s, 0.6 s and 1.7 s. The gains came
  from how the models are run, not from other models: the final pass is made in pieces of
  20 s while the owner speaks, the polish server keeps the instructions it has read on disk,
  llama.cpp b12904 reads a prompt 65 % faster than b11669, and every engine takes the threads
  the machine has. Of 24 polish models and 20 speech models tried, only one replaced what was
  there: Parakeet Ultra at Q5_K_M for the final pass. Gemma 4 E4B with its MTP head stays the
  polish model: nothing as exact is as fast on a CPU.
- **Evidence:** [`cpu-speed-data/`](cpu-speed-data/): the scripts as they ran, the candidates
  (`candidates.json`) and the tables (`matrix-*.tsv`). The harnesses are examples of
  `tiro-engine`: `improve_bench` (polish), `asr_bench` (speech) and the worker itself with a
  recording played as the microphone (`e2e.py`).

## Setup

- A Ryzen 9 7950X3D with a Radeon RX 7900 XTX, Windows 11. "Four cores" is the process kept
  to four cores and their eight threads of the second CCD (`start /affinity FF0000`) with the
  AVX-512 backends removed from both runtimes, to stand for a laptop; "eight cores" is
  `FFFF0000`. A real laptop was not measured: these figures order the options, and a laptop's
  own are likely slower by its clock and its memory.
- Polish quality: the 186 cases of [the improve benchmark](2026-11-improve-bench.md), scored
  by its `score.py`. Tiro's prompt scores 174 or 175 with Gemma 4 E4B (it scored 178 as
  Argoz's, with the wording of then).
- Polish speed: 16 of those cases in an order that changes form often (short, medium, long,
  typed), which is the worst case for the prompt cache. Each figure is the second run of a
  server started twice, unless it says "first".
- Speech: 12 Spanish recordings of Multilingual LibriSpeech and 12 English ones of
  LibriSpeech (2 to 28 s, read aloud, with their texts), and 6 long ones made by joining them
  (45 to 183 s). The word error rate ignores case and punctuation. Read differences of half a
  point as noise: a language's short set is about 500 words.
- Not measured: dictations that mix Spanish and English, which have no public recordings.

## The polish

Where the time went, before (b11669, 16 texts, four cores, 8 threads as the worker chose):
75 s, of which 45 s reading 3 792 prompt tokens at 85 a second and 30 s writing 1 161 tokens
at 38 a second. Reading was most of it, and 60 % of what was read was the instructions again:
the form's block comes after the part every text shares, so a text of another form than the
last made the server read up to 500 tokens more.

| Change | 16 texts | Median short / medium / long | Server reads the instructions in |
|---|---|---|---|
| Before (b11669, 8 threads) | 75.3 s | 1.3 / 4.4 / 11.3 s | 12.8 s, at every start |
| Instructions kept on disk | 55.0 s | 1.3 / 3.6 / 9.8 s | 0.05 s (12.4 s the first time ever) |
| llama.cpp b12904 | 44.0 s | 1.0 / 3.0 / 7.0 s | 0.05 s (7.2 s the first time ever) |

- **Instructions kept on disk.** The server reads the part of the system message every text
  of a form shares, exactly up to where it ends (`/apply-template`, then `/completion` with
  nothing to write), and saves its slot (`/slots/0?action=save`). A later server, or the same
  one before a text of another form, restores the file in 0.05 to 0.1 s. A file is 79 to
  103 MB, one per form in use and one for dictated changes; they are kept on a CPU only (a
  GPU reads the instructions in half a second). The 186 cases score the same with it (174).
- **llama.cpp b12904** reads 126 to 145 tokens a second where b11669 read 77 to 87; writing
  is as fast. The 186 cases score the same on the CPU (174) and 175 on the GPU.
- **Threads.** On four cores, 8 threads beat 4 (75 s against 90 s). On eight cores, 16 beat 8
  (35.7 s against 41.3 s). On sixteen cores, 32 lost to 16 (33.7 s against 30.1 s). So: the
  CPUs the process may use, 16 at most.
- **Speculation.** The MTP head alone with its default draft of 3 tokens is the fastest
  (38.6 tokens a second). A draft of 2 gave 23.0 and of 4, 34.2. N-gram copies of the prompt
  ahead of it lost: `ngram-simple` 31.6, `ngram-map-k` 34.2, `ngram-mod` 33.1.
- **What changed nothing or lost:** `--swa-full` (the server read 73 % more tokens),
  `--cache-ram 0` and a context of 4 096 (the same speed and the same memory: 5.9 GB in RAM,
  3.1 GB of its own).

### Polish models

Quality on the GPU (the 186 cases; "refused" counts answers the guards threw out), speed on
the GPU (median short / medium / long) and on four cores (the 16 texts).

| Model (Q4_K_M unless said) | Size | Passes | Refused | GPU, ms | Four cores, 16 texts |
|---|---|---|---|---|---|
| Gemma 4 12B QAT + MTP | 6.7 GB | 180 | 0 | 591 / 989 / 1903 | not run |
| **Gemma 4 E4B + MTP** (kept) | 5.0 GB | 175 | 0 | 132 / 416 / 973 | 44.0 s |
| Gemma 4 E4B Q4_0 + MTP | 4.8 GB | 175 | 0 | 122 / 390 / 975 | 50.6 s |
| Gemma 4 E4B QAT (UD-Q4_K_XL) + MTP | 4.2 GB | 173 | 0 | 119 / 355 / 999 | 52.7 s |
| Qwen3.5-9B | 5.7 GB | 167 | 2 | 305 / 1033 / 2411 | not run |
| Gemma 3n E4B | 4.5 GB | 162 | 5 | 219 / 843 / 2385 | 88.6 s |
| Gemma 4 E2B QAT + MTP | 2.6 GB | 156 | 2 | 84 / 341 / 902 | not run |
| Gemma 4 E2B + MTP | 3.1 GB | 155 | 3 | 82 / 296 / 809 | 24.4 s |
| Gemma 3n E2B | 3.0 GB | 155 | 7 | 167 / 617 / 1755 | 52.5 s |
| Gemma 3 4B QAT | 2.5 GB | 154 | 5 | 227 / 607 / 1569 | 85.4 s |
| Qwen3.5-4B | 2.7 GB | 150 | 7 | 260 / 811 / 2262 | 92.5 s |
| SmolLM3-3B | 1.9 GB | 142 | 20 | 92 / 408 / 1206 | 93.9 s |
| Granite 4.0 micro | 2.1 GB | 132 | 21 | 109 / 438 / 1402 | 106.6 s |
| Gemma 4 E4B QAT "mobile" (UD-Q2_K_XL) + MTP | 3.2 GB | 132 | 31 | 139 / 463 / 1746 | 81.1 s |
| Qwen3.5-2B | 1.3 GB | 130 | 13 | 125 / 377 / 1043 | 39.3 s |
| Granite 4.0 1B | 1.0 GB | 121 | 22 | 71 / 311 / 1185 | 42.5 s |
| Ministral 3 3B | 2.1 GB | 120 | 31 | 101 / 429 / 1773 | 100.0 s |
| Gemma 3 1B | 0.8 GB | 114 | 12 | 80 / 272 / 742 | 28.3 s |
| Llama 3.2 3B | 2.0 GB | 110 | 43 | 88 / 367 / 1680 | 85.7 s |
| Qwen3.5-0.8B | 0.5 GB | 110 | 30 | 105 / 284 / 782 | 23.2 s |
| LFM2.5-1.2B | 0.7 GB | 104 | 95 | 47 / 197 / 219 | 16.6 s |
| Gemma 3 270M | 0.3 GB | 102 | 164 | 27 / 32 / 41 | 2.6 s |
| Phi-4-mini | 2.5 GB | 100 | 41 | 102 / 385 / 1789 | 108.5 s |
| LFM2.5-350M | 0.2 GB | 90 | 119 | 33 / 78 / 112 | 6.7 s |

- The MTP head is what keeps Gemma 4 E4B on a CPU: with it, it writes 38 tokens a second,
  where the models of 3 B without one write 17 to 21. It is twice as fast there as models
  half its size, and more exact than all of them.
- The smaller a model, the more it leaves fillers and corrections in ("filler" and "repair"
  cases: E2B 7 and 10 of 10 and 16, where E4B has 10 and 15) or answers what was dictated
  (the refused column). A model that scores low with many refusals returns the text as it
  came: fast, and no polish.
- Quantization: Q4_0 is as exact as Q4_K_M and slower on the CPU; the QAT file is 15 %
  smaller, as exact within two cases, and 17 % slower on the CPU; the "mobile" QAT is not
  usable.
- Gemma 4 12B QAT is the one model that polishes better (all 16 corrections, all 10
  fillers), at twice the time on a GPU and 7 GB of it. It would be a choice for owners with
  a GPU; it is not shipped.

## The speech

- **A language named to Parakeet changes nothing.** 48 passes with "es" or "en" named, on
  the 24 recordings, wrote the text of the pass without one. The second pass the pipeline
  made when the final text read as another language than the live one could only cost time;
  it is gone.
- **Parakeet over a long recording drifts into English and drops what was said.** Given
  whole, the Spanish long recordings came out 38 % wrong on transcribe.cpp 0.5.2 (43 % on
  0.4.0), one of them as "And the almas, buscando algún alivio…". In pieces of 30 s, 9 to
  34 %. In pieces of 20 s, each cut at the quietest moment of its last five seconds, 8.3 %,
  and 5.0 % with Parakeet Ultra. So the final pass is made in pieces of 20 s at most, on a
  thread of its own, each as soon as two seconds follow it: a stop waits for the last piece.
- **transcribe.cpp 0.5.2** maps the models from their files: both speech models take 1.3 GB
  of the process's own memory where they took 2.9 GB, Parakeet loads in 0.19 s where it took
  0.65 s, a block of the live stream takes 21 ms where it took 26 ms. The texts are the same.
- **Threads.** The final pass on four cores: 15 times real time with 4 threads, 19 with 8.
  On eight cores: 22 with 8, 32 with 16. On sixteen: 43 with 16, 7 with 32. With 16 threads
  asked of 8 CPUs, 2.4: more threads than CPUs is the one setting that breaks it, so the
  count is of the CPUs the process is allowed. Two background loads on the same four cores
  left 8 threads at 22. The live stream keeps 8 at most: with 16 its slowest block took
  230 ms where it took 83 ms.

### Speech models

All through transcribe.cpp 0.5.2, as the final pass. Words wrong in %, with the recording's
language named to the model where that differs ("named"); speed in times real time on the
GPU and on four cores. Q8_0 unless said.

| Model | Size | Spanish short / long | English short / long | GPU | Four cores |
|---|---|---|---|---|---|
| Parakeet TDT 0.6B v3 (before) | 740 MB | 6.1 / 8.3 | 1.4 / 1.4 | 211 | 19 |
| Parakeet Ultra | 740 MB | 5.0 / 5.1 | 1.4 / 1.1 | 213 | 19 |
| **Parakeet Ultra Q5_K_M** (now) | 550 MB | 4.6 / 5.0 | 1.4 / 1.1 | 214 | 23 |
| Parakeet Ultra Q4_K_M | 486 MB | 5.5 / 5.5 | 1.1 / 1.1 | 213 | 23 |
| Orukeet | 740 MB | 5.9 / 8.9 | 1.1 / 1.1 | 217 | 19 |
| Cohere Transcribe Q4_K_M | 1.6 GB | 4.2 / 5.9, named 3.6 / 4.0 | 0.4 / 0.7 | 94 | 6.8 |
| Canary 1B v2 | 1.1 GB | named 4.8 / 4.6 | 1.8 / 2.5 | 106 | 10 |
| Canary 1B Flash | 1.0 GB | named 5.7 / 4.8 | 0.7 / 0.0 | 122 | 11 |
| Canary 180M Flash | 218 MB | named 4.8 / 6.0 | 7.0 / 1.4 | 157 | 26 |
| Voxtral Mini 4B Realtime Q4_K_M | 2.8 GB | 5.0 / 5.2 | 1.1 / 1.1 | 20 | 1.3 |
| Voxtral Mini 3B Q4_K_M | 3.0 GB | 5.9 / 6.7 | 2.1 / 1.1 | 32 | 1.5 |
| Granite Speech 4.1 2B Q4_K_M | 1.6 GB | 5.9 / 6.3 | 0.0 / 0.0 | 46 | 3.3 |
| Whisper large-v3-turbo | 886 MB | 6.7 / 5.8 | 2.5 / 1.6 | 80 | 2.4 |
| Qwen3-ASR 1.7B Q4_K_M | 1.3 GB | 9.0 / 10.5 | 0.7 / 0.9 | 52 | 4.5 |
| Whisper medium Q4_K_M | 504 MB | 9.2 / 9.3 | 1.8 / 1.4 | 59 | 3.9 |
| Qwen3-ASR 0.6B | 850 MB | 10.1 / 10.2 | 2.1 / 1.4 | 70 | 7.0 |
| Whisper small | 270 MB | 10.5 / 9.4 | 2.8 / 4.1 | 107 | 8.5 |
| Granite Speech 5.0 470M TurboCTC | 506 MB | no Spanish | 3.2 / 2.8 | 442 | 24 |
| Parakeet Unified 0.6B (English) | 731 MB | no Spanish | 0.4 / 0.4 | 213 | 20 |
| Parakeet TDT-CTC 110M (English) | 135 MB | no Spanish | 3.2 / 3.9 | 401 | 77 |

- Canary writes English for Spanish unless the language is named; Parakeet finds it alone.
- Parakeet Ultra at Q5_K_M is as exact as at Q8_0 and a fifth faster on the CPU. At Q4_K_M
  it loses half a point in Spanish.
- Cohere Transcribe is the most exact (about a point less in each language) at a third of
  Parakeet's speed on a CPU and twice its size; on a GPU it is still 94 times real time. It
  would be a choice for owners with a GPU; it is not shipped.
- Nemotron, the live model, stays at Q8_0: at Q6_K and Q5_K_M its live text was worse in
  Spanish (7.8 and 8.0 % against 6.9 %) and no faster. No other streaming model that
  transcribe.cpp loads knows Spanish.

## End to end

The worker with its real engines and a recording played as the microphone, a stop sent when
it ends. Four cores, no GPU; the second dictation of the process ("cold" is the first).

| Dictation | Final text after the stop | Polished text after the stop |
|---|---|---|
| 80 s, Spanish | 0.5 s | 8.6 s (cold 10.3 s) |
| 11 s, Spanish | 0.6 s | 1.7 s (cold 2.2 s) |
| 80 s, on the GPU | 0.2 s | 1.5 s (cold 2.2 s) |

The worker of before was not run end to end. By the figures above, the same 80 s took it a
final pass of 5.6 s over the whole audio (measured: on this recording 10 % of the words
wrong; on the longer ones, half), then a polish that read 500 tokens at 85 a second and
wrote 250 at 38: about 18 s after the stop. A stop that came while the polish server was
starting also waited for it before the final pass began; now the final pass runs meanwhile.

## The quality level, on the GPU

`--quality best` with its files installed (Cohere Transcribe for the final pass of a
dictation the live text names as Spanish or English, Gemma 4 12B QAT and its MTP head for
the polish), a recording of 16 s in Spanish, the Radeon RX 7900 XTX:

| Level | Final text after the stop | Polished text after the stop |
|---|---|---|
| Quality | 0.25 s | 0.68 s (cold 1.04 s) |
| Fast | 0.16 s | 0.37 s (cold 1.12 s) |

49 dictations in a row at the quality level, seven of them the first of their process, had
their final text 0.24 to 0.26 s after the stop.

## Another program on every CPU

A first dictation of the quality level once took four minutes. It was not the level: the
CPUs were taken by another program, and the live model is the same at both levels. Measured with 32 busy
processes on the 32 logical CPUs (`hog.py`, `busy.ps1`), one dictation of 16 s, the final
pass on the GPU, no polish; "live model" is the time its 101 blocks took in all:

| CPUs | Worker's priority | Live threads | Live model | Final text after the stop |
|---|---|---|---|---|
| idle | normal | 8 | 1.5 s | 0.25 s |
| idle | normal | 4 | 1.8 s | 0.25 s |
| idle | normal | 2 | 2.7 s | 0.28 s |
| idle | normal | 1 | 4.7 s | 0.35 s |
| busy | normal | 8, 4 or 2 | not done | none in 300 s |
| busy | normal | 1 | 34.3 s | 24.5 s |
| busy | above normal | 8 | 10.2 s | 0.37 s |
| busy | above normal | 4 | 11.2 s | 1.19 s |
| busy | above normal | 2 | 19.9 s | 13.8 s |
| busy | high | 8 | 9.0 s | 0.33 s |

The priority in those rows was given as the worker was started. Two more runs with 8
threads gave a live model of 17.0 and 17.5 s and the text 5.1 and 1.9 s after the stop. The
worker now raises itself to above normal as it starts; two runs of that gave the text 25.8
and 12.4 s after the stop (the live model's time was not recorded). So the text comes, and
late: the threads of the speech runtime wait for each other in a loop at every step, and
the runtime gives no other way to wait.

## Beside another program

What a dictation takes from a program that works at the same time, and that program from
the dictation. `other.py` is the other program: one process that does 3 ms of work every
16 ms, as a program someone is using draws its frames, and busy processes on a quarter of
the CPUs ("at work") or on every one. The worker and the other program are cut down to the
same cores (2, 4, 6 or 8 of this computer, by affinity).

**The speech models** (`speech_beside.py`: two dictations of 45 s, no polish). They run
above normal priority with a thread on every CPU, and their threads wait for each other in
a loop: one thread that loses its CPU to the other program holds all the others.

| Cores | Speech threads | Final text after the stop, other program at work | Work it got done | Its frames late (longest) | Final text, program only in use | Its frames late (longest) |
|---|---|---|---|---|---|---|
| 2 | 4 | 1.05 and 1.01 s | 77 % | 6.6 % (0.25 s) | 1.08 and 0.82 s | 6.7 % (0.23 s) |
| 2 | 3 | 1.03 and 1.03 s | 85 % | 0.9 % (0.20 s) | 0.90 and 0.91 s | 0.8 % (0.17 s) |
| 4 | 8 | 1.45 and 7.47 s | 50 % | 36.2 % (0.54 s) | 0.51 and 0.47 s | 6.0 % (0.49 s) |
| 4 | 6 | 0.62 and 0.66 s | 88 % | 3.6 % (0.16 s) | 0.55 and 0.55 s | 0.2 % (0.11 s) |
| 6 | 12 | 2.06 and 2.66 s | 95 % | 2.2 % (0.42 s) | 0.41 and 0.42 s | 0.5 % (0.31 s) |
| 6 | 10 | 0.65 and 0.63 s | 100 % | 1.2 % (0.21 s) | 0.43 and 0.42 s | 0.2 % (0.22 s) |
| 8 | 16 | 2.97 and 2.66 s | 90 % | 3.0 % (1.36 s) | 0.36 and 0.34 s | 0.4 % (0.45 s) |
| 8 | 14 | 2.30 and 0.96 s | 107 % | 0.6 % (0.62 s) | 0.36 and 0.35 s | 0.1 % (0.18 s) |

Other runs of the rows with a thread on every CPU gave the final text 6.7 and 17.7 s after
the stop on four cores and 23.2 s on eight. One CPU left in place of two is in between:
0.95 and 1.13 s on four cores with 7 threads, 1.57 and 2.50 s on eight with 15. On twelve
and sixteen cores the count is 16 either way. With busy processes on every CPU of four
cores, the text came 52.9 and 58.1 s after the stop with 8 threads, 1.6 and 10.2 s with 6.
A dictation of 16 s alone on four cores: 0.87 and 0.82 s with 8 threads, 0.96 and 0.89 s
with 6. So the speech models leave two CPUs (`transcribe::speech_threads_of`).

**The polish** (`cores_bench.py`: two short texts, a medium and a long one, in seconds, the
median of three runs). It runs at normal priority, so the other program gets its share:

| Cores | Polish threads | Alone | Beside a program in use | Its frames late |
|---|---|---|---|---|
| 2 | 4 | 19.4 s | 20.9 s | 5.5 % |
| 2 | 3 | 23.3 s | 23.9 s | none |
| 4 | 8 | 12.3 s | 12.6 s | 1.6 % |
| 4 | 7 | 12.1 s | 12.2 s | none |
| 4 | 6 | 11.5 s | 11.9 s | none |
| 6 | 12 | 9.5 s | 9.6 s | 0.6 % |
| 6 | 11 | 9.7 s | 9.7 s | none |
| 6 | 10 | 11.0 s | 11.1 s | none |
| 8 | 16 | 8.7 s | 8.9 s | 0.8 % |
| 8 | 15 | 9.3 s | 9.2 s | none |
| 8 | 14 | 9.0 s | 9.0 s | none |

The frames that come late are 8 to 11 ms late at the 95th percentile and 25 ms at worst,
for the seconds a polish lasts. No count of threads is better on every computer (two fewer
are 7 % faster on four cores and 16 % slower on six, on either half of the processor), so
the polish keeps every CPU. Above normal priority with every CPU, the frames of the program
in use came 119 to 248 ms late at the 95th percentile; below normal changed nothing.

## What is left

- With another program on every CPU the live model is 6 to 20 times slower even above normal
  priority. The polish, at normal priority, wrote none of the four texts in 60 s there, with
  4, 8 or 16 threads on 4, 8 and 16 cores. Above normal it wrote them in 15 to 40 s, and the
  other program got 25 to 80 % of its work done meanwhile: a choice between the two, not
  made here.

- The polish writes as many tokens as were said, at 38 a second on four cores: 250 tokens
  for 80 s of speech. Only a smaller model writes them sooner, and none of those tried
  polishes as E4B does. Gemma 4 E2B is twice as fast and fails 20 cases more; trained on
  Tiro's own cases it may not. That is the one way found to halve the 8.6 s.
- A real laptop, on battery, and one with 8 GB of RAM: not measured.
- Recordings of the owner's own dictations, Spanish with English terms above all: none of
  the accuracy figures here is of that speech.

## How to run it

```text
cargo build --release -p tiro-engine --example improve_bench --example asr_bench
# polish: a llama-server with any arguments, the cases, a results file score.py reads
target\release\examples\improve_bench <llama-server.exe> improve-bench-data\cases.json out.json
    [--only id,id] [--keep <folder>] -- -m <model.gguf> -c 8192 -np 1 --device none -t 8
    --spec-type draft-mtp -md <mtp.gguf> [--slot-save-path <folder>/]
# speech: a folder of WAV files with refs.json
target\release\examples\asr_bench <transcribe dir> <models dir> <audio dir> [--final <file.gguf>]
    [--segment 20] [--gpu] [--final-only] [--threads N]
```

`cpu-speed-data/fetch_audio.py` downloads the recordings; `matrix.py` and `matrix_asr.py` run
every candidate of `candidates.json`; `e2e.py` drives the worker (built with
`--features testing`) with a recording as the microphone. `other.py` is the program beside
which `speech_beside.py` (a dictation) and `cores_bench.py` (the polish) are measured.
