# Audit before implementation

Use this workflow for both first-party cores and upstream adapters. Keep the requested task boundary. For an audit-only request deliver the findings without starting implementation.

## Set the scope

| Task | Establish before coding |
|---|---|
| First port | All supplied samples, entry points, reachable commands, native services, UI and exit paths. Follow the grouping procedure below. |
| New capability | Every entry, branch, shared dependency, exit and restore path for that capability across applicable samples. Reuse current audit evidence. |
| Routine fix | Reproduce the mismatch where possible, trace affected paths and callers, and identify other samples sharing them. Update only the affected records. |

Work on isolated copies. Preserve the original data and saves. Use the [coverage tables](coverage-tables.md) throughout. For adapters also use the [upstream comparison](../../shinkiemu-integrate-existing-core/references/adapter-audit.md).

## First port with one or more samples

1. **Analyze every sample independently.** Identify the edition, original build, language, patches and actual game root. Trace startup, archive mounting, script entry, VM dispatch, resource decoding, native services and save identity using available source, original program, scripts and assets. Record evidence and uncertainty for each sample, including ones that cannot boot. Avoid assuming the first sample defines the rest.
2. **Classify after the individual analyses.** Compare script structure, operand decoding, dispatch, control flow, native calls, version markers and resource formats. Group by engine family and compatible VM, retaining separate versions and variants. A shared archive signature or publisher alone is weak evidence. Keep unresolved samples separate with the missing discriminator.
3. **Resolve scope before group implementation.** Present groups, members, evidence, conflicting signals, existing producers and suggested reuse. For multiple engine families or incompatible VMs, ask which groups to port and wait for that choice unless already specified. Keep compatible variants together. With one confirmed group proceed directly. Do not silently assign uncertain samples or discard them from the report.
4. **Audit each selected group, then cross-check.** Trace the complete command set and subsystem paths for that group. Build the union of observed behavior and mark each sample's applicability. Compare even identical opcode numbers for argument layout, defaults, stack effects, return values, ordered side effects, state changes, waits, resume and failure. Separate incompatible meanings. Share code only where the evidence supports it.

## Establish a baseline

Map original entry points to handlers and observable outcomes, including indirect calls, native UI, optional features, errors, cancellation, re-entry and unlock conditions. Include commands found in dispatch but absent from a particular script. Record unresolved targets and uncertain reachability. Use targeted runtime probes for questions static analysis cannot answer.

Compare each branch against the current core, SDK and host. Identify the owning layer, missing behavior, dependencies and reproduction checkpoints. Report the initial counts, blind spots and ordered work before implementing. A missing runtime sample limits verification. Continue independently analyzable work.

## Iterate

Prioritize dependencies and common blockers, then variant-specific gaps. Each batch should have a reproducible expected outcome. Implement it, test normal and failure branches, and [regress every affected sample](behavior-validation.md). If new evidence changes the inventory, revise the denominator and preserve the previous counts.

After each batch update the producer records and report the verified change, coverage delta, regressions, remaining gaps and next batch. Continue automatically within the selected scope. Ask when new evidence splits the engine groups or a consequential architecture or compatibility choice remains unresolved. When blocked, report the exact evidence or environment missing and continue independent cases.
