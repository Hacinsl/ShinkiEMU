---
name: shinkiemu-patch
description: Use for ShinkiEMU Luau patch recipes and release bindings.
---

# Luau patches

Use the [Metadata guide](../../../docs/en/metadata.md) and [patch implementation](../../../Source/Tools/shinki-emu-patch). Verify recipe rights and resource provenance. Bind catalog recipes to the exact original edition using relative paths, sizes and SHA-256. Declare each download's HTTPS URL, digest and size. Local scripts can use a sibling `<stem>.patch.json` release array. Without it the script must validate its inputs. Check that a mismatched or ambiguous edition fails before publishing output.

## Protect the installation

- Work on clean disposable copies outside the user library. Preview the output tree against the input and account for additions, changes, deletions and retained files. Verify the intended receipt, configuration and actual game behavior.
- [In-place application](../../../Source/Tools/shinki-emu-patch/src/inplace.rs) can move omitted ordinary files into backup and remove them from the active game. Explicitly retain required files. Stop on unexpected deletions, save changes or output overlap. Never test on original game data.
- For in-place recipes check cancellation and failure before commit, then apply and restore on a copy. Compare original file hashes and verify added files disappear. On a separate copy modify a patched file and confirm restore refuses the conflict while retaining the backup. Never force a restore over user changes. See [transaction tests](../../../Source/Tools/shinki-emu-patch/tests/transactions.rs).

Use [shinkiemu-upstream](../shinkiemu-upstream/SKILL.md) for general third-party engine defects. Draft release-specific recipes for shinki-metadata under [community routing](../../../AGENTS.md).
