---
title: コントリビュートガイド
description: 互換性レポート、翻訳、Luau パッチから Manager・ネイティブコア開発までの参加ガイド。
---

# コントリビュートガイド

**Project-Shinkirou / ShinkiEMU** コミュニティへようこそ！コードを書かない参加方法からコア開発まで、幅広い貢献を歓迎しています。

> [!NOTE]
> Project-Shinkirou では**金銭的な寄付を受け付けていません**。GitHub の Star、正確な互換性レポート、Discussions での助け合い、翻訳・パッチ・PR の投稿が最大の支援になります。

## ゲーム・エンジン・機能の要望

リポジトリのスキルに対応した AI 開発ツールで ShinkiEMU のソースフォルダーを開き、希望を普段の言葉で伝えてください。要望や不具合の報告にビルドは不要です。

> Android で『Summer Pockets』を遊びたい。対応状況を調べて、既に要望があれば協力できることを教えて。

- 「起動すると画面が真っ暗です。ローカルログを確認し、公開用の報告案を作って」
- 「コードは書けません。手持ちのゲームで確認できる不具合を探して」
- 「この Issue を修正し、修正前後の画面を比較して PR の下書きを作って」

AI が必要に応じてツールを準備します。別の端末から書き出したログも使えます。投稿を許可する前に、作品の版、実際の動作、個人情報の削除を確認してください。

[ゲーム・エンジン・機能の要望](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml) · [shinkiemu-community](../../.agents/skills/shinkiemu-community/SKILL.md)

## 4 段階の参加ステップ

| ステップ | 対象 | 貢献できること |
|---|---|---|
| **Level 1 · コード不要** | すべてのプレイヤー | 所有作品の[互換性レポート](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml)（`shinki-metadata`）提出、[GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) での質問回答、再現手順付きのバグ報告。 |
| **Level 2 · ドキュメント・翻訳** | 翻訳・執筆に関心のある方 | `docs/{zh-cn,en,ja}/` の改善、Manager UI（`.po`）の日本語・英語訳の拡充。 |
| **Level 3 · パッチ** | 翻訳・スクリプト制作者 | VNDB リリース指紋に紐付いたサンドボックス Luau パッチを `shinki-metadata` の[パッチ投稿フォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml)から提出。 |
| **Level 4 · 開発・コア移植** | Rust / C++ / UI 開発者 | Slint UI、ストア／メタデータ連携、SDK、外部コアアダプター、独自コアの開発。 |

## リポジトリ構成

```mermaid
flowchart LR
  UI["Source/Manager<br/>Slint UI · ライブラリ · ストア · パッチ"] --> ABI["Source/FamilyApi<br/>C ABI v3 (shinki_emu.h)"]
  UI --> Prov["Source/Providers<br/>Bangumi · VNDB · Steam · DLsite"]
  ABI --> Producers["Independent core repositories"]
  Build["xtask + build/*.toml"] --> UI
  Build --> ABI
  Meta["shinki-metadata"] -. "スナップショット" .-> UI
```

## ローカル検証コマンド

リポジトリルートで実行し、変更した Manager またはコアだけを選びます。

```sh
cargo xtask matrix
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask -p shinki-emu-build
cargo xtask metadata validate
```

前提条件は[ソースからのビルド](build-and-release.md)、Windows／Android のビルド・パッケージ要件は [CONTRIBUTING.md](../../CONTRIBUTING.md) を参照してください。

## Manager UI 翻訳（`.po`）

UI の原文は簡体字中国語（`msgid`）で、日本語と英語の翻訳ファイルは以下にあります：

- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

文言を追加・変更した際は両方の `.po` へ同時反映してください（欠落や空文字は `SHINKI_EMU_I18N_MISSING` でビルド失敗します）。1 メッセージを完全な文とし、用語は `docs/ja/`・`docs/en/` に揃えてください。

## ブランチ・PR・外部コア規則

- **メインリポジトリ**：`main` からトピックブランチを切り、変更理由・再現手順・実行済みテストを明記して PR を作成します。
- [shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md) · 汎用的なエンジン修正は上流へ、アダプターの変更は各コアのリポジトリへ、共通インターフェースは CoreKit へ送ります。各コアは独自のリポジトリでビルドし、配布物を Manager で検証します。公式ビルドに必要な場合に限り参照コミットを更新します。
- **貢献者の表記**：本人による提出を優先し、希望に応じてメンテナーが代理提出します。原著者、署名、元の投稿へのリンクを保持し、テストと報告を区別します。上流の AI 利用規定に従い、スカッシュ前に著者情報を確認してください。
- [build/core-producers.toml](../../build/core-producers.toml) · [CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit)
- **新コア作成／移植**：リポジトリ内蔵ガイド [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md)・[shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md) を参照してください。

## AI / エージェント支援による貢献

AI コーディング支援ツールの活用を歓迎しており、[`.agents/skills/`](../../.agents/skills/) に開発手順を整備しています。人間による執筆か AI 支援かを問わず、すべての PR に同一のレビュー基準を適用します：

1. 提出者が変更内容を十分に理解し説明できること；
2. ビルド・チェック・回帰テストが実際の環境で誠実に検証されていること；
3. ライセンス、アップストリーム表記、機密データ禁止ルールが厳守されていること。

## ライセンスと機密データの境界

- 作者表記・出典・ライセンスを正確に保持してください。
- 商用ゲームデータ、本文、セーブ、鍵、未加工ログのコミットは厳禁です。テストには公開ライセンス素材または自作フィクスチャのみを使用してください。
- 互換性レポートとパッチの投稿手順は[メタデータとパッチ投稿](metadata.md)を参照してください。
