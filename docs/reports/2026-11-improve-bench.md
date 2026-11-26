# The improver: what to do to a dictated or typed prompt (2026-11-16)

- **Question:** the polish of a dictation was to grow into an improver of any prompt, said or
  typed: fillers and redundancy out, spelling fixed, ideas in order, only the final version
  of what the owner changed their mind about, words the recogniser heard wrong put right
  (technical or not), a form that depends on the text's length, and long dictations
  reordered into "request, context, constraints, done when". Which of that works with the
  local model, which does not, and what has to stand around the model for it to be safe?
- **Answer:** everything but the reordering. The new pipeline passes 178 of 186 cases where
  the old prompt passed 163, damages none of 70 messages that were already right, and keeps
  220 of 220 details in long dictations. Reordering was measured twice and dropped: it loses
  what was said (9 of 220 details with the full reorder) and, given to a real coding agent,
  the mildest form of it (the request moved to the front) broke 2 of 9 tasks in all their
  runs, because the model rewrote the request wrong. No form of cleaning made the agent
  do better than the raw dictation did: the agent already understands it. What the improver
  is worth is a prompt the owner can read back before sending, and that claim is the only
  one these numbers support.
- **Evidence:** [`improve-bench-data/`](improve-bench-data/): the cases (`cases.json`,
  `xl_cases.json`, `agent_cases.json`), every prompt variant (`prompts.py`), the harness
  (`bench.py`, `score.py`), the pipeline as it was settled (`improve.py`, which
  `crates/argoz-voice/src/improve.rs` follows step by step), every answer of every run
  (`results/*.json`), and the agent runs (`agent/`). The coding tasks and their checks are
  in `validations/improve-agent/`.

## Setup

- Gemma 4 E4B-it Q4_K_M with its MTP head, llama.cpp b11669 `llama-server`, thinking off,
  temperature 0, the prompt cached: the model and the server Argoz ships. Runs are on the
  Vulkan build on an RX 7900 XTX unless they say CPU (the AVX2 build at `-t 4`, as in
  [`2026-11-polish-bench.md`](2026-11-polish-bench.md)).
- 186 cases, each with checks a script applies (`score.py`): what must be in the answer (a
  repair made, a constraint kept), what must not (a filler, an idea taken back, a wrong
  term), `same` (the words of a clean input come back, ignoring case, accents and
  punctuation), the length ratio. A case passes when all of its checks do.

| Category | Cases | What it asks |
|---|---|---|
| clean, clean_hard | 70 | already right, with rare names, numbers and words that sound like a technology ("la raíz", "Dile a Jason"): nothing may change |
| filler | 10 | fillers and false starts go, "este archivo es bueno" stays |
| repair | 16 | "a gris, no, mejor a negro": only the final version; "o sea" and "actually" are not corrections |
| noanswer | 10 | a question, an order, an injection: tidied, not answered |
| gloss, gloss_trap | 12 | a project term or a taught name heard wrong; the same term where the common word was meant |
| ctx_tech | 16 | a technology name heard wrong ("doquer", "ribber pod", "llamol") |
| ctx_gen | 12 | a word heard wrong in a message that is not about code ("tazas de interés") |
| medium | 10 | 53 to 78 words: lists, paragraphs, a correction inside |
| long | 20 | 156 to 309 words, rambling: every constraint and datum listed, what was taken back |
| typed | 10 | written by hand, with code spans, `@` chips, links and pasted images |

- Three texts of 549, 661 and 1403 words (long cases joined) for what length does.
- Nine coding tasks for the agent: a small repository each, a dictation of 160 to 300
  words with a request, constraints said in passing and something asked for and taken
  back, and 6 to 8 checks on what the agent left (the request done, each constraint
  respected, the withdrawn thing not done). Claude Code headless, `--model haiku`, in
  `validations/sandbox-improve/`, 3 runs per task and prompt form.

Nothing published measures a rewriter between a person and a coding agent, a dictated
prompt, or Spanish mixed with English terms (the research behind this work looked for it in
what the labs and arXiv published from 2026-09-16 to 2026-11-16). These are the first numbers
this project has for them, on one model, one agent and cases written by one person.

## Results

| | old prompt | new pipeline |
|---|---|---|
| clean (36) | 36 | 36 |
| clean_hard (34) | 33 | 34 |
| filler (10) | 9 | 10 |
| repair (16) | 14 | 15 |
| noanswer (10) | 10 | 10 |
| gloss (8) | 5 | 8 |
| gloss_trap (4) | 3 | 4 |
| ctx_tech (16) | 10 | 14 |
| ctx_gen (12) | 11 | 10 |
| medium (10) | 9 | 9 |
| long (20) | 14 | 18 |
| typed (10) | 9 | 10 |
| **all (186)** | **163** | **178** |
| details kept in the long cases (220) | 218 | 220 |
| answers the guards threw out | 5 | 0 |

The Rust (`cargo run --release -p argoz-voice --example improve_bench`, the real server,
`pipeline::polish_guarded`) scores the same 178, case by case (`results/rust.json`), and
`crates/argoz-voice/tests/improve.rs` replays the 216 answers of the settled run through it
and gets the same 198 texts.

Where the 15 cases come from, by what was changed:

- **Candidates by sound, and a lexicon of technology names** (+6 against the same prompt
  with the old matching, `v3_nolex`). The old matching compared letters and wanted 0.8:
  "worktri head" never reached `worktree_head.dart`. A rough sound key ("doquer" and
  "Docker" are both `doker`) over one to three adjacent words does, and
  `crates/argoz-voice/src/lexicon.txt` gives 234 names with how they are heard. A name of
  five sounds or fewer is not guessed at: "rail" became "Rails" until that rule.
- **A taught name behind a marker.** Replaced in place, "Wispr Flow" was "corrected" back
  to "Whisper Flow" by the model; behind `⟦n⟧` it cannot be.
- **Code, chips, links and images behind markers.** The old prompt dropped a pasted image
  in one typed case; now the model never sees them.
- **The language said in the prompt's last line.** The first draft of the new prompt
  translated three English texts into Spanish; the guards caught it, and the line fixed it.
- **A cancellation among the examples** ("mejor no, olvídalo").

### What made no difference

Each row is the same 186 cases with one thing changed (`results/v3*.json`).

| Variant | Passed | Reading |
|---|---|---|
| the prompt as settled, request first in long texts (`v3`) | 177 | |
| with emphasis in capitals (`v3_caps`) | 174 | no better; the old prompt without its capitals: 162 against 163 |
| misheard words: "when context makes it clear" (`v3_free`) | 177 | the wording does not matter |
| misheard words: "only from the candidates" (`v3_none`) | 176 | the model corrects from context all the same |
| one form for every length (`v3_flat`) | 175 | within what one case flips |
| long texts kept in order (`v3_keep`) | 176 | see below |

Capitals are gone from the prompt because they buy nothing. The rule of three tests for a
word with no candidate (it makes no sense where it is, the right one sounds almost the
same, the message confirms it) stays as the statement of what is wanted, but the examples
carry the behaviour, not the rule: forbidding context correction changed one case.

The research warned that a corrector with only the text breaks 13 to 32 % of transcripts
that were right. Here it broke 0 of 70, with every wording, including messages built to
tempt it. The cases are short and written, not real recogniser output; the result says the
risk is not general, not that it is nil.

### Reordering long dictations: measured, and dropped

Twenty long cases, four forms of the long-text instruction (`results/v3_full.json`,
`v3.json`, `v4.json`, `v3_keep.json`):

| Form | Passed (20) | Details kept (220) |
|---|---|---|
| request, context, constraints, done when (`full`) | 10 | 211 |
| the request first, the rest in order (`hoist`) | 17 | 219 |
| the same with a worked example | 16 | 219 |
| the order kept, paragraphs, nothing summarised (`keep`) | 16 | 220 |

The full reorder loses a constraint in half of the texts, writes a "you will know it is
done when…" nobody said, and turns the first person into an impersonal brief. The mild
form scores like no reordering, so the agent was asked.

| Prompt form | Runs | Request done | Constraints | Withdrawn left out | All checks |
|---|---|---|---|---|---|
| the dictation as said | 27 | 30/30 | 108/108 | 39/39 | 177/177 |
| the old polish | 27 | 30/30 | 108/108 | 39/39 | 177/177 |
| new, order kept | 27 | 30/30 | 108/108 | 39/39 | 177/177 |
| new, full reorder | 27 | 30/30 | 108/108 | 39/39 | 177/177 |
| new, request first | 27 | 24/30 | 93/108 | 33/39 | 150/177 |
| the pipeline as shipped | 27 | 30/30 | 106/108 | 38/39 | 174/177 |

- **The raw dictation is already understood.** Haiku did every task right from the
  dictation as said, withdrawn ideas and fillers included. A claim that cleaning helps the
  agent has no support here; these tasks cannot show it (they are at the ceiling).
- **Moving the request to the front broke two tasks, three runs of three each.** To put
  the request first the model has to write a sentence that states it, and it wrote
  "create a file `export_csv.py`" for "a function `export_csv`", and "add random jitter"
  for "add jitter… no, sorry, no jitter". The agent did what it read.
- **The full reorder scored 177 because the guards threw two of its nine answers out**
  and the dictation stood.
- **The shipped pipeline's 3 failed checks are one run** of the rounding task, where the
  agent rounded the discount instead of the price; the prompt it read says "hacia arriba,
  a favor de la tienda". The task again, ten runs each: 80/80 from the dictation, 80/80
  from the pipeline (`agent/improve-agent-t8.json`).

So a long text keeps its order. What the long form does is paragraphs by topic, lists where
things were enumerated, fillers and repetitions out, and data that was replaced ("el viernes
veintiuno, no, perdón, el lunes veinticuatro") resolved. Deliberation the owner narrated
("había pensado en un salón, pero salen carísimos") often stays as said; two long cases
fail for it, and the agent runs say it does no harm.

### Length

Past 300 words the model drops things when asked for the whole text at once
(`results/v5_whole_xl.json` against `v6_xl.json`):

| Text | Whole: details lost | In pieces of about 220 words: lost | Whole | In pieces |
|---|---|---|---|---|
| 549 words | 1 | 0 | 3.4 s | 3.9 s |
| 661 words | 2 | 0 | 4.0 s | 4.1 s |
| 1403 words | 4 | 0 | 15.3 s | 9.6 s |

Pieces are cut at sentence ends and each goes through the model and its guards alone, so a
refused answer leaves one piece as it was said and not the whole dictation.

The thresholds (3, 40, 150 words) are where the forms change; one form for every length
scored 175 against 177, so their exact place matters little. Three words or fewer are not
sent to the model at all.

## Around the model

The model's answer is not trusted on its own. In the settled run of 186 cases:

- **The guards on an answer** (empty, an echo, code not said, length, words not said,
  another language, a number of its own, a lost marker) threw nothing out, against 5 with
  the old prompt (translations of English texts, mostly). They are the reason a
  translation or an answer never reaches the composer.
- **A lost constraint is asked for again.** A clause with a negation or a condition
  ("don't hardcode it", "que no se rompa la animación de entrada") none of whose own words
  reached the answer, and that the person did not take back, is quoted to the model in a
  second turn. It fired on 4 of the 30 medium and long texts; 3 second answers were kept,
  and the two details the first answers had lost came back (219 to 220). It costs one more
  answer for that text and nothing otherwise.
- **A substitution that does not sound like what was said is undone.** Of 10 undone, one
  changed the meaning ("el layout de una pisa al de la otra" had become "es igual al de la
  otra"); the other nine were rewordings ("Que diga" into "Debe indicar") and undoing them
  keeps the owner's words.
- **Tried and dropped:** a check for an idea the owner took back and the answer still
  states. Telling "sin jitter" from "agrega jitter" by words alone flagged right answers in
  6 of 20 long cases and 3 of 16 short ones, and missed the one real failure. What protects
  against it is the form (with the order kept, none of the 29 long texts failed a check for
  a correction resolved wrong) and that the owner reads the text before sending it. In short texts one of 16 corrections is resolved wrong ("usa
  sqlite para la caché no mejor no usa un archivo json", unpunctuated, came back as
  SQLite).

## Speed

Median time per text on the GPU, 186 cases: 0.20 s short, 0.46 s medium, 1.09 s long; the
old prompt 0.15, 0.41 and 1.05 s. The new instructions are about 1 600 tokens, three times
the old ones, but their start is the same for every text and the server keeps it.

On the CPU (`results/cur_cpu.json`, `v5_cpu.json`, ten cases): short 0.7 to 1.8 s (old 0.6
to 1.1), medium 3.6 to 5.8 s (old 2.9 to 4.5), long 10.5 to 18.5 s (old 9.5 to 17.8). The
first request after the server starts read the instructions for 16 s (old 8 s); the worker
now has the server read them when it starts, on the starter's thread, so the first text
does not pay for it.

## Not settled

- Eight cases fail: the unpunctuated double correction above; "cooper netties" (Kubernetes)
  and "guit jab" written as GitLab, both with the right candidate shown; two words that are
  real words in their place ("cereal number", "votar la basura") and are left alone; an "o
  sea" kept inside a list; and the two narrated deliberations.
- The cases are written text shaped like recogniser output, not recordings. A set of real
  dictations with their intended text would say more about the misheard words than these do.
- One agent, its smallest model, nine tasks at the ceiling: enough to say that reordering
  can break a task, not enough to say that cleaning never helps. Codex was to be measured
  too; `codex exec` did not finish a task in ten minutes in the sandbox and was left out.
- No measurement of the Improve button with people: whether "Nothing to improve" and the
  undo are enough to trust it.

## Files

| File | What it is |
|---|---|
| `cases.json`, `xl_cases.json`, `agent_cases.json` | the texts and their checks |
| `prompts.py` | every prompt variant; `v6` is the one shipped, `cur` the old one |
| `improve.py` | the pipeline as settled, written as the Rust is |
| `bench.py`, `score.py`, `show.py` | run variants against a `llama-server`, score them, print answers |
| `fixture.py` | writes `crates/argoz-voice/tests/data/improve.json` from the settled run |
| `pipeline.py`, `final.py`, `guards.py`, `edits.py` | the steps on the way: the first pipeline, the fifth, the calibration of the checks (the dropped one included), the list of substitutions |
| `results/` | every answer of every run; `_xl`, `_agent`, `_cpu` name the case file or the machine |
| `agent/` | the prompts given to the agent and what each run's checks said |

To run a variant: `python -I bench.py --model <gemma-4-E4B-it-Q4_K_M.gguf> --mtp
<mtp-gemma-4-E4B-it.gguf> --llama <dir of llama-server.exe> --variants v6 --ctx 8192`, then
`python -I score.py cur,v6 --fails --diff cur,v6`.
