# NUMERIC transcript check

Source: `stage3/runs_v2/run{1..5}/rlm-index/{8,9,10,11}.json` (gpt-5-mini
rlm-index, v2 batched index, **before** `count_by_label` existed).
NUMERIC question idx in this window: non-subset 8,9,10,11 ("how many label X
total"); subset 19,20,21 ("how many label X among user 40261").

## Classification — non-subset NUMERIC, 20 samples (q8-11 x 5 runs)

| class | count | pattern |
|---|---:|---|
| (a) `by_label -> final` | 16 | reads the id list, answers its length |
| (b) `by_label -> recurse... -> final` | 4 | re-checks the count via recurse |
| (c) never `by_label` | 0 | — |

The 4 (b): run1 q11, run3 q11, run4 q11 (all "how many Sci/Tech"), and run5 q10
which spiralled into **10 recursions** before answering.

By question, not by transcript:

| q | (b) in N/5 runs |
|---|---|
| q8  | 0 |
| q9  | 0 |
| q10 | 1 |
| q11 | 3 |

## Score by class — and why the aggregate is confounded

Scores from `stage3/v2/merged_run*.csv`, rlm-index rows:

| class | n | mean score |
|---|---:|---:|
| (a) | 16 | 0.2500 |
| (b) | 4  | 0.0025 |

The aggregate gap is **confounded with question identity**: 3 of the 4 (b) cases
are q11, and all four q10 1.0s sit in (a). So 0.25-vs-0.0025 mostly compares
different questions, not two ways of solving one.

**Within-question, where the comparison is clean:**

| q | (a) runs & score | (b) runs & score | read |
|---|---|---|---|
| q11 | run2, run5 → both 7.7e-28 | run1, run3, run4 → 4.3e-28, 1.1e-90, 5.8e-28 | (a) ≈ (b) ≈ 0 — recurse neither helps nor hurts; the gold count is just far from the classifier's |
| q10 | run1-4 → all **1.0** | run5 → **0.01** (10 recursions) | one clean case: recurse broke a correct answer |
| q8, q9 | all 5 runs (a) → 1.8e-14 / 4.3e-14 | none | no (b) to compare; deterministic ~0 every run |

**Honest conclusion: recurse on counts does not save a bad count (q11) and once
catastrophically blew up a good one (q10 run5).** No upside, one severe
downside. Not "recurse is decisively worse" — the evidence for that is a single
question.

The (a) pattern is the classifier ceiling, not drift: q8/q9/q11 score ~0 every
run (identical to 14 sig figs — the index is near-deterministic), q10 scores 1.0
because its predicted-label count happens to net out to gold.

## Subset NUMERIC — 6 samples (q19-21 x runs 1-2)

All use `grep`/`peek` to filter by user, then `by_label`/`recurse`. Correct —
`by_label` alone cannot answer "label X among user Y". Not drift.

## Decision on spec 1.6

**Spec 1.6 as written was NOT met.** It required `(b)+(c) >= 4 of 10` (40%) with
the definition "model drifts away from `by_label`". Actual: `(b)+(c) = 4 of 20`
(20%), and `(c) = 0` — there is no drift away from `by_label` anywhere in the 20
samples. By question the re-checks are 1 of 4 (q11), plus one one-off (q10 run5).

## `count_by_label` was added on a separate, narrower basis

Not the 1.6 rule. The justification:

1. Within-question, `recurse` on counts has no upside (q11: (a) ≈ (b) ≈ 0) and
   one catastrophic downside (q10 run5: 1.0 -> 0.01). A prompt line telling the
   agent not to recurse on "how many" questions removes a behaviour that never
   helped and once cost a correct answer.
2. That q10 blow-up is a bounded-cost failure (10 recursions) worth removing even
   as a single case.

Change made:
- `agent.rs`: tool `count_by_label(label) -> integer` (rlm-index only; returns
  the number of index entries with that label).
- rlm-index system prompt: one sentence — for "how many" questions call
  `count_by_label` and return that number, do not recount or recurse.

This is a bounded-cost fix, not a correctness fix: the count is still exact only
for the *predicted* labels, so NUMERIC stays capped by classifier accuracy. It
removes the wasted recursion and the q10-style blow-up.

**Consequence for Run B:** the NUMERIC gap seen in Run B (`rlm` 0.60 vs
`rlm-index` 0.44 on run 1) is not an artefact of the "no recurse" line — (b) <
(a) says recurse would not have closed it. Treat the gap as a property of the
method (classifier-bound counts) pending the 5-run confirmation.
