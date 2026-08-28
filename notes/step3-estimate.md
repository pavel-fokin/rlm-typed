# Step 3 cost estimate

## n = 25, not 75

The OOLONG agnews window (context_window_id 30021) has **25 question
templates**. A run evaluates each in 3 modes = **75 asks**, but only **25
questions per mode**. Cost projections multiply a mode's $/q by 25, never by 75.

An earlier version of this file multiplied by 75 per mode — a 3x overcount. That
error, not "Step 2's 12 questions were the worst case", is the main reason the
projection fell from ~$260 to ~$70. The worst-case-subset effect is real but
second order (it moved `rlm` $/q from $0.46 to $0.30).

## Per-question cost

| mode | $/q Step 2 (12 q) | $/q run 1 (25 q) | notes |
|---|---:|---:|---|
| stuff | 0.2297 | 0.2220 | 0% cached both times |
| rlm | 0.4583 | 0.2976 | 10.4 calls/q on the full set vs 14.8 on the hard 12 |
| rlm-index | 0.0041 | 0.0427 | USER q's (q12,13,22-24) get no leverage from a label index; 3.5 calls/q; 1 timeout |
| index (Luna) | 0.028 once/run | 0.028 once/run | 69 calls, reasoning=none |

## Projection — 5 runs x 25 questions x 3 modes

Using run 1 actuals:

| line | cost |
|---|---:|
| stuff  5 x 25 x $0.2220 | $27.8 |
| rlm  5 x 25 x $0.2976 | $37.2 |
| rlm-index  5 x 25 x $0.0427 | $5.3 |
| index  5 x $0.028 | $0.14 |
| **TOTAL** | **~$70** |
| without `stuff` | **~$43** |

Using Step 2 $/q instead (upper bound on `rlm`): stuff $28.7 / rlm $57.3 /
rlm-index $0.5 / index $0.14 = **~$87**.

Well under the plan's $400 stop-line either way.

## Caveats

1. **Dashboard cross-check (spec 2.4) still open.** report.py cost has never been
   compared against the provider dashboard (no dashboard access here). Run 1
   reads $14.04 from token counts; a healthy dashboard reading for today's window
   is ~$14-18. ~$42+ would mean the per-mode math is wrong and Step 3 stops.
2. **Timeouts under-report cost.** A killed `rlm ask` leaves no token record, so
   the true bill is run-1 tokens + the untracked cost of q13 rlm-index's ~30 min
   of Terra calls (est. $1-3). This understates `rlm-index` $/q — the mode the
   cost criterion runs on. At ratio 0.15 the verdict is unaffected; state it in
   the report anyway.
3. **`stuff` caching** stayed at 0% in run 1, as in Step 2. Already priced
   uncached.

## Options for Step 3

- **Full 5 x 3** — ~$70-87.
- **Drop `stuff`** (not part of the hypothesis; mini `stuff` reference exists) —
  ~$43-58.
- **3 runs** — ~$42-52 full. Weaker than the spec's "5+" for a noise estimate.
