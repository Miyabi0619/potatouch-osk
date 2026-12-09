# potatouch-osk 仕様メモ

低スペック Windows タブレット向けの軽量スクリーンキーボード。フリック入力を主軸とする。

## 目標環境・性能

| 項目 | 目標 |
|---|---|
| 基準機 | Surface Go 2（Core m3-8100Y / RAM 8GB / eMMC 64GB） |
| 待機時 CPU | 0%（タイマー・ポーリングなし） |
| 操作中 CPU | 1% 未満 |
| メモリ（Working Set） | 15MB 未満 |
| タッチ→文字出力 | 16ms 未満 |
| 起動時間 | 200ms 未満 |
| exe サイズ | 2MB 未満 |

## 技術構成

- 言語: Rust（`windows` crate で Win32 API を直接使用。GUI フレームワークは使わない）
- 描画: Direct2D / DirectWrite（必要時のみ再描画）
- 入力取得: `WM_POINTER`
- ウィンドウ: `WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`、`WM_MOUSEACTIVATE` → `MA_NOACTIVATE`
- 常駐: 通知領域アイコン（`Shell_NotifyIcon`）。左クリックで表示/非表示、右クリックでメニュー（設定・終了）
- 対象外（初期版）: 管理者権限ウィンドウ・ログイン画面への入力（uiAccess）、グライド入力、独自 IME

## 文字送出方式

- 日本語: ローマ字を仮想キーとして `SendInput` で送り、MS-IME に変換させる
  - 1 タップで常に「かな 1 文字分の完全なローマ字」を送る（例: ん=`nn`、っ=`xtu`、ゃ=`xya`）
  - ガラケー打ちの文字送り・濁点/小文字化は `BackSpace` + 新しいローマ字で置き換える
  - 前提: MS-IME がローマ字入力モードであること
- 英字タブ: IME をオフにして送出（英字タブで IME オフ、日本語タブに戻ると IME オン）
- 日本語タブ左上キー（`toggle_cursor_bar` を置き換え）: Gboard の「↶」相当
  - ガラケー打ち中: 文字送りを 1 つ戻す（う→い）
  - 確定直後: 確定を取り消して変換し直す（MS-IME の再変換操作を送る。送るキーは要検証）

## 入力モード

```
フルキーボード（JIS 配列）
  └ 修飾キー（Shift/Ctrl/Alt/Win）は押しっぱなし方式（Sticky）
フリック
  ├ 日本語タブ（gboard_ja_flick.json）
  │   └ 入力方式: 「ガラケー打ち＋フリック」/「フリックのみ」を切替
  ├ 英字タブ（gboard_en_lower / upper / caps .json）
  ├ 数字・記号タブ（日本語用 / 英字用、Gboard 準拠）
  └ 絵文字タブ（Gboard 準拠）
  ※ フリックモードでは Sticky 修飾キーを無視する
  ※ ファンクションキー（F1〜F12）はフルキーボードのみに置き、フリックモードには置かない
```

## キー配列定義

- azooKey のカスタムタブ形式（custard JSON）をそのまま読み込む
- 現在の定義ファイル: `gboard_ja_flick.json`, `gboard_en_lower.json`, `gboard_en_upper.json`, `gboard_en_caps.json`
- サポートするアクション: `input`, `delete`, `move_cursor`, `move_tab`, 長押し `start`/`repeat`, `flick_variation`, `longpress_variation`
- サポートするシステムキー: `next_candidate`（未確定時は空白、変換中は次候補 = Space）, `flick_kogaki`（小゛゜）, `flick_kutoten`（、。？！）, `enter`

## 設定項目

| 項目 | 既定値 |
|---|---|
| ガラケー打ちの確定待ち時間 | 800ms（変更可） |
| フリック判定距離 | mm 単位で指定（DPI 換算） |
| フリックガイド表示 | オン（オフにできる） |
| 日本語入力方式 | ガラケー打ち＋フリック |
| スタートアップ起動 | オン |

- 設定ファイル: `%APPDATA%\potatouch\config.toml`
- 配列ファイル: `%APPDATA%\potatouch\layouts\*.json`
- 設定画面: 小さなネイティブダイアログ（設定を開いたときだけ生成）＋設定ファイル
- 共有: ダイアログに設定・配列の書き出し / 読み込みボタンを置く

## 配布

- インストーラー: Inno Setup（ユーザー単位インストール、管理者権限不要）
- スタートアップ: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` に登録（設定でオン/オフ）

## 未決事項

- Gboard 準拠の数字・記号タブ（日本語 / 英字）と絵文字タブの正確な配列（参照画像待ち）
- 英字タブのスペース長押し（`toggle_cursor_bar`）の動作: Gboard と同じ「長押し＋左右ドラッグでカーソル移動」を予定
