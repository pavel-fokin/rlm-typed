# Step 2 — Run B correctness run

Config: `LLM_MODEL=gpt-5.6-terra`, `LLM_ASK_ENDPOINT=responses`,
`LLM_INDEX_MODEL=gpt-5.6-luna`, `LLM_INDEX_REASONING=none`. First 12 questions,
1 run, `--concurrency 1`. Prompts frozen `runb-1` / fp `e644b3dee2dd2b6a`.
**Total spent: $8.32** (well under the $20 cap).

## Two bugs found and fixed before this run

1. **Terra never called `final`** in the rlm/rlm-index loop — stated the answer as
   plain text, got nudged "use a tool", called `count_by_label` again. 50-call
   runaways. Fix: nudge → "If your answer is ready, call `final` with it now",
   `final` description → "the only way to answer". No loop-semantics change.
   (An earlier attempt to accept plain text as terminal was reverted — the
   condition was dead code and it would have corrupted NUMERIC scoring.)
2. **`reasoning_effort: "none"` forced for all tool-mode chat/completions calls**
   broke the gpt-5-mini re-baseline (mini rejects `"none"`). Fix: send
   `reasoning_effort` only when `LLM_REASONING` is explicit.

## Results (12 q, Terra ask / Luna index)

| mode | $/q | calls/q | mean score |
|---|---:|---:|---:|
| stuff | 0.2297 | 1.0 | 0.417 |
| rlm | 0.4583 | 14.8 | 0.620 |
| rlm-index | 0.0041 | 2.5 | 0.630 |
| index (Luna, once) | 0.0106 | 69 | clf 0.845 |

- Luna classifier accuracy **0.845** — far above the 0.70 kill line.
- rlm-index converges cleanly now (2–3 calls), no runaways.
- rlm-index ≈ rlm on score for these 12 (0.63 vs 0.62); NUMERIC near-zero for
  both (classifier-bound); one COMPARISON tie (q5, Business=Sports=265) missed.
- prompt fp `e644b3dee2dd2b6a` consistent across index + every ask.

## §2.4 checks

| check | result |
|---|---|
| every non-error row has non-zero prompt & completion tokens; cached ≤ prompt | PASS |
| Luna classifier accuracy reported, ≥ 0.70 | PASS (0.845) |
| scores plausible (rlm-index not wildly below rlm; not all-zero) | PASS |
| one rlm-index transcript hand-read: Terra calls by_label/count_by_label, tool responses sane | PASS |
| **stuff rows 2–12 cached share ≥ 0.90** | **FAIL — 0% cached** |
| report.py cost within 25% of dashboard | not verified (no dashboard access) |

## The caching failure

`run_stuff` sends `[system][corpus ~98k tok][question]`, a byte-identical prefix
across all 12 calls. In isolation (2–3 back-to-back identical calls) OpenAI
prompt caching hits ~100%. In the actual run it hit **0%** — via `/responses`
in Step 2, and erratically (0–100%) via chat/completions in the mini re-baseline
under 5×6 concurrency. It appears a cold ~98k prefix needs sustained repeated
traffic to gain cache affinity; a handful of cold calls do not cache.

`stuff` was also switched to always use chat/completions (no tools → never needs
`/responses`); this did not fix the cold-start caching.

Consequence: the `stuff` cost in Step 3 should be assumed ~0–30% cached
(~$0.16–0.23/q), not ~$0.03/q. `stuff` is a reference row, not part of the
rlm-index-vs-rlm hypothesis, so this does not affect the core result — only the
`stuff` row's cost and the overall bill.
