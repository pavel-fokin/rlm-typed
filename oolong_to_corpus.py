"""
Turn one OOLONG-synth context window into the `rlm` tool's input files.

    uv venv .venv && uv pip install --python .venv -r scripts/requirements.txt
    .venv/bin/python oolong_to_corpus.py            # defaults: agnews, 131072 tokens, window 0

The agnews / 131072-token rows live in test shards 0029 + 0030 of the dataset's
HF parquet export (found by scanning every shard's dataset/context_len columns).
A different --dataset / --context-len needs different shards -- pass --shards.

Writes to --out-dir (default data/):
  corpus.json        [{"id","text"}]  one entry per in-context article
  questions.json     [{"idx","id","question","gold","answer_type","task","task_group","input_subset","type"}]
  taxonomy.txt       comma-separated sorted label set
  gold_labels.json   {"<id>": "<label>"}
  window_rows.jsonl  the raw HF rows for this window (run.py feeds them to the official scorer)
  window_meta.json   {dataset, context_len, context_window_id, num_chunks, num_questions, char_len}
"""

import argparse
import json
import re
from pathlib import Path

from huggingface_hub import hf_hub_download
import pyarrow.parquet as pq

# Each in-context example is exactly one line (the generator replaces newlines
# in the instance text with spaces). See oolong/src/data_gen/oolong-synth/EvalContextWindow.py
BODY_RE = re.compile(r"^Date: .+? \|\| User: .+? \|\| Instance: ")
LABEL_SEP = " || Label: "


def load_window(dataset, context_len, shards, window_index):
    rows = []
    for shard in shards:
        path = hf_hub_download(
            repo_id="oolongbench/oolong-synth",
            repo_type="dataset",
            filename=f"default/test/{shard}",
            revision="refs/convert/parquet",
        )
        for r in pq.read_table(path).to_pylist():
            if r["dataset"] == dataset and str(r["context_len"]) == str(context_len):
                rows.append(r)

    order, groups = [], {}
    for r in rows:
        w = r["context_window_id"]
        groups.setdefault(w, []).append(r)
        if w not in order:
            order.append(w)
    if window_index >= len(order):
        raise SystemExit(f"only {len(order)} windows for {dataset}@{context_len}")
    wid = order[window_index]
    return wid, groups[wid]


def body_lines(text):
    return [ln for ln in text.split("\n") if BODY_RE.match(ln)]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dataset", default="agnews")
    ap.add_argument("--context-len", default="131072")
    ap.add_argument("--window-index", type=int, default=0)
    ap.add_argument("--shards", default="0029.parquet,0030.parquet")
    ap.add_argument("--out-dir", default="data")
    a = ap.parse_args()

    wid, rows = load_window(a.dataset, a.context_len, a.shards.split(","), a.window_index)
    r0 = rows[0]
    texts = body_lines(r0["context_window_text"])
    labelled = body_lines(r0["context_window_text_with_labels"])
    if len(texts) != len(labelled):
        raise SystemExit(f"line count mismatch: {len(texts)} vs {len(labelled)}")

    corpus, gold = [], {}
    for i, (t, l) in enumerate(zip(texts, labelled)):
        prefix, sep, label = l.rpartition(LABEL_SEP)
        if not sep or prefix.rstrip() != t.rstrip():
            raise SystemExit(f"cannot align label on line {i}: {l!r}")
        corpus.append({"id": str(i), "text": t})
        gold[str(i)] = label.strip()

    labels = sorted(set(gold.values()))
    questions = [
        {
            "idx": i,
            "id": r["id"],
            "question": r["question"],
            "gold": r["answer"],
            "answer_type": r["answer_type"],
            "task": r["task"],
            "task_group": r["task_group"],
            "input_subset": r["input_subset"],
            "type": "numeric" if "NUMERIC" in r["answer_type"] else "string",
        }
        for i, r in enumerate(rows)
    ]

    out = Path(a.out_dir)
    out.mkdir(parents=True, exist_ok=True)
    (out / "corpus.json").write_text(json.dumps(corpus, indent=2))
    (out / "questions.json").write_text(json.dumps(questions, indent=2))
    (out / "taxonomy.txt").write_text(",".join(labels))
    (out / "gold_labels.json").write_text(json.dumps(gold, indent=2))
    with (out / "window_rows.jsonl").open("w") as f:
        for r in rows:
            f.write(json.dumps(r) + "\n")
    (out / "window_meta.json").write_text(
        json.dumps(
            {
                "dataset": a.dataset,
                "context_len": a.context_len,
                "context_window_id": wid,
                "num_chunks": len(corpus),
                "num_questions": len(questions),
                "char_len": len(r0["context_window_text"]),
            },
            indent=2,
        )
    )
    print(f"window {wid}: {len(corpus)} chunks, {len(questions)} questions, labels={labels}")


if __name__ == "__main__":
    main()
