#!/usr/bin/env bash
set -u
cd /home/pavel-fokin/code/personal/rlm-typed
for N in 2 3 4 5; do
  mkdir -p stage_b/full/run$N stage_b/full/runs/B/run$N
  echo "=== RUN $N START $(date -Is) ==="
  env LLM_MODEL=gpt-5.6-terra LLM_ASK_ENDPOINT=responses \
      LLM_INDEX_MODEL=gpt-5.6-luna LLM_INDEX_REASONING=none \
    .venv/bin/python -u run.py --data-dir data --run-id $N --concurrency 6 \
      --modes rlm-index,rlm,stuff \
      --index-path stage_b/full/run$N/index.json \
      --out stage_b/full/results_run$N.csv --runs-dir stage_b/full/runs/B/run$N \
    > stage_b/full/run$N.log 2>&1
  echo "=== RUN $N DONE $(date -Is) rc=$? rows=$(wc -l < stage_b/full/results_run$N.csv 2>/dev/null) ==="
done
echo "=== ALL DONE $(date -Is) ==="
