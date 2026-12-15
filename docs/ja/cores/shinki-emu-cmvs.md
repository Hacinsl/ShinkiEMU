---
title: Shinki CMVS
description: ShinkiEMU 自社開発 CMVS コアのフォーマット、対応プラットフォーム、ネイティブ動作、制約。
---

# Shinki CMVS

`plugin_id: shinki.emu.cmvs` · エンジンファミリー: CMVS（`cmvs`）

ShinkiEMU チームが独立したリポジトリで保守している自社開発コアであり、上流の外部エンジン fork はありません。実装は [Project-Shinkirou/shinki-emu-cmvs](https://github.com/Project-Shinkirou/shinki-emu-cmvs)、過去の由来コミットは [`ORIGINS.md`](../../../ORIGINS.md) を参照してください。外部コア [`cmvs-rs`](cmvs-rs.md) と共存し、実行系、設定、セーブはいずれも独立しています。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: shinki.emu.cmvs` · 表示名 `Shinki CMVS` · エンジンファミリー `cmvs` |
| ソース・マニフェスト | 独立した自社リポジトリ [Project-Shinkirou/shinki-emu-cmvs](https://github.com/Project-Shinkirou/shinki-emu-cmvs)。ビルドとパッケージ宣言は [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `GPL-3.0-only`（`LICENSE-GPL-3.0`、`LICENSE-MIT`、`LICENSE-APACHE` および同梱の Noto Sans JP の SIL OFL ライセンスを添付） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = "0.1.0-beta.5"`、`requires_context = true`） |
| iOS | iOS Manager に署名済み Framework として同梱（単独コアパッケージ非対応） |
| OpenHarmony | OpenHarmony Manager に署名済み HAP ライブラリ `libshinki_emu_core_cmvs.so`（`arm64-v8a`）として同梱（単独コアパッケージの導入は非対応） |

## フォーマット

自社開発の CMVS コアは CPZ5 を読み込み、ネイティブのスケジューラーで PS2A を実行します。`cmvs.profile.json` は `shinki.emu.cmvs.profile.v2` を使い、順序付きのアーカイブの役割と、役割ごとに選ぶばらファイルを明示的に設定する必要があります。既定のエントリーは `start.ps3` で、Script slot 0 は `cmvs.cfg` から初期化されます。スクリプト、テクスチャー、ネイティブの検索ドメインは互いに独立しています。選択したばらのリソースが破損していても、アーカイブ内の同名ファイルにひそかに差し替えることはしません。

## ネイティブ動作と制約

ネイティブの owner が VM、Scene、メディアを管理し、PS2A の戻り値によるスタックのポップと、ネイティブの 693/694 によるセーブ・ロードを保持します。メニューに入るとシナリオのコンテキストを一時停止します。復帰時はスロットのオブジェクト、テクスチャーの関係、配置を保持し、メニューの一時的なスケジューラー状態をシナリオとして扱うことはしません。破損したセーブの候補が、実行中の状態を部分的に置き換えたり、元のファイルを上書きしたりすることはありません。

コア独自の音声処理が BGM、クロスフェード、効果音をミキシングし、実際のデバイスの形式に変換します。MGV は slot-2 の音声クロックと既存の Theora の規則を保持します。キャンセルするとキューを起こし、終了時は VM、音声、デコーダーの終了を待ちます。CPU リースは終了後も返却できます。

同時に開ける CMVS のセッションは 1 つだけです。現在のリーダーは、未対応の CPZ バージョン、範囲外のパス、未知のコマンド、まだ復元していない文字列ドメインを拒否します。グリフはすべてのプラットフォームで同じ移植可能なラスタライザーが、GDI のヒンティング付き 17 階調 `GGO_GRAY4_BITMAP` の規則に従って生成します。送り幅は GDI と一致します。グレースケールのビットマップは近いものの同一ではなく、MS Gothic 12–48 px の CP932 全 7494 文字では、インクのあるピクセルの差が平均 0.05–0.43 階調、ブラックボックスが一致するグリフは 64–88% です。インストールされていないフォントファミリーは、GDI のフォントマッパーが別の書体に置き換えるのと同様に、コア同梱の Noto Sans JP に置き換えます。原作エンジンが `HKCU\Software\<REG>` から読むレジストリ値は、ゲームディレクトリの `.shinki/cmvs/registry.json` から読みます。セーブは原作の `game/save/` の場所と形式のままです。Documents/AppData のセーブルートの動作はまだ復元されていません。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
