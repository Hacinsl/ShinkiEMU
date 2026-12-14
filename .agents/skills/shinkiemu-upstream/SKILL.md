---
name: shinkiemu-upstream
description: Use for third-party ShinkiEMU core fixes, upstream PR routing, fork synchronization and preserving contributor credit when forwarding patches.
---

# Contribute a portable fix

Identify the original repository from [core inventory](../../../build/cores.toml), the [reviewed producer](../../../build/core-producers.toml), remotes and history. Verify actual bases and branches. Check existing work, license, contribution rules, AI policy and any CLA or DCO requirements before preparing a submission.

## Find the owner

Compare standalone upstream and the Manager-loaded artifact with equivalent inputs, configuration and versions where available. Record gaps. Failure to run upstream is not proof of an adapter bug.

- General script, resource, rendering or save fixes belong upstream. Discuss new embedding APIs before a large redesign.
- CoreKit glue, host integration and producer packaging belong to the adapter repository. Shared ABI changes belong to ShinkiEMU-CoreKit. Scanning and core selection belong to Manager.
- Release-specific data or recipes belong to shinki-metadata. Use shinkiemu-patch for recipes.

Split mixed fixes into independently reviewable changes. Base upstream work on clean upstream history without adapter or CI baggage. Keep temporary downstream picks traceable and check for equivalent patches when syncing. Preserve published history. Test the native regression and the real producer artifact through Manager, reporting exact targets and gaps.

## Preserve credit

Prefer submission by the contributor. Offer maintainer forwarding when requested. Prepare a draft in the target project's language with origin links, reproduction, checks and any required AI disclosure. Respect policies restricting AI work. If blocked, explain what can be shared instead.

For forwarding, inspect source commits and public identity preferences. Prefer `git cherry-pick -x` for portable commits and verify origin links after conflict resolution. Keep Git Author distinct from Committer and PR opener. Put maintainer changes in separate commits where practical. Preserve valid attribution and sign-offs. Never invent signatures, consent, DCO certification or authorship from tool use.

Credit actual co-authors with their approved identity. Credit reporting and testing separately with permission. Review the final diff, author emails and trailers before forwarding or squashing. Flag potential loss of attribution and avoid promising GitHub credit. Follow [community routing](../../../AGENTS.md) before publishing.
