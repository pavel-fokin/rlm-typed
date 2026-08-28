# Resume point — Run B COMPLETE 2026-08-28

## Run B result (5 runs, `stage_b/report.md`)

**Hypothesis does NOT hold — the pre-registered "strong-answerer" branch.**
On `gpt-5.6-terra`, the typed index's accuracy edge is gone: paired delta
**−0.041 ± 0.037 SE** (vs **+0.223** for `gpt-5-mini` in Stage 3). What remains:
cost/q **$0.059 vs $0.294** (0.20× amortized, passes ≤0.5×), run-pstdev
**0.016 vs 0.065** (4× tighter), break-even 1–2 q. Luna clf 0.849 (>mini 0.814).
Spend: ~$66 tracked ($36 rlm / $19 stuff / $7 rlm-index / $0.11 index) + ~$3–6
untracked timeouts. 3 timeouts scored 0 (rlm q12 ×2, rlm-index q13 ×1), 1
provider-400 excluded (run4 rlm-index q13) — all the USER "Nth-most-frequent"
questions.

**Next (pre-registered):** OOLONG-real — does the index pay off on non-synthetic
questions? NOT started; do not start without a fresh go. Run C (Terra-index) is
NOT triggered (Luna clf 0.849 > mini 0.814, indexer isn't the bottleneck).

## Where we are (history)

Run B = Luna builds the index, Terra answers over it. Plan:
`~/.claude/plans/enchanted-floating-peach.md`.

- **Step 1 (code): DONE.** Per-stage model/reasoning env vars, `cached_tokens`,
  `/v1/responses` path for Terra, `count_by_label` tool, prompt freeze
  (`PROMPT_VERSION="runb-1"`, fp `e644b3dee2dd2b6a`), `run.py` meta, `report.py`
  cost/verdict. See `notes/step1.md`, `notes/numeric-check.md`.
- **Mini re-baseline under frozen prompts: DONE.** `stage3/v3merged/` (5 runs,
  all 3 modes). Numbers match v2 within pstdev → the prompt fix was narrow.
  This v3 set is now the mini reference.
- **Step 2 (Run B correctness, 12 q): DONE, $8.32.** `stage_b/step2/`.
  Clean except `stuff` prompt caching = 0% (see `notes/step2.md`).
- **Step 3 (full Run B): run 1 DONE ($14.04), runs 2–5 NOT STARTED.**
  Corrected estimate **~$70** full 5×3 (`notes/step3-estimate.md`; the old
  $260–340 had a ×75 arithmetic bug). run 1: `stage_b/full/results_run1.csv`,
  `meta_run1.json`, `run1/index.json`. Luna clf 0.8447, fp e644b3dee2dd2b6a.
  Paired delta run 1: **−0.084 ± 0.045 SE** (rlm-index behind — matches the
  pre-registered "strong-answerer" branch). Runs 2–5 = **variant (a):
  sequential, `--concurrency 6`, identical to run 1** (no mid-experiment code
  change). Gated on the user's provider-dashboard reading for run 1 (~$14–18 ⇒ ok).

## Two bugs fixed this session (both in `src/provider.rs` / `agent.rs`)

1. Terra never called `final` → 50-call runaways. Fixed via nudge wording +
   `final` description (no loop-semantics change; a text-terminal attempt was
   reverted as unsound).
2. `reasoning_effort:"none"` was forced for all tool-mode chat/completions calls;
   gpt-5-mini rejects `"none"`. Now only sent when `LLM_REASONING` is explicit.

## To run Step 3 (once scope is chosen)

`.env` stays `LLM_MODEL=gpt-5-mini`; pass Run B vars inline:
```
for N in 2 3 4 5; do
  env LLM_MODEL=gpt-5.6-terra LLM_ASK_ENDPOINT=responses \
      LLM_INDEX_MODEL=gpt-5.6-luna LLM_INDEX_REASONING=none \
    .venv/bin/python -u run.py --data-dir data --run-id $N --concurrency 6 \
      --modes rlm-index,rlm,stuff \
      --index-path stage_b/full/run$N/index.json \
      --out stage_b/full/results_run$N.csv --runs-dir stage_b/full/runs/B/run$N \
    2>&1 | tee stage_b/full/run$N.log
done
```
**Sequential** (variant a — matches run 1's load), no `--skip-index` (rebuild
Luna index per run). Then:
```
.venv/bin/python report.py --results-glob "stage_b/full/results_run*.csv" \
  --meta-glob "stage_b/full/meta_run*.json" --published stage_b/published.json \
  --verdict cost --out stage_b/report.md
```

## n = 25 questions (NOT 75)

The agnews window has **25 question templates**; a run = 25 q × 3 modes = **75
asks**. All cost math is ×25 per mode. mini v3 is on this same 25 with
`prompt_fp e644b3dee2dd2b6a` (verified in `stage3/v3/` + `stage3/v3rlm/` meta) —
an exact-prompt reference; only ask/index model differ.

## Verdict rule for Run B (`--verdict cost`)

Holds iff BOTH:
1. **accuracy (paired):** `mean_paired_delta(rlm-index − rlm) ≥ −SE`, where the
   per-question delta is averaged over runs and `SE = pstdev(25)/√25`. Run-to-run
   pstdev is reported only as a stability indicator, not the accuracy test.
   (`report.py::paired_delta`.)
2. **cost:** amortized cost/q of rlm-index (incl. index/25) ≤ 0.5 × cost/q of rlm.

timeout in a tool mode → score 0, counted; `report.py` prints
`mode failures (timeout): N` by mode. `skipped` (stuff over budget) stays excluded.

## Open caveats to note in the final report

- `stuff` prompt caching unreliable (~0%) — inflates the `stuff` reference cost,
  not the rlm-index-vs-rlm comparison.
- A killed subprocess (timeout) leaves no token record → rlm-index $/q is
  understated in exactly the mode the cost criterion runs on. At ratio ~0.15 the
  verdict is unaffected; state it.
- Published reference: arXiv Table 1 is GPT-5 not GPT-5-mini for OOLONG; Prime
  Agent numbers are the yahoo subset (ours is agnews) — not comparable.
- **mini v3 rlm reference corrected 0.521 → 0.513** after 2 hidden `rlm` timeouts
  in Stage 3 v2 were scored 0 (stuff/rlm-index had 0 timeouts — verified, the
  correction is not one-sided). `published.json` updated.

## Build state

`cargo build --release && cargo test` → 8/8 green. `stuff` forced to
chat/completions endpoint (no tools → never needs `/responses`).
