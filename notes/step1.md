# Step 1 — code changes done

## What landed

- **Per-stage model/reasoning (env only).** `Provider::for_ask()` / `for_index()`.
  - `LLM_MODEL`, `LLM_REASONING`, `LLM_ASK_ENDPOINT` for ask.
  - `LLM_INDEX_MODEL` (falls back to `LLM_MODEL`), `LLM_INDEX_REASONING` (default
    `minimal`) for index; index always uses `/chat/completions`.
- **`cached_tokens`** parsed from `prompt_tokens_details` / `input_tokens_details`;
  added to `Usage`, both JSON output lines, and `results.csv`.
- **`index` JSON line** now also echoes `model` and `reasoning` actually sent.
- **`run.py`**: `--index-path` (index.json / index_cost.json /
  classifier_accuracy.txt land beside it); jobs grouped by mode (contiguous
  `stuff` calls keep the cache warm); writes `meta_run{N}.json` with models,
  reasoning (incl. per-mode `ask_reasoning_sent`), index cost, classifier
  accuracy, window.
- **`report.py`**: `PRICES` table, `--meta-glob`, USD cost per mode, cached-input
  share, header block, dollar break-even, `--verdict {tokens,cost}`, tagged
  reference rows. Default `--verdict tokens` — Stage 3 v2 report reproduces
  unchanged (regression check passed).
- **`count_by_label(label) -> integer`** tool added (rlm-index only) + one prompt
  sentence. NUMERIC check (`notes/numeric-check.md`) found 4/20 non-subset cases
  drifting into recurse, one 10-deep — threshold hit.

## `/v1/responses` path (added mid-Step-1)

GPT-5.6 models (terra, luna) reject function tools on `/chat/completions` unless
`reasoning_effort: "none"`, and Terra-at-none does **not** drive the agent loop
(never calls `final`, hits the 50-call cap ~50% of the time). Fix: a second
request/response shape in `provider.rs`, selected by `LLM_ASK_ENDPOINT=responses`.
`Message` gains a `carry: Vec<Value>` field that ferries `reasoning` items back
verbatim between turns (required with `store: false`). `agent.rs` unchanged.

Verified on Terra:
- `rlm-index` NUMERIC q11: 4 calls, converges, calls `final` (vs 50-call runaway
  on chat/completions).
- `stuff` back-to-back: 2nd call `cached_tokens 98648 / 98651` (99.99%).
- reasoning-item echo works — no "reasoning item required" errors.

## `reasoning_effort` values (recorded)

- `gpt-5.6-luna` `index`: rejects `minimal`. Accepts `none|low|medium|high|xhigh`.
  Run B sends **`none`**. Classifier accuracy on the agnews window: 0.844–0.852
  (5 quick builds) — better than gpt-5-mini's batched 0.8135.
- `gpt-5.6-terra` `ask` via `/responses`: `LLM_REASONING` unset → reasoning
  omitted → Terra's default effort. Tool modes converge.

## Step 1 acceptance — all pass

- Luna index build: `model=gpt-5.6-luna`, 69 calls, ~7.5 s, `reasoning=none`,
  non-zero token split.
- Terra `stuff` x2: 2nd call cached ≥ 99%.
- `report.py --verdict tokens` on `stage3/v2/merged_run*.csv`: verdict unchanged.
- `cargo test`: 8/8.

## Not done (needs user go)

Step 2 (correctness run, ~$20) and Step 3 (full 5-run, ~$275).
