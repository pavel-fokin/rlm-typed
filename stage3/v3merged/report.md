# Report - rlm-typed on OOLONG-synth (5 run(s))

Window: OOLONG-synth, 131072-token window. Model: gpt-5-mini.
- **classifier accuracy:** 1121/1378 = 0.8135  (gpt-5-mini Stage 3: 0.8135)

| mode | mean score | tokens / q | calls / q | cached share | $ / q |
|---|---:|---:|---:|---:|---:|
| stuff | 0.250 | 100,935 | 1.0 | 74% | $0.0128 |
| rlm | 0.515 | 130,145 | 13.2 | 73% | $0.0680 |
| rlm-index | 0.725 | 29,375 | 4.7 | 63% | $0.0159 |

- **indexing cost:** 107,407 tokens (100,335 prompt / 0 cached / 7,072 completion, 69 calls) = $0.0392 at gpt-5-mini rates
- **rlm-index saves** 100,769 tokens/q vs rlm ($0.0521/q)
- **break-even (tokens):** k = 2 questions
- **break-even (USD):** k = 1 questions

## Per-run mean score (noise check)

| mode | per-run means | mean | pstdev |
|---|---|---:|---:|
| stuff | 0.236, 0.339, 0.225, 0.190, 0.257 | 0.249 | 0.050 |
| rlm | 0.597, 0.539, 0.451, 0.490, 0.497 | 0.515 | 0.050 |
| rlm-index | 0.677, 0.747, 0.740, 0.747, 0.717 | 0.725 | 0.027 |

rlm-index - rlm (run means): **+0.211**, combined pstdev 0.076.

## Mean score by answer type

| answer_type | stuff | rlm | rlm-index |
|---|---:|---:|---:|
| COMPARISON | 0.22 | 0.64 | 0.89 |
| LABEL | 0.26 | 0.74 | 0.95 |
| NUMERIC | 0.24 | 0.29 | 0.43 |
| USER | 0.30 | 0.42 | 0.65 |

_Excluded from means: 4 error, 6 skipped (of 375)._

## Reference

Source: Zhang et al., Recursive Language Models, arXiv:2512.24601, Table 1 (Section 3)

| system | mean score | note |
|---|---:|---|
| RLM(GPT-5), depth 1 | 0.565 | 0.43 +/- 0.85 |
| GPT-5 base | 0.440 | 0.14 +/- 0.02 |

> arXiv v1 Table 1 reports GPT-5 (not GPT-5-mini) for OOLONG. Press/blog coverage cites an RLM(GPT-5-mini) ~0.47 vs GPT-5-mini ~0.13 result; if the paper has a GPT-5-mini OOLONG row, replace these rows with it. Our runs use gpt-5-mini, so treat this row as the nearest published reference, not an exact-model comparison.

## Verdict

- rlm-index scores no lower than rlm (within noise): **yes** (delta +0.211, noise 0.076)
- break-even <= 3 questions: **yes** (k = 2)

**Hypothesis HOLDS** on 5 run(s).
