# Classify the failure before grading

Use the [current report fields](report.md). Preserve each observed checkpoint, even when a later step fails. Track test depth separately from compatibility. A nonzero exit, timeout or changed pixel hash alone cannot determine a grade.

## Find the first failing step

Inspect the exit status, relevant diagnostic, script timing and actual frames. Compare the same case with one variable changed. Record the original failure as well as the retry. If correcting a test setup makes the problem disappear, grade only the valid run and retain the setup error in the local record. If the cause is still ambiguous, keep the grade pending.

| Observation | Next action |
|---|---|
| CLI syntax, replay assertion or baseline mismatch | Check the binary's help, input sequence, timing, coordinates and expected state. Standalone exit 2 indicates syntax and 3 indicates a comparison or assertion failure. Investigate the actual difference. |
| Unsupported null audio, unavailable device, missing dependency, storage failure | Correct the environment or record a blocked check. A null sink cannot demonstrate audible sound. |
| Wrong architecture, archive digest, ABI, package or logical implementation | Verify the matching artifact before testing. Keep a delivery or selection defect separate. |
| Manager reports `SHINKI_EMU_GAME_ENGINE_UNRECOGNIZED` or `SHINKI_EMU_FAMILY_BINDING_MISMATCH` | Verify the game root and family. Compare the same package with the standalone runner to isolate discovery or binding. Record both outcomes. |
| Probe or open fails, no frame, black screen or apparent freeze | Confirm edition, required inputs, configuration, meaningful wait and interaction. Reproduce with a valid setup before attributing it to the core. |
| Progression fails during accelerated replay | Retry the same transition at normal speed with supported inputs. Preserve a confirmed fast-forward defect separately. |
| Save absent after restart | Establish the active save backend and that the same test state survived isolation. Without that evidence mark persistence unverified. |

## Map the evidence

Use only the [five public statuses](../../../../docs/en/metadata.md). A blocked run, a skipped case and an unfinished clean playthrough can remain local without a status.

| Status | Evidence for this edition, core build and target |
|---|---|
| `unplayable` | Valid setup reproducibly fails to launch, crashes immediately or remains on an unusable black or error screen. |
| `boot_only` | Only splash, startup dialog or title reached. State whether gameplay was attempted and where it stopped. |
| `flawed` | Gameplay advances with confirmed material defects, such as broken text, controls, saves, rendering or a later crash. |
| `completable` | At least one verified ending with at most minor glitches. State routes and features left unchecked. |
| `perfect` | Full relevant playthroughs, routes, scripts, interactions, rendering, movies, real audio and save/reload verified cleanly. Use [full acceptance](../../shinkiemu-new-core/references/behavior-validation.md). |

Successful dialogue and a save round trip without an ending or a confirmed defect fit none of the five grades. Report that exact progress locally. Never invent a flaw, downgrade observed gameplay to a title-only result, or assume completion.
