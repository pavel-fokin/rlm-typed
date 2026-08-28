# SPEC: rlm-typed — an RLM agent with a typed context index

Repo and folder: `rlm-typed`. Binary: `rlm`.

## 0. How to work on this project

**Simplicity First.** Write the least code that solves the problem. Nothing speculative.
No features beyond what this spec asks for. No abstractions for code used once.
No configurability nobody asked for. No error handling for cases that can't happen.
If you wrote 200 lines and 50 would do, rewrite it.
Before each commit, ask: "Would a senior engineer call this overbuilt?" If yes, simplify.

## 1. Goal and hypothesis

This project tests one hypothesis:

> A typed index (one classifier pass over the corpus, producing `chunk_id -> label`) lets an RLM agent answer aggregation questions over long context at least as accurately as an RLM agent without the index, and cheaper in tokens from the second question on the same corpus onward.

We test it on OOLONG-synth (Bertsch et al., 2025, arXiv:2511.02817, github.com/abertsch72/oolong). We compare against the published RLM numbers (Zhang, arXiv:2512.24601).

**Out of scope for the MVP:** multiple providers, scripting or a REPL, tag versions, manual tags, removal policies, taxonomy namespaces, SQLite, streaming, a web UI, recursion deeper than 1.

## 2. Stages

- **Stage 1 — the tool.** A Rust CLI. Accepted by a manual check on a small corpus.
- **Stage 2 — OOLONG adapter and runner.** Python scripts. Accepted by one full run on one context window.
- **Stage 3 — experiment and report.** A results table.

Do not start stage N+1 until stage N is accepted.

---

## Stage 1. The tool (Rust)

### 1.1 Data formats

Corpus is a JSON array:
```json
[{"id": "0", "text": "..."}, {"id": "1", "text": "..."}]
```

Index is a JSON object: `{"<id>": "<label>", ...}`.

### 1.2 Provider

Exactly one: an OpenAI-compatible chat completions endpoint with tool calling, called via `reqwest`.
Read from the environment: `LLM_BASE_URL`, `LLM_API_KEY`, `LLM_MODEL`. Nothing else.
Why this one: the RLM paper reports numbers on GPT-5-mini, and a compatible endpoint also covers other providers without a second implementation.

Every model call records `prompt_tokens` and `completion_tokens` from the response.

### 1.3 Commands

```
rlm index --corpus corpus.json --taxonomy "label1,label2,..." --out index.json
rlm ask   --corpus corpus.json --mode stuff|rlm|rlm-index [--index index.json] --question "..."
```

`ask` prints one JSON line to stdout:
```json
{"answer": "...", "prompt_tokens": N, "completion_tokens": N, "calls": N}
```

`index` writes the index file and prints the same JSON line with its token and call counts.

### 1.4 `ask` modes

**stuff.** The whole corpus (each entry as `[id] text`) plus the question, in one request, no tools. One call.

**rlm.** An agent loop with tools. The model sees only: the number of entries, the total size in characters, and the question. Tools:

| tool | params | returns |
|---|---|---|
| `peek` | `id`, `offset`, `length` | a substring of that entry's text |
| `grep` | `pattern` (regex) | a list of `{id, line}` for matching lines, max 200 |
| `recurse` | `question`, `ids[]` | the child call's answer |
| `final` | `answer` | ends the loop |

`recurse` runs a child call in `stuff` mode over the sub-corpus of the given `ids`. That is depth exactly 1: the child has no tools. It runs synchronously. Async recursion is not what we're testing, so don't build it. The child's tokens and calls are added to the parent's totals.

Limit: 50 model calls per `ask`. Past the limit, return the model's last text message as `answer`.

**rlm-index.** Same as `rlm`, but the system prompt also lists the taxonomy labels, and there is one extra tool:

| tool | params | returns |
|---|---|---|
| `by_label` | `label` | the list of entry ids with that label |

Requires `--index`.

### 1.5 The `index` command

One model call per corpus entry: the entry text, the label list, and an instruction to return exactly one label. Normalize the reply to an exact match against the list. If nothing matches, store `"unknown"`. Run calls concurrently (`tokio`, up to 16 at a time). Collect into a HashMap and write JSON.

### 1.6 Layout

One binary crate. `main.rs` plus modules by concern: `provider`, `agent` (the loop and tools), `index`. No workspace, no lib crate, no provider trait.

### 1.7 Acceptance

A hand-written corpus of 20 entries with 3 labels. All three modes answer "how many entries are about X" and "list the ids of entries about X". `index` gets at least 18 of 20 labels right. Token and call counts in the output are non-zero and plausible.

---

## Stage 2. OOLONG adapter and runner (Python)

Python is fine here: the dataset and the official scoring are Python, and this code is throwaway.

### 2.1 `oolong_to_corpus.py`

Reads OOLONG-synth (from HuggingFace or the authors' repo). For one context window, writes:
- `corpus.json` — the window's entries in the format from 1.1,
- `questions.json` — `[{"question": ..., "gold": ..., "type": "numeric|string|list"}]`,
- `taxonomy.txt` — the label set of the source ICL dataset, comma-separated,
- `gold_labels.json` — `{"<id>": "<label>"}` from the source dataset.

Pick the shortest window for which the RLM paper reports numbers.

### 2.2 `run.py`

For the window:
1. Run `rlm index` once → `index.json`. Record its cost.
2. For each question × each mode (`stuff`, `rlm`, `rlm-index`), run `rlm ask`. Save `answer`, tokens, calls.
3. Write `results.csv`: `question_idx, mode, answer, gold, score, prompt_tokens, completion_tokens, calls`.

Score with the official OOLONG script (numeric with partial credit, exact match for strings, set overlap for lists). Do not rewrite the scoring yourself.

Classifier accuracy: the share of `index.json` entries that match `gold_labels.json`. Report it as a separate line.

If `stuff` doesn't fit the model's context, skip that mode and note it in the report.

### 2.3 Acceptance

`run.py` completes on the chosen window. `results.csv` is filled for every question and mode. Scores match the official script on 3 hand-checked examples.

---

## Stage 3. Experiment and report

`report.py` builds one table from `results.csv`:

| mode | mean score | tokens per question | calls per question |
|---|---|---|---|

Plus:
- classifier accuracy,
- indexing cost in tokens,
- break-even point: the smallest k where `index + k × (rlm-index)` ≤ `k × rlm` in tokens,
- a row with the published RLM(GPT-5-mini) numbers on the same window, for comparison.

### The hypothesis holds if

`rlm-index` scores no lower than `rlm` (within noise over 5+ runs) and the break-even point is ≤ 3 questions.

### If it doesn't, diagnose

- `rlm-index` scores below `rlm`, but classifier accuracy ≥ the `rlm` score → the problem is in aggregation; read the transcripts.
- Classifier accuracy is below the `rlm` score → classification is the ceiling; the hypothesis fails on this model.
- Break-even > 3 → the index is too expensive for this kind of corpus.

Save the transcript of every `ask` (messages and tool calls) to `runs/<mode>/<question_idx>.json`. It is the only way to diagnose anything.

