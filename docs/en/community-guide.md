---
title: Player Community Guide
description: No coding, no Git CLI needed — learn how visual novel players can request games, submit compatibility reports, report bugs, help translate, and join the ShinkiEMU community.
---

# Player Community Guide

You do not need to know Rust, C++, or even how to use Git on the command line to make a huge difference for ShinkiEMU and thousands of fellow visual novel players.

Every accurate **tested compatibility report**, every clear **game wish**, and every smoother **UI translation** saves the next player from trial and error.

> [!NOTE]
> **Supporting the project**: Project-Shinkirou does **not** accept financial donations. Starring the repository, submitting real compatibility reports, helping newcomers in Discussions, and helping with translations or testing candidate builds are the best ways to support us.

---

## 1. Request a Game or Engine (Takes 1 Minute)

Want to play a specific visual novel on your PC or phone, and not sure if it works yet? All you need is the game's title.

### Submit Directly in Your Browser

1. Search the title in the [Compatibility Catalog](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) first to see if someone has already tested it.
2. Search [existing requests and suggestions](https://github.com/Project-Shinkirou/ShinkiEMU/issues?q=is%3Aissue). If someone already requested the same title, give it a **👍** or leave a comment with your edition (Steam, DLsite, physical disc, etc.) and target platform rather than opening a duplicate.
3. If no request exists yet, open the [Game / Engine / Feature Request form](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml), choose **Game Wish**, enter the **title name** and your **target platform**, and submit. If you own the game and wouldn't mind helping test future builds, you can optionally check the volunteer-to-test box (leaving it unchecked is totally fine).

### Or Ask an AI Assistant to Check & Draft for You

If you use an AI coding or chat tool that supports repository skills, download or clone the ShinkiEMU repository, open the folder in your tool, and ask in plain English—**no compiling required**:

> "I'd like to play Summer Pockets on my Android phone. Check whether it's supported right now, and if someone already requested it, tell me how I can help."

The tool automatically uses the repository's built-in `shinkiemu-community` skill to check engine coverage, compatibility entries, and existing issues, then prepares a draft for your review before anything is posted.

---

## 2. Submit a Game Compatibility Report (Most Helpful, Zero Coding!)

Whenever you try a visual novel in ShinkiEMU—whether it runs flawlessly, stops at the title screen, or crashes immediately—recording what you saw is tremendously valuable.

### 1. Fastest Way: One Click from Manager

1. Open the game's details page in ShinkiEMU Manager and make sure it is linked to the right **VNDB title (`vID`)** and **Release (`rID`)** under **Game settings → Metadata**.
2. Switch to the **Compatibility** tab and click **Report compatibility**.
3. Your browser opens the [`Project-Shinkirou/shinki-metadata` Compatibility Report form](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) with the title, core, and version fields pre-filled where possible.

### 2. Finding the Exact VNDB `vID` and `rID`

Visual novels often have original, all-ages, HD remaster, official Steam localized, and demo editions whose internal engine layouts differ completely. Compatibility reports therefore track exact releases:

- **`vID` (Work ID)**: Search the title on [VNDB](https://vndb.org/) and open its main page. The `v` plus digits in the URL is the `vID` (for example, `https://vndb.org/v17` → `v17`).
- **`rID` (Release ID)**: Scroll down to **Releases** on the VNDB page and open the exact edition you own (check platform, release year, Steam / DLsite / physical DVD, and whether it is a trial/demo). The `r` plus digits in the URL is the `rID` (for example, `https://vndb.org/r1234` → `r1234`).
- **Playing an original Japanese release with a fan translation patch?**
  Use the `rID` of the **underlying Japanese release**, and mention which fan patch you applied in `Notes / reproduction`. Do not pick an official localized or remastered release's `rID`.
- **Not sure which `rID` matches your copy?** Do not guess! Ask in [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions), or use an AI tool with `shinkiemu-compat-batch` to cross-check file timestamps and version clues.

### 3. Pick One of the 5 Compatibility Tiers (Be Conservative, Never Overclaim)

Rate only what you **personally observed**:

| Tier | When to Choose It | Common Pitfalls |
|---|---|---|
| `perfect` | Graphics, BGM/voices, OP movies, script branches, save/load, and playthrough all work cleanly | **Reaching the title screen or clicking through a few lines is NOT `perfect`!** If you haven't tested audio, video, or save/load, pick a lower tier. |
| `completable` | You played through to at least one complete ending, with only minor glitches that don't disrupt play | Requires actually reaching an ending—do not extrapolate from the first few minutes. |
| `flawed` | Enters gameplay and progresses, but has clear issues (missing glyphs `□□□`, garbled text, black-screen movies, misaligned sprites, audio glitches, occasional crashes, or save/load bugs) | Describing the exact symptoms in the notes helps developers tremendously. |
| `boot_only` | Shows company logos, startup dialogs, or the title menu, but freezes, black-screens, or fails to progress after clicking Start—or you only tested as far as the title screen | Choose this whenever you only verified up to the title screen. |
| `unplayable` | Fails to start, crashes immediately, stays permanently black, or exits with an error | Equally valuable! Include any error code or a brief description of what happened. |

### 4. Where to Find Exact Version Numbers

- **Manager version**: Open Manager → **Settings → About** (e.g. `0.4.3`).
- **Core ID & core version**: Open Manager → **Cores** and select the core (case-sensitive—for example, `shinki.emu.musica`, `rfvp`, `siglus_rs`, `ReMinori`; for the multi-engine `CrySirror` package, enter the specific logical sub-core ID such as `crysirror-qlie` or `crysirror-ethornell`).
- **Platform / Architecture / Variant**: Use `desktop` on PC, `device` on physical phones/tablets, and `simulator` on simulators/emulators.
- **Notes character limit**: Keep `Notes / reproduction` within **1024 characters**, noting what you observed, whether you tested audio/video/save-load, and anything you left untested.

> [!CAUTION]
> **Privacy & Copyright Red Lines (Read Before Posting!)**
> Never upload, paste, or attach any of the following in issues or discussions:
> - Commercial game files, extracted assets, full game script text, or commercial saves;
> - Decryption keys (such as `key.toml`), serial keys, account cookies/tokens, or raw store HAR captures;
> - NSFW / R18 or spoiler-heavy screenshots (if attaching a screenshot, stick to safe company logos, title screens, clean dialogue UI, or error dialogs).

---

## 3. Report Bugs & Share Logs Safely

If you hit a crash, visual glitch, broken button, or download failure, check [Troubleshooting & FAQ](troubleshooting.md) first. If it looks like a new bug, fill out the [Bug Report form](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml).

**How to share useful logs without leaking private info:**

- **Desktop**:
  1. Open **Settings → About → View log** and copy only the few relevant lines right around the error;
  2. Or click **Open log folder** to inspect `diagnostics/shinkiemu.jsonl`;
  3. **Before pasting, scrub** personal username paths (such as `C:\Users\<your-name>\`), private game keys, or personal details—**never upload the entire raw log file**.
- **Android**: Open **Settings → About → Share diagnostic logs**. Manager generates a short diagnostic summary with sensitive raw logs already stripped out.
- **Auto-redact with an AI assistant**: Open the repository folder in a skill-capable AI tool and say:
  > "This game starts with a black screen. Check my local diagnostic logs and draft a redacted bug report that is safe to post publicly."

---

## 4. Help Translate the UI & Docs (No Coding Needed)

Fluent in Chinese, English, or Japanese? You can improve ShinkiEMU's wording and translations right in your web browser.

### 1. Improve the Trilingual Docs (`docs/`)

ShinkiEMU maintains documentation in three languages:
- Simplified Chinese: `docs/zh-cn/`
- English: `docs/en/`
- Japanese: `docs/ja/`

Spot a typo, stiff phrasing, or a missing note for a new feature? Open the `.md` file on GitHub, click the pencil icon (**Edit**), make your changes, and open a Pull Request—no local dev tools required.

### 2. Improve Manager UI Translations (`.po`)

Manager's source language is Simplified Chinese, with English and Japanese translations located at:
- English: `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- Japanese: `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

Keep format placeholders like `{}`, `{0}`, and `{1}` intact and do not leave translations empty.

---

## 5. Join Discussions, Help Newcomers, or Batch-Test

- **Questions & community chat**: Drop into [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) to share your filter chains, live translation prompts, or device performance tips—or help newcomers get set up.
- **Claim testing tasks**: If you have a large visual novel library, keep an eye on open game wishes and fix PRs, or use the repository's [`shinkiemu-compat-batch`](../../.agents/skills/shinkiemu-compat-batch/SKILL.md) skill to run batch checks in an isolated environment that **never alters your original games or saves**, producing clean compatibility drafts.

---

## Community Etiquette & Attribution

- Please follow our [Code of Conduct](../../CODE_OF_CONDUCT.md)—be kind and respect the time of volunteers and upstream open-source authors.
- **Contributor credit**: ShinkiEMU clearly distinguishes code implementation, issue reporting, and gameplay testing, honors each contributor's public attribution preference, and preserves complete upstream sources and license notices in **Settings → About → Acknowledgments** and the documentation.
- Ready to author a Luau localization patch or contribute code? Continue with the [Contributing Guide](contributing.md), the [Luau Patch Authoring Guide](patch-authoring.md), and the [Core Development Guide](core-development.md).
