# Stage 1 acceptance (spec §1.7)

A 20-entry corpus with 3 labels: `cooking` (ids 0–6), `astronomy` (ids 7–13),
`personal-finance` (ids 14–19). Gold labels in `test-corpus/gold_accept.json`.

## Setup

```sh
cp .env.example .env      # then fill in LLM_API_KEY (base URL + model already set)
cargo build --release
cargo test                # pure-function unit tests, no network
BIN=./target/release/rlm
```

## 1. index

```sh
$BIN index \
  --corpus test-corpus/corpus_accept.json \
  --taxonomy "cooking,astronomy,personal-finance" \
  --out index.json
```

Expect a JSON line with `calls == 20` and non-zero token counts.
Check ≥ 18 / 20 labels match the gold:

```sh
python3 - <<'EOF'
import json
got = json.load(open("index.json"))
gold = json.load(open("test-corpus/gold_accept.json"))
ok = sum(got.get(k) == v for k, v in gold.items())
print(f"{ok}/20 correct")
assert ok >= 18
EOF
```

## 2. ask — every mode, two question shapes

`$MODE` in `stuff`, `rlm`, `rlm-index` (the last needs `--index index.json`):

```sh
$BIN ask --corpus test-corpus/corpus_accept.json --mode $MODE \
  [--index index.json] \
  --question "How many entries are about astronomy?"

$BIN ask --corpus test-corpus/corpus_accept.json --mode $MODE \
  [--index index.json] \
  --question "List the ids of the entries about astronomy."
```

Expect:

- count question → answer conveys **7**.
- list question → answer contains ids **7, 8, 9, 10, 11, 12, 13**.
- `stuff`: `calls == 1`. `rlm` / `rlm-index`: `1 < calls <= 50`.
- all `prompt_tokens` / `completion_tokens` > 0.

Accepted when all three modes answer both shapes correctly, the classifier
scores ≥ 18/20, and every token/call count is non-zero and plausible.
