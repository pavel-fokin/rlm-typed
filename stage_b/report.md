# Report - rlm-typed on OOLONG-synth (5 run(s))

- **window:** agnews, 131072 tokens, 25 questions x 3 modes
- **ask:** gpt-5.6-terra reasoning=[stuff=default, rlm=default, rlm-index=default]
- **index:** gpt-5.6-luna reasoning=none
- **prompts:** runb-1 (fp e644b3dee2dd2b6a)
- **classifier accuracy:** mean 0.8493 (min 0.8447, max 0.8534) over 5 runs  (gpt-5-mini Stage 3: 0.8135)

| mode | mean score | tokens / q | calls / q | cached share | $ / q |
|---|---:|---:|---:|---:|---:|
| stuff | 0.533 | 100,692 | 1.0 | 40% | $0.1507 |
| rlm | 0.780 | 92,465 | 10.3 | 10% | $0.2939 |
| rlm-index | 0.742 | 20,907 | 3.7 | 16% | $0.0584 |

- **indexing cost:** 107,059 tokens (100,335 prompt / 38,886 cached / 6,724 completion, 69 calls) = $0.0211 at gpt-5.6-luna rates
- **rlm-index saves** 71,559 tokens/q vs rlm ($0.2355/q)
- **break-even (tokens):** k = 2 questions
- **break-even (USD):** k = 1 questions

## Accuracy: paired per-question delta (rlm-index - rlm)

- mean paired delta: **-0.041**  (SE 0.037 over 25 questions, question-spread pstdev 0.187)
- accuracy verdict rule: holds iff mean paired delta >= -SE  -> **fails**

## Per-run mean score (stability, not the accuracy verdict)

| mode | per-run means | mean | pstdev |
|---|---|---:|---:|
| stuff | 0.561, 0.572, 0.573, 0.504, 0.455 | 0.533 | 0.046 |
| rlm | 0.847, 0.758, 0.854, 0.765, 0.678 | 0.780 | 0.065 |
| rlm-index | 0.763, 0.723, 0.727, 0.755, 0.743 | 0.742 | 0.016 |

rlm-index - rlm (run means): -0.039, combined run pstdev 0.081 (stability indicator only).

## Mean score by answer type

| answer_type | stuff | rlm | rlm-index |
|---|---:|---:|---:|
| COMPARISON | 0.71 | 0.89 | 0.82 |
| LABEL | 0.80 | 0.95 | 0.90 |
| NUMERIC | 0.30 | 0.50 | 0.46 |
| USER | 0.32 | 0.84 | 0.88 |

_Excluded from means: 1 error, 0 skipped (of 375)._

_mode failures (timeout, scored 0): 3 (rlm: 2, rlm-index: 1). Killed subprocesses leave no token record, so the cost of these rows is understated in exactly the mode(s) shown._

## Reference

Source: Stage 3 (this project, gpt-5-mini, 5 runs) + Prime Agent blog OOLONG (yahoo, 128k)

| system | mean score | note |
|---|---:|---|
| gpt-5-mini  stuff      (Stage 3, 5 runs) | 0.231 | same window (agnews) |
| gpt-5-mini  rlm        (Stage 3, 5 runs) | 0.513 | same window (agnews); was 0.521 before 2 hidden rlm timeouts were scored 0 |
| gpt-5-mini  rlm-index  (Stage 3, 5 runs) | 0.736 | same window (agnews) |
| Prime Agent  -  GPT-5.6 Sol | 0.940 | NOT comparable: yahoo subset, not agnews |
| Codex        -  GPT-5.6 Sol | 0.500 | NOT comparable: yahoo subset |
| Claude Code  -  Opus 5 | 0.900 | NOT comparable: yahoo subset |
| Claude Code  -  Opus 5 (2) | 0.920 | NOT comparable: yahoo subset |

> Our window is the agnews subset; the Prime Agent numbers are the yahoo subset and are shown for context only, not as a comparison. gpt-5-mini rows are this project's Stage 3 result on the identical window.

## Verdict

- rlm-index scores no lower than rlm (paired delta >= -SE): **no** (paired delta -0.041, SE 0.037)
- amortized cost/q(rlm-index) <= 0.5 x cost/q(rlm): **yes** (ratio 0.20: $0.0592 vs $0.2939)

**Hypothesis does NOT hold** on 5 run(s).

- diagnosis: rlm-index below rlm but classifier accuracy >= rlm score -> aggregation problem; read transcripts.

---

## Conclusion — Run B (hand-written, pre-registered branch)

**The hypothesis does not hold, and this is the branch written down before the
numbers:** on a strong answerer the typed index's *accuracy* advantage
disappears. With `gpt-5-mini` (Stage 3) the index gave rlm-index **+0.223** over
plain rlm; with `gpt-5.6-terra` the paired delta is **-0.041 ± 0.037 SE** —
parity, a hair behind.

What survives on a strong model:

| dimension | plain rlm (Terra) | Luna-index + Terra | ratio |
|---|---:|---:|---|
| mean score | 0.780 | 0.742 | -0.04 (paired) |
| cost / question (amortized) | $0.294 | $0.059 | **0.20x** — passes the ≤0.5x clause |
| tokens / question | 92k | 21k | 0.23x |
| calls / question | 10.3 | 3.7 | — |
| run-to-run pstdev | 0.065 | **0.016** | **4x tighter** |
| break-even | — | 1–2 questions | — |

So Run B's takeaway is **cost and stability, not accuracy**: ~5x cheaper per
question and ~4x lower variance, at statistically indistinguishable accuracy.

### Why the index no longer helps accuracy

Paired delta by answer type: COMPARISON **-0.067**, LABEL **-0.050**, NUMERIC
**-0.045**, USER **+0.020**. The index is slightly *behind* on exactly the
label-aggregation questions it was built for. Mechanism (consistent with
`notes/numeric-check.md`): Luna's labels carry ~15% error, and rlm-index answers
LABEL/COMPARISON/NUMERIC straight off those labels; plain rlm re-reads raw text
via `recurse` and partially recovers. A weak answerer can't do that recovery, so
the index is a net win for it; Terra can, so the index's errors become a small
tax. USER questions (no label leverage either way) are the one wash.

The auto-diagnosis line ("aggregation problem; read transcripts") fires
mechanically because classifier accuracy (0.849) exceeds the rlm score (0.780) —
but at a -0.04 paired gap the honest reading is **parity**, not a defect to chase.

### Failures

3 timeouts scored 0 (rlm q12 x2, rlm-index q13 x1 — all the "which user is
Nth-most-frequent" questions, grep/peek-heavy, no index leverage). 1 provider
400 (run4 rlm-index q13) excluded. Not re-run: variant (a) forbids mid-batch
config changes, and each of these questions scores ~0 for rlm-index in every
other run, so the paired delta would only move further negative.

### Next

Per the pre-registered branch, this points to **OOLONG-real**: does the typed
index still pay off when the questions are not synthetic label-aggregations?
Do NOT start it before this report is filed. (Run C — Terra-index vs Luna-index —
is *not* triggered: Luna's classifier accuracy 0.849 is above mini's 0.814, so
the indexer is not the bottleneck.)
