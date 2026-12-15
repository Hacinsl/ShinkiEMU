# Upstream and adapter comparison

Use this with the [shared coverage tables](../../shinkiemu-new-core/references/coverage-tables.md). Keep ShinkiEMU records in the producer checkout, separate from portable upstream changes.

## Establish the comparison

Record the original release and engine build, actual upstream repository and revision, adapter revision, CoreKit pin, Manager build and target. Check [producer pins](../../../../build/core-producers.toml) separately from [upstream attribution and targets](../../../../build/cores.toml). Record any local changes affecting the comparison.

For each sample, compare the original, the matching standalone upstream, and the packaged adapter on equivalent copies with the same language, configuration, initial state and actions. Keep results in separate regression rows. Trace where the first difference appears. If an executable or platform is unavailable, distinguish source evidence from an observed run.

## Preserve the supported set

- Trace Manager discovery and selection separately from upstream detection, profiles, resource mount, decoding and startup. For multi-core packages verify the selected logical implementation.
- Compare defaults, optional archives, format variants, localized resources, profile selection, save identity, configuration migration and missing-input behavior. Exercise a second applicable sample when changing shared selection rules.
- Keep upstream's genuine format, version and profile checks. An adapter-only filename, title, hash or store ID restriction can exclude valid input. Never substitute a known title when identity is missing.
- Check embedding boundaries such as event ordering, timing, coordinate mapping, native dialogs, audio devices, video dependencies, cancellation and session teardown. Recheck standalone and hosted behavior after the fix.

## Attribute each gap

| First divergence | Where to investigate |
|---|---|
| Original works, matching upstream differs | Upstream feature or defect. Reproduce there and separate the portable fix. |
| Upstream works, adapter differs | Configuration translation, host glue, dependencies and package contents. |
| Standalone runner works, Manager rejects the directory or family | Manager recognition, package selection and family binding. |
| Both engines need edition data | Original files, upstream profile mechanism, release preset or recipe. |
| Evidence is missing or contradictory | Record the unresolved comparison and the smallest test that distinguishes the causes. |

An upstream gap remains visible in the original-behavior audit even when the adapter matches upstream. Preserve an existing upstream audit by linking its exact revision and mapping applicable branch IDs. Recheck mappings when the implementation or sample changes.
