# Report - rlm-typed on OOLONG-synth (1 run(s))

- **window:** agnews, 131072 tokens, 25 questions x 3 modes
- **ask:** gpt-5.6-terra reasoning=[stuff=default, rlm=default, rlm-index=default]
- **index:** gpt-5.6-luna reasoning=none
- **prompts:** runb-1 (fp e644b3dee2dd2b6a)
- **classifier accuracy:** mean 0.8447 (min 0.8447, max 0.8447) over 1 runs  (gpt-5-mini Stage 3: 0.8135)

| mode | mean score | tokens / q | calls / q | cached share | $ / q |
|---|---:|---:|---:|---:|---:|
| stuff | 0.561 | 100,718 | 1.0 | 0% | $0.2220 |
| rlm | 0.847 | 88,688 | 10.4 | 7% | $0.2976 |
| rlm-index | 0.763 | 17,214 | 3.5 | 14% | $0.0427 |

- **indexing cost:** 107,049 tokens (100,335 prompt / 0 cached / 6,714 completion, 69 calls) = $0.0281 at gpt-5.6-luna rates
- **rlm-index saves** 71,474 tokens/q vs rlm ($0.2549/q)
- **break-even (tokens):** k = 2 questions
- **break-even (USD):** k = 1 questions

## Accuracy: paired per-question delta (rlm-index - rlm)

- mean paired delta: **-0.084**  (SE 0.045 over 25 questions, question-spread pstdev 0.224)
- accuracy verdict rule: holds iff mean paired delta >= -SE  -> **fails**

## Per-run mean score (stability, not the accuracy verdict)

| mode | per-run means | mean | pstdev |
|---|---|---:|---:|
| stuff | 0.561 | 0.561 | 0.000 |
| rlm | 0.847 | 0.847 | 0.000 |
| rlm-index | 0.763 | 0.763 | 0.000 |

rlm-index - rlm (run means): -0.084, combined run pstdev 0.000 (stability indicator only).

## Mean score by answer type

| answer_type | stuff | rlm | rlm-index |
|---|---:|---:|---:|
| COMPARISON | 0.67 | 0.89 | 0.89 |
| LABEL | 1.00 | 1.00 | 1.00 |
| NUMERIC | 0.29 | 0.60 | 0.44 |
| USER | 0.40 | 1.00 | 0.80 |

_mode failures (timeout, scored 0): 1 (rlm-index: 1). Killed subprocesses leave no token record, so the cost of these rows is understated in exactly the mode(s) shown._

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

- rlm-index scores no lower than rlm (paired delta >= -SE): **no** (paired delta -0.084, SE 0.045)
- amortized cost/q(rlm-index) <= 0.5 x cost/q(rlm): **yes** (ratio 0.15: $0.0438 vs $0.2976)

**Hypothesis does NOT hold** on 1 run(s); spec wants 5+ runs.

- diagnosis: classifier accuracy < rlm score -> classification is the ceiling.
