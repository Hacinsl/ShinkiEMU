# Core coverage records

Maintain sanitized Markdown in the owning producer repository. Extend existing records first. Otherwise use `docs/coverage/` with a sample index and separate pages by engine version and subsystem. Link existing evidence instead of copying it. For a small fix update only the relevant rows. Keep raw traces, dumps, captures, game text, keys, private paths and saves outside version control.

Use stable IDs across all four tables. Record the baseline revision, task scope and primary platform. Mark an unavailable release ID as unknown. The following example rows are synthetic.

## 1. Samples

| Sample | Work and release | Original build, language, patch | Engine group and VM | Format and entry evidence | Differences or unknowns | Validation scope |
|---|---|---|---|---|---|---|
| A | Fixture A, edition 1 | build 1, en, clean | G1 v1 | 16-bit script, entry 0 | Optional audio absent | Windows, all routes |
| B | Fixture B, edition 2 | build 2, ja, clean | G1 v2 | 16-bit script, entry 1 | Different wait default | Windows, all routes |

## 2. Instructions and branches

Inventory each VM instruction, native call and observable subsystem operation. Use a distinct row for each reachable behavioral branch, including operand modes, boundary conditions, error paths and state-dependent outcomes. Give an unconditional operation one row. Link repeated call sites to the same row when their behavior is identical.

Keep separate IDs for different meanings and for unverified correspondences across builds. Two unknown handlers sharing a number are still two candidates. Merge only after comparing the semantics and recording the evidence. Retain the mapping from retired IDs.

| Branch ID | Command or native call | Samples | Condition or operands | Expected return, effects and next state | Implementation | Status | Evidence or gap |
|---|---|---|---|---|---|---|---|
| W1 | 0x12 WAIT | A | duration = 0 | Return immediately | vm/wait | Passed | A-01 |
| W2 | 0x12 WAIT | B | duration = 0 | Yield until next tick | vm/wait | Failed | B-01 |
| W3 | 0x12 WAIT | A, B | duration > 0 | Resume when timer expires | vm/timer | Implemented | Replay pending |
| W4 | 0x12 WAIT | B | cancel during wait | Unknown next state | unresolved | Unknown | Trace cancellation |

## 3. Cross-sample comparison

Add one column per sample. Record branch IDs, differences and evidence for reuse. Distinguish unknown applicability from confirmed absence.

| Operation | A | B | Shared behavior | Variation and open questions |
|---|---|---|---|---|
| WAIT | W1, W3 | W2, W3, W4 | W3, matched timer handlers | Zero differs by VM version. A has no cancel entry. W4 unresolved in B. |

## 4. Regression evidence

Record the build under test, including the selected logical core and Manager where applicable. Link the original comparison, configuration, test case and sanitized checkpoint IDs. Use separate rows for each sample, build, target and scenario. Record missing devices or inaccessible paths explicitly.

| Check | Sample | Target | Build and entry | Scenario and branch | Expected | Observed | Result and evidence |
|---|---|---|---|---|---|---|---|
| A-01 | A | windows-x86_64 | demo rev 1 via Manager | zero wait W1 | Same tick | Same tick | Passed, trace T1 |
| B-01 | B | windows-x86_64 | demo rev 1 via Manager | zero wait W2 | Next tick | Same tick | Failed, trace T2 |

## Counting rules

Use one current state per branch for the stated scope. Keep sample and platform results separate. For a shared row, require evidence across its applicable samples in that scope before marking it passed.

| State | Meaning |
|---|---|
| Unknown | Behavior or applicability still unresolved |
| Analyzed | Expected behavior established, implementation missing |
| Partial | Some required behavior is missing or stubbed |
| Implemented | Complete behavior present on inspection, required verification pending |
| Passed | Original behavior confirmed with current evidence |
| Failed | A valid comparison revealed a discrepancy that remains open |

Let N be distinct applicable branch rows including unresolved candidates. Exclude only demonstrated inapplicable cases with reasons. Count a shared row once in the group total. Count it once for each applicable sample in its own report. Keep unknown dispatch ranges with no known size visible as blind spots.

- Analysis coverage = (N − Unknown) / N.
- Implementation coverage = (Implemented + Passed) / N. Exclude failing, partial, skipped and placeholder behavior, including fabricated returns.
- Verification coverage = Passed / N.

In the example, 3/4 branches are analyzed, 2/4 implemented and 1/4 verified. For instruction totals apply each criterion to **all** applicable branches of a command. Report instruction and branch counts separately. Use “no known items” when N is zero. An incomplete inventory cannot support a completeness claim.

Preserve a dated or revision-bound summary per batch with old and new counts, added or removed rows and reasons. Invalidate affected passes after code, inputs or semantics change. A blocked test leaves verification pending and cannot erase a known failure.
