"""
Build the report from the per-run results CSVs (Stage 3 and Run B).

    .venv/bin/python report.py --results-glob "stage3/v2/merged_run*.csv" --verdict tokens
    .venv/bin/python report.py --results-glob "stage_b/full/results_run*.csv" \
        --meta-glob "stage_b/full/meta_run*.json" --published stage_b/published.json \
        --verdict cost --out stage_b/report.md

Table (mode x mean score / tokens per q / calls per q) plus classifier accuracy,
indexing cost, token break-even, published reference, verdict. With --meta-glob
it also prints the header block, cached-input share, per-mode USD cost, and the
dollar break-even.
"""

import argparse
import csv
import glob
import json
import math
import statistics
from pathlib import Path

MODES = ["stuff", "rlm", "rlm-index"]
SENTINELS = {"", "skipped", "error"}

# USD per 1M tokens: (input, cached_input, output). Re-verify before Step 3.
PRICES = {
    "gpt-5.6-terra": (2.00, 0.20, 12.00),
    "gpt-5.6-luna": (0.20, 0.02, 1.20),
    "gpt-5-mini": (0.25, 0.025, 2.00),
}


def load_rows(pattern):
    rows = []
    for path in sorted(glob.glob(pattern)):
        with open(path) as f:
            for r in csv.DictReader(f):
                r["_file"] = path
                # A timeout in a tool mode is a mode failure, not missing data:
                # score it 0 and count it. (stuff timeouts stay "skipped".)
                # Token fields are empty on a killed subprocess, so these rows
                # are kept out of the token/cost aggregation via _timeout.
                if r.get("answer") == "timeout" and r["mode"] != "stuff":
                    r["score"] = "0"
                    r["_timeout"] = True
                rows.append(r)
    if not rows:
        raise SystemExit(f"no results found for {pattern!r}")
    return rows


def num(r, key):
    v = r.get(key, "")
    return float(v) if v not in SENTINELS else None


def toks(r, key):
    v = r.get(key, "")
    return int(v) if v not in SENTINELS else 0


def cost_row(prompt, cached, completion, model):
    p = PRICES.get(model)
    if not p:
        return None
    inp, cin, out = p
    return ((prompt - cached) * inp + cached * cin + completion * out) / 1e6


def paired_delta(rows, mode_a, mode_b):
    """Per-question mean of (score[mode_a] - score[mode_b]) over runs, for the
    (run, question) cells where BOTH modes produced a numeric score (timeout=0
    counts). Pairing on the same question controls for question difficulty, which
    the difference-of-means does not. Returns (per_q_deltas, mean, pstdev, se)."""
    cells = {}  # (file, qidx) -> {mode: score}
    for r in rows:
        s = num(r, "score")
        if s is None:
            continue
        cells.setdefault((r["_file"], r["question_idx"]), {})[r["mode"]] = s
    by_q = {}
    for (_f, q), ms in cells.items():
        if mode_a in ms and mode_b in ms:
            by_q.setdefault(q, []).append(ms[mode_a] - ms[mode_b])
    per_q = [statistics.mean(v) for v in by_q.values()]
    if not per_q:
        return [], None, None, None
    mean = statistics.mean(per_q)
    sd = statistics.pstdev(per_q) if len(per_q) > 1 else 0.0
    se = sd / math.sqrt(len(per_q)) if per_q else 0.0
    return per_q, mean, sd, se


def agg(rows, mode, ask_model):
    rs = [r for r in rows if r["mode"] == mode]
    files = sorted({r["_file"] for r in rs})
    valid = [r for r in rs if num(r, "score") is not None]        # score means (incl. timeout=0)
    metered = [r for r in valid if not r.get("_timeout")]         # token/cost/calls (real usage only)
    n_timeout = sum(1 for r in rs if r.get("_timeout"))
    per_run_mean, per_run_cost, per_run_tok = [], [], []
    for f in files:
        fr = [r for r in valid if r["_file"] == f]
        mr = [r for r in metered if r["_file"] == f]
        if fr:
            per_run_mean.append(statistics.mean(num(r, "score") for r in fr))
        if not mr:
            continue
        per_run_tok.append(statistics.mean(
            toks(r, "prompt_tokens") + toks(r, "completion_tokens") for r in mr))
        costs = [cost_row(toks(r, "prompt_tokens"), toks(r, "cached_tokens"),
                          toks(r, "completion_tokens"), ask_model) for r in mr]
        if all(c is not None for c in costs):
            per_run_cost.append(statistics.mean(costs))
    cached = sum(toks(r, "cached_tokens") for r in metered)
    prompt = sum(toks(r, "prompt_tokens") for r in metered)
    return {
        "n_total": len(rs), "n_valid": len(valid), "n_timeout": n_timeout,
        "mean_score": statistics.mean(num(r, "score") for r in valid) if valid else None,
        "tokens_per_q": statistics.mean(per_run_tok) if per_run_tok else None,
        "calls_per_q": statistics.mean(toks(r, "calls") for r in metered) if metered else None,
        "per_run_mean": per_run_mean,
        "run_mean": statistics.mean(per_run_mean) if per_run_mean else None,
        "run_std": statistics.pstdev(per_run_mean) if len(per_run_mean) > 1 else 0.0,
        "cost_per_q": statistics.mean(per_run_cost) if per_run_cost else None,
        "per_run_cost": per_run_cost,
        "cached_share": (cached / prompt) if prompt else 0.0,
    }


def fmt(x, spec=".3f"):
    return "n/a" if x is None else format(x, spec)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--results-glob", default="stage3/results_run*.csv")
    ap.add_argument("--meta-glob", default=None,
                    help="meta_run*.json glob (default: beside the results glob)")
    ap.add_argument("--data-dir", default="data")
    ap.add_argument("--published", default="stage3/published.json")
    ap.add_argument("--verdict", choices=["tokens", "cost"], default="tokens")
    ap.add_argument("--out", default="stage3/report.md")
    a = ap.parse_args()

    rows = load_rows(a.results_glob)
    n_runs = len({r["_file"] for r in rows})
    n_q = len({r["question_idx"] for r in rows})

    meta_glob = a.meta_glob or str(Path(a.results_glob).parent / "meta_run*.json")
    metas = [json.loads(Path(p).read_text()) for p in sorted(glob.glob(meta_glob))]
    m0 = metas[0] if metas else {}
    ask_model = m0.get("ask_model", "gpt-5-mini")
    index_model = m0.get("index_model", ask_model)

    stats = {m: agg(rows, m, ask_model) for m in MODES}
    rlm, rlmi = stats["rlm"], stats["rlm-index"]

    # classifier accuracy + index cost: from metas if present, else data-dir files
    if metas:
        accs = [mt["classifier_accuracy"]["frac"] for mt in metas]
        clf_line = f"mean {statistics.mean(accs):.4f} (min {min(accs):.4f}, max {max(accs):.4f}) over {len(accs)} runs"
        clf_acc = statistics.mean(accs)
        ic = [mt["index_cost"] for mt in metas]
        idx_prompt = statistics.mean(c.get("prompt_tokens", 0) for c in ic)
        idx_cached = statistics.mean(c.get("cached_tokens", 0) for c in ic)
        idx_compl = statistics.mean(c.get("completion_tokens", 0) for c in ic)
        idx_calls = statistics.mean(c.get("calls", 0) for c in ic)
    else:
        clf_line = (Path(a.data_dir) / "classifier_accuracy.txt").read_text().strip()
        clf_acc = float(clf_line.split("=")[-1])
        c = json.loads((Path(a.data_dir) / "index_cost.json").read_text())
        idx_prompt, idx_cached = c.get("prompt_tokens", 0), c.get("cached_tokens", 0)
        idx_compl, idx_calls = c.get("completion_tokens", 0), c.get("calls", 0)
    idx_tok = idx_prompt + idx_compl
    idx_usd = cost_row(idx_prompt, idx_cached, idx_compl, index_model)

    # break-even
    saving_tok = (rlm["tokens_per_q"] - rlmi["tokens_per_q"]) if rlm["tokens_per_q"] and rlmi["tokens_per_q"] else None
    be_tok = math.ceil(idx_tok / saving_tok) if saving_tok and saving_tok > 0 else None
    saving_usd = (rlm["cost_per_q"] - rlmi["cost_per_q"]) if rlm["cost_per_q"] and rlmi["cost_per_q"] else None
    be_usd = math.ceil(idx_usd / saving_usd) if (idx_usd and saving_usd and saving_usd > 0) else None

    # per answer_type x mode
    qmeta = {q["idx"]: q for q in json.loads((Path(a.data_dir) / "questions.json").read_text())}
    at = {}
    for r in rows:
        t = qmeta[int(r["question_idx"])]["answer_type"].replace("ANSWER_TYPE.", "")
        s = num(r, "score")
        if s is not None:
            at.setdefault(t, {}).setdefault(r["mode"], []).append(s)

    published = json.loads(Path(a.published).read_text())

    # verdict — accuracy is decided by the PAIRED per-question delta (controls for
    # question difficulty); the run-to-run pstdev is reported separately as a
    # stability measure, not used for the accuracy verdict.
    pd_list, pd_mean, pd_sd, pd_se = paired_delta(rows, "rlm-index", "rlm")
    run_noise = rlm["run_std"] + rlmi["run_std"]          # stability only
    score_delta = pd_mean                                  # paired mean Δ (rlm-index − rlm)
    score_ok = pd_mean is not None and pd_mean >= -pd_se   # not significantly below 0 (1·SE)
    if a.verdict == "tokens":
        cost_ok = be_tok is not None and be_tok <= 3
        cost_clause = f"break-even <= 3 questions: **{'yes' if cost_ok else 'no'}** (k = {be_tok})"
    else:
        amort = (rlmi["cost_per_q"] + idx_usd / n_q) if (rlmi["cost_per_q"] is not None and idx_usd) else None
        ratio = (amort / rlm["cost_per_q"]) if (amort is not None and rlm["cost_per_q"]) else None
        cost_ok = ratio is not None and ratio <= 0.5
        cost_clause = (f"amortized cost/q(rlm-index) <= 0.5 x cost/q(rlm): **{'yes' if cost_ok else 'no'}** "
                       f"(ratio {fmt(ratio, '.2f')}: ${fmt(amort, '.4f')} vs ${fmt(rlm['cost_per_q'], '.4f')})")
    holds = score_ok and cost_ok

    diags = []
    if score_delta is not None and score_delta < -pd_se:
        if clf_acc >= (rlm["run_mean"] or 0):
            diags.append("rlm-index below rlm but classifier accuracy >= rlm score -> aggregation problem; read transcripts.")
        else:
            diags.append("classifier accuracy < rlm score -> classification is the ceiling.")
    if a.verdict == "tokens" and be_tok and be_tok > 3:
        diags.append("break-even > 3 -> the index is too expensive for this corpus.")
    if a.verdict == "cost" and not cost_ok:
        diags.append("cost clause fails; report the ratio and break-even, tune nothing this run.")

    L = []
    L.append(f"# Report - rlm-typed on OOLONG-synth ({n_runs} run(s))\n")
    win = m0.get("window", {})
    if metas:
        ar = m0.get("ask_reasoning_sent") or {}
        ar_str = ("[" + ", ".join(f"{m}={ar.get(m) or 'default'}" for m in MODES if m in ar) + "]"
                  if ar else (m0.get("ask_reasoning") or "default"))
        L.append(f"- **window:** {win.get('dataset', '?')}, {win.get('context_len', '?')} tokens, {n_q} questions x {len(MODES)} modes")
        L.append(f"- **ask:** {ask_model} reasoning={ar_str}")
        L.append(f"- **index:** {index_model} reasoning={m0.get('index_sent_reasoning') or m0.get('index_reasoning') or 'default'}")
        fps = sorted({mt.get("prompt_fp") for mt in metas if mt.get("prompt_fp")})
        L.append(f"- **prompts:** {m0.get('prompt_version', '?')} (fp {'/'.join(fps) if fps else '?'})"
                 + ("  **[MISMATCH across runs]**" if len(fps) > 1 else ""))
    else:
        L.append(f"Window: {published.get('benchmark', 'OOLONG-synth')}. Model: {ask_model}.")
    L.append(f"- **classifier accuracy:** {clf_line}  (gpt-5-mini Stage 3: 0.8135)")
    L.append("")

    L.append("| mode | mean score | tokens / q | calls / q | cached share | $ / q |")
    L.append("|---|---:|---:|---:|---:|---:|")
    for m in MODES:
        s = stats[m]
        L.append(f"| {m} | {fmt(s['mean_score'])} | {fmt(s['tokens_per_q'], ',.0f')} | "
                 f"{fmt(s['calls_per_q'], '.1f')} | {fmt(s['cached_share'], '.0%')} | "
                 f"{('$' + fmt(s['cost_per_q'], '.4f')) if s['cost_per_q'] is not None else 'n/a'} |")
    L.append("")

    L.append(f"- **indexing cost:** {idx_tok:,.0f} tokens "
             f"({idx_prompt:,.0f} prompt / {idx_cached:,.0f} cached / {idx_compl:,.0f} completion, "
             f"{idx_calls:,.0f} calls)"
             + (f" = ${idx_usd:.4f} at {index_model} rates" if idx_usd else ""))
    if saving_tok:
        L.append(f"- **rlm-index saves** {saving_tok:,.0f} tokens/q vs rlm"
                 + (f" (${saving_usd:.4f}/q)" if saving_usd else ""))
    L.append(f"- **break-even (tokens):** {('k = ' + str(be_tok) + ' questions') if be_tok else 'none'}")
    if be_usd is not None:
        L.append(f"- **break-even (USD):** k = {be_usd} questions")
    L.append("")

    L.append("## Accuracy: paired per-question delta (rlm-index - rlm)\n")
    if pd_mean is not None:
        L.append(f"- mean paired delta: **{pd_mean:+.3f}**  (SE {pd_se:.3f} over {len(pd_list)} questions, "
                 f"question-spread pstdev {pd_sd:.3f})")
        L.append(f"- accuracy verdict rule: holds iff mean paired delta >= -SE  -> "
                 f"**{'holds' if score_ok else 'fails'}**")
    L.append("")
    L.append("## Per-run mean score (stability, not the accuracy verdict)\n")
    L.append("| mode | per-run means | mean | pstdev |")
    L.append("|---|---|---:|---:|")
    for m in MODES:
        s = stats[m]
        pr = ", ".join(f"{x:.3f}" for x in s["per_run_mean"]) or "n/a"
        L.append(f"| {m} | {pr} | {fmt(s['run_mean'])} | {fmt(s['run_std'])} |")
    rm_delta = (rlmi["run_mean"] - rlm["run_mean"]) if (rlm["run_mean"] is not None and rlmi["run_mean"] is not None) else None
    if rm_delta is not None:
        L.append(f"\nrlm-index - rlm (run means): {rm_delta:+.3f}, combined run pstdev {run_noise:.3f} "
                 f"(stability indicator only).")
    L.append("")

    L.append("## Mean score by answer type\n")
    L.append("| answer_type | stuff | rlm | rlm-index |")
    L.append("|---|---:|---:|---:|")
    for t in sorted(at):
        cells = [fmt(statistics.mean(at[t][m]), ".2f") if at[t].get(m) else "n/a" for m in MODES]
        L.append(f"| {t} | {cells[0]} | {cells[1]} | {cells[2]} |")
    n_err = sum(1 for r in rows if r["score"] == "error")
    n_skip = sum(1 for r in rows if r["score"] == "skipped")
    if n_err or n_skip:
        L.append(f"\n_Excluded from means: {n_err} error, {n_skip} skipped (of {len(rows)})._")
    tmo = {m: stats[m].get("n_timeout", 0) for m in MODES}
    if any(tmo.values()):
        parts = ", ".join(f"{m}: {tmo[m]}" for m in MODES if tmo[m])
        L.append(f"\n_mode failures (timeout, scored 0): {sum(tmo.values())} ({parts}). "
                 f"Killed subprocesses leave no token record, so the cost of these "
                 f"rows is understated in exactly the mode(s) shown._")
    L.append("")

    L.append("## Reference\n")
    L.append(f"Source: {published.get('source', '')}\n")
    L.append("| system | mean score | note |")
    L.append("|---|---:|---|")
    for r in published.get("rows", []):
        L.append(f"| {r['system']} | {r['mean_score']:.3f} | {r.get('note', r.get('cost_usd', ''))} |")
    if published.get("note"):
        L.append(f"\n> {published['note']}")
    L.append("")

    L.append("## Verdict\n")
    L.append(f"- rlm-index scores no lower than rlm (paired delta >= -SE): **{'yes' if score_ok else 'no'}** "
             f"(paired delta {fmt(score_delta, '+.3f')}, SE {fmt(pd_se, '.3f')})")
    L.append(f"- {cost_clause}")
    L.append(f"\n**Hypothesis {'HOLDS' if holds else 'does NOT hold'}** on {n_runs} run(s)"
             + ("." if n_runs >= 5 else "; spec wants 5+ runs."))
    for d in diags:
        L.append(f"\n- diagnosis: {d}")
    L.append("")

    report = "\n".join(L)
    Path(a.out).write_text(report)
    print(report)
    print(f"\n(wrote {a.out})")


if __name__ == "__main__":
    main()
