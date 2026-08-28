"""Merge v1 stuff+rlm rows with v2 rlm-index rows into stage3/v2/merged_run{N}.csv."""
import csv, pathlib
for n in range(1, 6):
    v1 = list(csv.DictReader(open(f"stage3/results_run{n}.csv")))
    v2 = list(csv.DictReader(open(f"stage3/v2/results_run{n}.csv")))
    keep = [r for r in v1 if r["mode"] in ("stuff", "rlm")]
    keep += [r for r in v2 if r["mode"] == "rlm-index"]
    keep.sort(key=lambda r: (int(r["question_idx"]), ["stuff","rlm","rlm-index"].index(r["mode"])))
    out = pathlib.Path(f"stage3/v2/merged_run{n}.csv")
    with out.open("w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=v1[0].keys())
        w.writeheader(); w.writerows(keep)
    print(f"{out}: {len(keep)} rows ({sum(r['mode']=='rlm-index' for r in keep)} rlm-index)")
