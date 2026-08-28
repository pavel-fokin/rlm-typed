# Stage 3 report - rlm-typed on OOLONG-synth (5 run(s))

Window: OOLONG-synth, 131072-token window. Model: gpt-5-mini (default reasoning).

| mode | mean score | tokens / question | calls / question |
|---|---:|---:|---:|
| stuff | 0.231 | 100,682 | 1.0 |
| rlm | 0.521 | 136,648 | 14.5 |
| rlm-index | 0.736 | 59,599 | 6.5 |

- **classifier accuracy:** 1121/1378 = 0.8135
- **indexing cost:** 107,407 tokens (100,335 prompt + 7,072 completion, 69 calls)
- **rlm-index saves** 77,048 tokens/question vs rlm
- **break-even:** k = 2 questions  = ceil(107,407 / 77,048)

## Per-run mean score (noise check)

| mode | per-run means | mean | pstdev |
|---|---|---:|---:|
| stuff | 0.220, 0.216, 0.186, 0.267, 0.266 | 0.231 | 0.031 |
| rlm | 0.420, 0.567, 0.604, 0.498, 0.519 | 0.521 | 0.063 |
| rlm-index | 0.727, 0.767, 0.767, 0.770, 0.647 | 0.736 | 0.047 |

rlm-index - rlm (run means): **+0.214**, combined pstdev 0.110.

## Mean score by answer type

| answer_type | stuff | rlm | rlm-index |
|---|---:|---:|---:|
| COMPARISON | 0.20 | 0.64 | 0.87 |
| LABEL | 0.30 | 0.79 | 1.00 |
| NUMERIC | 0.23 | 0.29 | 0.43 |
| USER | 0.24 | 0.42 | 0.72 |

_Excluded from means: 2 error, 0 skipped rows (of 375)._

## Published reference

Source: Zhang et al., Recursive Language Models, arXiv:2512.24601, Table 1 (Section 3)

| system | mean score | cost (USD) |
|---|---:|---:|
| RLM(GPT-5), depth 1 | 0.565 | 0.43 +/- 0.85 |
| GPT-5 base | 0.440 | 0.14 +/- 0.02 |

> arXiv v1 Table 1 reports GPT-5 (not GPT-5-mini) for OOLONG. Press/blog coverage cites an RLM(GPT-5-mini) ~0.47 vs GPT-5-mini ~0.13 result; if the paper has a GPT-5-mini OOLONG row, replace these rows with it. Our runs use gpt-5-mini, so treat this row as the nearest published reference, not an exact-model comparison.

## Verdict

- rlm-index scores no lower than rlm (within noise): **yes**
- break-even <= 3 questions: **yes**

**Hypothesis HOLDS** on 5 run(s).
