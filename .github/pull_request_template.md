## Summary / 变更说明

<!-- Briefly describe what changed and why. / 简述改动内容与原因。 -->

## Related Issues or Discussions / 关联 Issue 或讨论

<!-- Closes #... / Related to #... -->

<!-- For forwarded work, link the original contribution and verify author credit before squash. Distinguish code, testing and reporting. Disclose AI assistance as required.
代交时请关联原贡献，压缩合并前核对署名，区分开发、测试与反馈，并按要求披露 AI 协助。
代理提出の場合は元の投稿をリンクし、スカッシュ前に著者を確認してください。実装・テスト・報告を区別し、規定に従い AI 利用を明記してください。 -->

## Verification / 验证记录

<!-- Record the exact Manager build, packaging and test commands and their results. Core builds belong in the producer repositories. Use an x64 Visual Studio developer shell for Windows packaging. Do not commit logs, captures or build records.
列出 Manager 实际运行的构建、打包和测试命令及结果。核心在各自仓库构建。Windows 打包使用 x64 Visual Studio 开发环境；请勿提交日志、临时截图或构建记录。 -->

```sh
# e.g.
# cargo build --locked --release -p shinki-emu-manager
# cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-qa
# cargo test --locked -p xtask
# cargo xtask metadata validate
```

## Checklist / 提交检查清单

- [ ] No commercial game assets, scripts, saves, keys, or unredacted logs are included / 不含商业游戏素材、正文、存档、密钥或未脱敏日志
- [ ] Existing behavior regressions pass and new behavior changes are tested / 既有回归测试通过，行为变化已补充验证
- [ ] Updated trilingual docs (`docs/{zh-cn,en,ja}/`) or UI translations (`.po`) if user-facing behavior changed / 若涉及用户可见改动，已同步更新三语文档或 `.po` 界面翻译
- [ ] Reviewed core input changes, if any, match the producer pins in `build/core-producers.toml` and the verified receipt hashes / 如调整核心输入，已核对生产仓提交和产物回执哈希
