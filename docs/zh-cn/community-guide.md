---
title: 玩家社区参与指南
description: 零代码、零 Git 门槛！普通视觉小说 / Galgame 玩家如何许愿作品、提交兼容性报告、反馈 Bug、协助翻译与参与 ShinkiEMU 社区。
---

# 玩家社区参与指南

你不需要懂 Rust、C++，甚至不需要会用 Git 命令行，就能为 ShinkiEMU 做出非常重要、立刻帮助到成千上万玩家的贡献！

每多一份准确的**实测兼容性报告**、每多一条清晰的**游戏许愿**、每多一处更自然的**界面翻译**，都能让下一位想玩同一部视觉小说的玩家少走弯路。

> [!NOTE]
> **关于支持本项目**：Project-Shinkirou **暂不接受资金捐赠**。给仓库点亮 Star、提交真实的兼容性测试报告、在 Discussions 帮新人解答问题，以及协助翻译或测试候选版本，就是对我们最大的支持。

---

## 方式一：许愿你想玩的游戏或引擎（1 分钟完成）

想在电脑或手机上玩某部作品，但不确定能不能跑？只需作品名字就可以开始！

### 在网页上直接提交

1. 先到[兼容性列表](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)搜一下作品名，确认是否已经有玩家测过。
2. 再搜一下[已有愿望与建议](https://github.com/Project-Shinkirou/ShinkiEMU/issues?q=is%3Aissue)。如果已经有人许愿同一部作品，直接给它点个 **👍**，或在评论里补充你手头的版本（例如 Steam 版 / DLsite 版 / 实体盘）与目标平台即可，无需重复开贴。
3. 如果还没有人提过，打开[游戏许愿 / 引擎 / 功能建议表单](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml)，选择「游戏许愿」，填上**作品名称**和你想玩的**平台**即可提交。如果你手头有这部游戏且愿意在未来帮忙测试，可以勾选「我愿意测试候选版本」（不勾选完全没关系）。

### 也可以直接让 AI 帮你查和整理

如果你电脑上装有支持仓库 Skill 的 AI 编程/对话工具，直接下载或克隆 ShinkiEMU 目录并用工具打开，用大白话告诉它就行，**不需要编译任何代码**：

> 「我想在安卓手机上玩《夏日口袋》。帮我查一下现在支不支持，如果已经有人许愿了，告诉我怎么帮忙。」

AI 会自动触发仓库内置的 `shinkiemu-community` 技能，帮你核对引擎、查询兼容性记录与已有 Issue，并在你确认后再给出投稿草稿。

---

## 方式二：提交游戏兼容性报告（最受欢迎、零编程！）

每当你用 ShinkiEMU 试玩了一部作品——不管它完美运行，还是卡在标题界面，甚至直接闪退——把结果记录下来都极具价值！

### 1. 最省事的入口：从 Manager 一键跳转

1. 在 ShinkiEMU Manager 中打开你刚测试过的作品详情页，确保已在**游戏设置 → 作品资料**中关联了正确的 **VNDB 作品（`vID`）** 和**发行版本（`rID`）**。
2. 切换到作品详情的**兼容性**标签页，点击**报告兼容性**按钮。
3. 浏览器会自动打开 [`Project-Shinkirou/shinki-metadata` 兼容性报告表单](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml)，并尽量预填好作品、核心与版本信息。

### 2. 如何准确找到 VNDB 的 `vID` 和 `rID`？

视觉小说经常有原版、全年龄版、HD 复刻版、Steam 官中版、体验版等多个版本，引擎文件结构可能完全不同，所以兼容性报告需要区分具体发行版：

- **`vID`（作品编号）**：打开 [VNDB](https://vndb.org/) 搜索作品名，进入作品主页，网址中的 `v` 加数字就是 `vID`（例如 `https://vndb.org/v17` → `v17`）。
- **`rID`（发行版编号）**：在作品主页下方找到「Releases（发行列表）」，点进你手头对应的那个版本（核对平台、发售年份、是否 Steam/DLsite/实体 DVD、是否体验版），网址中的 `r` 加数字就是 `rID`（例如 `https://vndb.org/r1234` → `r1234`）。
- **如果是原版日文游戏 + 民间汉化补丁怎么办？**
  请填写**底层日文原版**对应的 `rID`，然后在 `Notes / reproduction`（备注）里写明使用了哪款汉化补丁，不要误填成官方中文版或其他重制版的 `rID`。
- **实在不确定是哪个 `rID`？** 不要硬猜！可以在 [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) 问大家，或者用 AI 工具借助 `shinkiemu-compat-batch` 根据文件时间戳和版本信息帮你交叉核对。

### 3. 准确选择 5 个兼容性等级（宁可保守，绝不虚报）

请严格按照你**实际亲眼验证到**的程度评级：

| 等级 | 什么情况下选它 | 常见误区提醒 |
|---|---|---|
| `perfect`（完美） | 画面、BGM/语音、OP 影片、脚本分支、存读档与通关流程全部正常 | **只进到标题页或点了几句对话不能选 `perfect`！** 没测声音、影片或存读档时请往下选一档。 |
| `completable`（可通关） | 可以正常打通至少一条完整结局，仅存在轻微不影响游玩的小瑕疵 | 需要真实打到结局，不能仅凭开头几分钟推断。 |
| `flawed`（存在缺陷） | 可以进入正文并推进剧情，但有明显问题（如缺字 `□□□`、乱码、影片黑屏、立绘错位、音频异常、偶发崩溃或存读档异常） | 在备注中写明具体现象，对修复帮助极大。 |
| `boot_only`（仅能启动） | 能看到公司 Logo、启动弹窗或标题菜单，但点「开始游戏」后卡死、黑屏或无法推进正文；或者你只测到了标题画面 | 如果只测了能进标题界面，选这项最准确。 |
| `unplayable`（无法运行） | 无法启动、立即闪退、永久黑屏或直接报错退出 | 同样是非常有价值的报告！请顺手贴上错误码或简短现象。 |

### 4. 在哪里看精确的版本号？

- **Manager 版本**：打开 Manager → **设置 → 关于**（如 `0.4.3`）。
- **核心 ID 与核心版本**：打开 Manager → **核心**页，点击对应核心查看（注意区分大小写，例如 `shinki.emu.musica`、`rfvp`、`siglus_rs`、`ReMinori`；若使用多引擎核心 `CrySirror`，核心 ID 需填写具体逻辑子核心 ID，如 `crysirror-qlie`、`crysirror-ethornell`）。
- **平台 / 架构 / 变体**：桌面电脑变体选 `desktop`，手机真机选 `device`，模拟器选 `simulator`。
- **备注字数限制**：`Notes / reproduction` 需控制在 **1024 字符以内**，写清观察到的现象、是否测试了音效/影片/存读档，以及未测试的项目。

> [!CAUTION]
> **隐私与版权红线（提交前必看！）**
> 切勿在任何 Issue 或讨论中上传、粘贴或附带：
> - 商业游戏本体、解包素材、完整剧本正文、商业存档文件；
> - 解密密钥（如 `key.toml`）、序列号、账号 Cookie/Token、商店 HAR 原始抓包；
> - 含 R18 / 剧透敏感内容的截图（如需附截图，仅使用健康、无敏感信息的公司 Logo、标题画面、干净对话 UI 或报错弹窗）。

---

## 方式三：报告 Bug 与安全提供日志

遇到闪退、画面异常、按钮失灵或下载失败时，请先查一眼[故障排查与常见问题](troubleshooting.md)。确认是新问题后，填写 [Bug 报告表单](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml)。

**怎么给开发者最有用、又最安全的日志？**

- **桌面端**：
  1. 在 Manager 里点击**设置 → 关于 → 查看日志**，只复制报错发生前后相关的几行记录；
  2. 或点击**打开日志目录**查看 `diagnostics/shinkiemu.jsonl`；
  3. **粘贴前务必手动删除**你电脑的个人用户名路径（如 `C:\Users\你的名字\`）、游戏私有密钥或私人信息，**不要整份上传原始日志文件**。
- **Android 端**：进入**设置 → 关于 → 分享诊断日志**，Manager 会自动生成不含敏感原始日志的简短诊断摘要供你复制分享。
- **用 AI 自动脱敏整理**：在仓库目录中向支持 Skill 的 AI 工具说：
  > 「这部游戏启动黑屏了。帮我查看本地诊断日志，整理一份脱敏后可以公开发布的 Bug 报告。」

---

## 方式四：零代码协助翻译界面与文档

如果你熟悉中文、英文或日文，只需在浏览器里就能帮 ShinkiEMU 改善用词和翻译！

### 1. 改进三语文档（`docs/`）

ShinkiEMU 的文档同时维护三套语言：
- 简体中文：`docs/zh-cn/`
- 英文：`docs/en/`
- 日文：`docs/ja/`

发现错别字、不够通俗的表达或漏掉的新功能说明？直接在 GitHub 网页上打开对应 `.md` 文件，点右上角铅笔图标（Edit）即可在线修改并创建 Pull Request，全程不用装任何开发工具！

### 2. 改进 Manager 界面翻译（`.po`）

Manager 的界面原文是简体中文，英文和日文翻译文件位于：
- 英文：`Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- 日文：`Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

翻译时注意保持 `{}` / `{0}` / `{1}` 等占位符不变，不要留空译文即可。

---

## 方式五：在 Discussions 交流、帮新人或参与批量测试

- **提问与闲聊**：到 [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) 分享你的滤镜组合、AI 翻译提示词、不同设备的帧率体验，或帮刚入坑的萌新解答问题。
- **认领测试任务**：如果你手头有较多 Galgame 收藏，可以关注开放中的愿望或修复 PR，或者借助仓库内置的 [`shinkiemu-compat-batch`](../../.agents/skills/shinkiemu-compat-batch/SKILL.md) 技能，在**绝对不改动你原版游戏和存档**的隔离环境中批量跑通测试、生成规范的兼容性草稿。

---

## 社区礼仪与署名说明

- 请遵守[社区行为准则](../../CODE_OF_CONDUCT.md)，友善交流，尊重每一位志愿者和上游开源作者的付出。
- **贡献署名**：ShinkiEMU 会如实区分代码实现、问题报告与实测验证的贡献者，尊重每位参与者的公开署名意愿，也在**设置 → 关于 → 致谢**与文档中保留完整的上游来源与许可声明。
- 想进一步学习编写汉化 Luau 补丁或参与代码开发？请继续阅读[贡献指南](contributing.md)、[Luau 补丁编写指南](patch-authoring.md)和[核心开发指南](core-development.md)！
