"""
Run `rlm index` once, then every question x every mode, scoring each answer with
OOLONG's own `synth_process_response`.

    git clone https://github.com/abertsch72/oolong ./oolong
    uv venv .venv && uv pip install --python .venv -r scripts/requirements.txt
    .venv/bin/python oolong_to_corpus.py      # writes data/
    cargo build --release
    .venv/bin/python run.py                   # reads .env for LLM_*

Outputs:
  results.csv                 run_id,question_idx,question_id,mode,answer,gold,score,prompt_tokens,completion_tokens,calls
  runs/<mode>/<idx>.json       transcript of each ask
  data/index.json             the typed index
  data/index_cost.json        indexing token/call cost
  data/classifier_accuracy.txt
"""

import argparse
import csv
import json
import os
import subprocess
import sys
import threading
import types
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def load_scorer(oolong_dir):
    """Import oolong's synth_process_response without its heavy optional deps."""
    for m in ("litellm", "jsonlines", "tiktoken", "transformers"):
        sys.modules.setdefault(m, types.ModuleType(m))
    sys.modules["transformers"].AutoTokenizer = object
    import dateutil.parser  # noqa: F401  (populates dateutil.parser for the DATE branch)

    sys.path.insert(0, str(Path(oolong_dir) / "src" / "eval"))
    from eval_helpers import synth_process_response

    return synth_process_response


def read_env(path=".env"):
    env = {}
    p = Path(path)
    if p.exists():
        for line in p.read_text().splitlines():
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                k, v = line.split("=", 1)
                env[k.strip()] = v.strip()
    return env


def rlm(binary, args, timeout):
    return subprocess.run([binary, *args], capture_output=True, text=True, timeout=timeout)


def last_json_line(text):
    return json.loads(text.strip().splitlines()[-1])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data-dir", default="data")
    ap.add_argument("--bin", default="./target/release/rlm")
    ap.add_argument("--out", default="results.csv")
    ap.add_argument("--runs-dir", default="runs")
    ap.add_argument("--oolong-dir", default="oolong")
    ap.add_argument("--modes", default="stuff,rlm,rlm-index")
    ap.add_argument("--run-id", type=int, default=1)
    ap.add_argument("--stuff-token-budget", type=int, default=250_000)
    ap.add_argument("--ask-timeout", type=int, default=1800)
    ap.add_argument("--index-timeout", type=int, default=5400)
    ap.add_argument("--max-questions", type=int, default=0, help="0 = all; else smoke-test the first N")
    ap.add_argument("--skip-index", action="store_true",
                    help="reuse an existing index file instead of re-running `rlm index`")
    ap.add_argument("--concurrency", type=int, default=1,
                    help="how many `rlm ask` subprocesses to run at once")
    ap.add_argument("--index-path", default=None,
                    help="where to write/read index.json (default: <data-dir>/index.json). "
                         "index_cost.json and classifier_accuracy.txt land beside it.")
    a = ap.parse_args()

    data = Path(a.data_dir)
    corpus_path = str(data / "corpus.json")
    idx_path = str(Path(a.index_path) if a.index_path else data / "index.json")
    idx_dir = Path(idx_path).parent
    idx_dir.mkdir(parents=True, exist_ok=True)
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    questions = json.loads((data / "questions.json").read_text())
    taxonomy = (data / "taxonomy.txt").read_text().strip()
    gold_labels = json.loads((data / "gold_labels.json").read_text())
    meta_window = json.loads((data / "window_meta.json").read_text())
    rows_by_id = {}
    with (data / "window_rows.jsonl").open() as f:
        for line in f:
            r = json.loads(line)
            rows_by_id[r["id"]] = r

    if a.max_questions:
        questions = questions[: a.max_questions]

    env = {**read_env(), **os.environ}
    ask_model = env.get("LLM_MODEL", "unknown")
    ask_reasoning = env.get("LLM_REASONING", "")
    index_model = env.get("LLM_INDEX_MODEL", ask_model)
    index_reasoning = env.get("LLM_INDEX_REASONING", "")
    score_fn = load_scorer(a.oolong_dir)
    modes = a.modes.split(",")

    # 1. index (once per run)
    cost_path = idx_dir / "index_cost.json"
    if a.skip_index and Path(idx_path).exists():
        print(f"index: reusing {idx_path}")
        idx_cost = json.loads(cost_path.read_text()) if cost_path.exists() else {}
    else:
        r = rlm(a.bin, ["index", "--corpus", corpus_path, "--taxonomy", taxonomy,
                        "--out", idx_path], timeout=a.index_timeout)
        if r.returncode != 0:
            sys.exit(f"index failed:\n{r.stderr}")
        idx_cost = last_json_line(r.stdout)
        cost_path.write_text(json.dumps(idx_cost, indent=2))
        print("index:", idx_cost)

    # 2. classifier accuracy
    index = json.loads(Path(idx_path).read_text())
    correct = sum(1 for k, v in gold_labels.items() if index.get(k) == v)
    acc = correct / len(gold_labels)
    (idx_dir / "classifier_accuracy.txt").write_text(f"{correct}/{len(gold_labels)} = {acc:.4f}\n")
    print(f"classifier accuracy: {correct}/{len(gold_labels)} = {acc:.4f}")

    # 3. ask -- every (question, mode) pair, up to --concurrency at once
    stuff_too_big = meta_window["char_len"] / 4 > a.stuff_token_budget
    fields = ["run_id", "question_idx", "question_id", "mode", "answer", "gold",
              "score", "prompt_tokens", "cached_tokens", "completion_tokens", "calls"]
    print_lock = threading.Lock()
    seen_reasoning = {}  # mode -> reasoning_effort the binary actually sent
    seen_fp = set()      # prompt fingerprints seen across asks (should be one)

    def do_one(q, mode):
        row = dict.fromkeys(fields, "")
        row.update(run_id=a.run_id, question_idx=q["idx"], question_id=q["id"],
                   mode=mode, gold=q["gold"])
        if mode == "stuff" and stuff_too_big:
            row.update(score="skipped", answer="context-too-large")
            return row

        cmd = ["ask", "--corpus", corpus_path, "--mode", mode,
               "--question", q["question"],
               "--transcript", str(Path(a.runs_dir) / mode / f"{q['idx']}.json")]
        if mode == "rlm-index":
            cmd += ["--index", idx_path]

        try:
            r = rlm(a.bin, cmd, timeout=a.ask_timeout)
        except subprocess.TimeoutExpired:
            row.update(score="skipped" if mode == "stuff" else "error", answer="timeout")
            return row
        if r.returncode != 0:
            row.update(score="skipped" if mode == "stuff" else "error",
                       answer=r.stderr.strip()[:500])
            return row

        res = last_json_line(r.stdout)
        seen_reasoning[mode] = res.get("reasoning")
        if res.get("prompt_fp"):
            seen_fp.add(res["prompt_fp"])
        scored = score_fn(rows_by_id[q["id"]], res["answer"], ask_model)
        row.update(answer=res["answer"], score=scored["score"],
                   prompt_tokens=res["prompt_tokens"],
                   cached_tokens=res.get("cached_tokens", 0),
                   completion_tokens=res["completion_tokens"], calls=res["calls"])
        with print_lock:
            print(f"q{q['idx']:>2} {mode:<10} score={str(row['score']):<8} "
                  f"calls={res['calls']:<3} ans={res['answer'][:60]!r}", flush=True)
        return row

    # group by mode so `stuff` calls are contiguous -> provider prompt cache stays warm
    jobs = [(q, mode) for mode in modes for q in questions]
    with ThreadPoolExecutor(max_workers=max(1, a.concurrency)) as pool:
        out_rows = list(pool.map(lambda jm: do_one(*jm), jobs))
    out_rows.sort(key=lambda r: (r["question_idx"], modes.index(r["mode"])))

    with open(a.out, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields)
        w.writeheader()
        w.writerows(out_rows)

    # per-run meta for report.py
    meta = {
        "run_id": a.run_id,
        "prompt_version": idx_cost.get("prompt_version"),
        "prompt_fp": idx_cost.get("prompt_fp"),
        "prompt_fp_asks": sorted(seen_fp),  # >1 entry means prompts drifted mid-run
        "ask_model": ask_model,
        "ask_reasoning": ask_reasoning,
        "ask_reasoning_sent": seen_reasoning,  # per mode, as the binary sent it
        "index_model": index_model,
        "index_reasoning": index_reasoning,
        "index_sent_reasoning": idx_cost.get("reasoning"),
        "index_cost": idx_cost,
        "classifier_accuracy": {"correct": correct, "total": len(gold_labels), "frac": acc},
        "window": {k: meta_window[k] for k in ("dataset", "context_len", "num_questions")
                   if k in meta_window},
    }
    (Path(a.out).parent / f"meta_run{a.run_id}.json").write_text(json.dumps(meta, indent=2))
    print(f"wrote {a.out} ({len(out_rows)} rows)")


if __name__ == "__main__":
    main()
