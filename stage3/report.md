# Report - rlm-typed on OOLONG-synth (5 run(s))

Window: OOLONG-synth, 131072-token window. Model: gpt-5-mini.
- **classifier accuracy:** 1121/1378 = 0.8135  (gpt-5-mini Stage 3: 0.8135)

| mode | mean score | tokens / q | calls / q | cached share | $ / q |
|---|---:|---:|---:|---:|---:|
| stuff | 0.231 | 100,682 | 1.0 | 0% | $0.0287 |
| rlm | 0.513 | 136,611 | 14.5 | 0% | $0.0870 |
| rlm-index | 0.736 | 59,599 | 6.5 | 0% | $0.0356 |

- **indexing cost:** 107,407 tokens (100,335 prompt / 0 cached / 7,072 completion, 69 calls) = $0.0392 at gpt-5-mini rates
- **rlm-index saves** 77,012 tokens/q vs rlm ($0.0514/q)
- **break-even (tokens):** k = 2 questions
- **break-even (USD):** k = 1 questions

## Accuracy: paired per-question delta (rlm-index - rlm)

- mean paired delta: **+0.223**  (SE 0.056 over 25 questions, question-spread pstdev 0.280)
- accuracy verdict rule: holds iff mean paired delta >= -SE  -> **holds**

## Per-run mean score (stability, not the accuracy verdict)

| mode | per-run means | mean | pstdev |
|---|---|---:|---:|
| stuff | 0.220, 0.216, 0.186, 0.267, 0.266 | 0.231 | 0.031 |
| rlm | 0.420, 0.567, 0.579, 0.478, 0.519 | 0.513 | 0.059 |
| rlm-index | 0.727, 0.767, 0.767, 0.770, 0.647 | 0.736 | 0.047 |

rlm-index - rlm (run means): +0.223, combined run pstdev 0.106 (stability indicator only).

## Mean score by answer type

| answer_type | stuff | rlm | rlm-index |
|---|---:|---:|---:|
| COMPARISON | 0.20 | 0.64 | 0.87 |
| LABEL | 0.30 | 0.75 | 1.00 |
| NUMERIC | 0.23 | 0.29 | 0.43 |
| USER | 0.24 | 0.40 | 0.72 |

_mode failures (timeout, scored 0): 2 (rlm: 2). Killed subprocesses leave no token record, so the cost of these rows is understated in exactly the mode(s) shown._

## Reference

Source: Zhang et al., Recursive Language Models, arXiv:2512.24601, Table 1 (Section 3)

| system | mean score | note |
|---|---:|---|
| RLM(GPT-5), depth 1 | 0.565 | 0.43 +/- 0.85 |
| GPT-5 base | 0.440 | 0.14 +/- 0.02 |

> arXiv v1 Table 1 reports GPT-5 (not GPT-5-mini) for OOLONG. Press/blog coverage cites an RLM(GPT-5-mini) ~0.47 vs GPT-5-mini ~0.13 result; if the paper has a GPT-5-mini OOLONG row, replace these rows with it. Our runs use gpt-5-mini, so treat this row as the nearest published reference, not an exact-model comparison.

## Verdict

- rlm-index scores no lower than rlm (paired delta >= -SE): **yes** (paired delta +0.223, SE 0.056)
- break-even <= 3 questions: **yes** (k = 2)

**Hypothesis HOLDS** on 5 run(s).
