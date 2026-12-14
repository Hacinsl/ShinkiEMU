---
title: cmvs-rs
description: 外部 CMVS/CVNS コアの上流対応範囲、設定、ホストの制約。
---

# cmvs-rs

`plugin_id: cmvs-rs` · エンジンファミリー：CMVS / CVNS

[Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) を[組織 fork](https://github.com/Project-Shinkirou/cmvs-rs/tree/shinki) 経由で利用する外部コアです。ShinkiEMU 独自の [`shinki.emu.cmvs`](shinki-emu-cmvs.md) と共存します。一方を選択しても、もう一方の実装や設定は変わりません。VM、描画、互換性、セーブ方針はそれぞれ独立しています。

独立アダプターは上流エンジンを直接参照します。Windows のヘッドレステストで『アマツツミ』を起動し、画面を確認しました。全ルートと他のプラットフォームは未検証です。

## 対応範囲

上流に登録された CMVS/CVNS 作品のみを対象とします。対象リリース、形式の分岐、実行上の制約は[上流の登録一覧](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt) と[状態報告](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/docs/games/README.md) を参照してください。PS2A プローブの一致はエンジンデータの検出であり、動作保証ではありません。未登録のデータや実行ファイルは open 時に上流が拒否します。アダプターはその判定を保持し、作品ホワイトリストを追加しません。

起動時に上流の UnknownGame と UnknownBinary を `NO_MATCH` に変換します。入出力エラー、素材の欠落、デコード失敗は `CORE_ERROR` です。

ワーカーは上流のランタイム、CPU 合成、音声出力を使います。取得済みのフレームは終了後もホストが解放するまで有効です。

## 設定とセーブ

- `encoding` の既定値は `auto` です。`encoding.txt`、`conversion.json`、スクリプトの順に調べ、判定できない場合は Shift-JIS を使います。`shift-jis`、`gbk`、`utf-8` も指定できます。
- `profile`：研究用の上流エンジン profile 指定。空欄は上流による自動判定です。
- `font` と `font-face` でファイルとフェイス番号を指定します。空欄では GBK なら簡体字、その他は日本語のシステムフォントを優先します。該当するフォントがなければ警告を出して続行します。
- `user-data-dir`：ゲームディレクトリー外の任意の上流ユーザーデータディレクトリー。既定値は空欄で、上流へそのまま渡します。管理セーブルートや `.shinki` へのリダイレクトを追加しません。未指定時は上流の書き込みバリアが残ります。既存セーブの移行・上書きは行いません。
- `block-unreviewed` / `block-presumed`：上流コマンドゲート。どちらも既定値は false です。許可されることと互換性が確認されることは別です。

## ホスト ABI の制約

C ABI v3 にはカスタムカーソル画像、ディスプレイの列挙・選択、縦横比・フィルター方針を伝えるフィールドがありません。外観だけのカーソル要求は Host の既定カーソルを使用し、診断を一度出力します。それ以外の表現できない要求は、不足する機能を示して `UNSUPPORTED` を返します。ダイアログはキャンセル可能なホストサービスを使用し、headless ホストは回答を捏造しません。コア自体はネイティブゲームウィンドウを作成しません。

上流のセーブ形式とライセンス表記を維持します。[アダプターのコミット](../../../build/core-producers.toml)と[エンジンの依存関係](https://github.com/Project-Shinkirou/cmvs-rs/blob/shinki/Cargo.lock)を参照してください。
