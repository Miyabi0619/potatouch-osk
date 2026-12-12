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

## azooKey 組み込みタブ ID の読み替え

既存 JSON が参照する azooKey 組み込みタブは、アプリ側で次のファイルに読み替える。

| 参照元の ID | 読み替え先 |
|---|---|
| `flick_numbersymbols`（日本語の ?123） | `gboard_ja_symbols1` |
| `qwerty_numbers`（英字の ?123） | `gboard_en_symbols1` |
| `user_japanese` | `gboard_ja_flick` |
| `user_english` | `gboard_en_lower` |
| `emoji_tab` | 絵文字タブ（後回し。実装までは `Win + .` を送る） |

## ロードマップ

最優先は「日本語・英語のフリック入力が軽量に動くこと」。

| 段階 | 内容 |
|---|---|
| M1 | custard JSON の読み込みと描画（Direct2D）、タッチでのタップ入力、`SendInput` によるローマ字送出 |
| M2 | フローティングウィンドウ（上部バーでドラッグ移動、MS-IME のフリック入力程度のサイズ）、フリック判定とフリックガイド、ガラケー打ち、小゛゜・句読点・↶ キー、トレイメニューでのガラケー打ち切替 |
| M3 | タブ切替（日本語 / 英字 / 記号 / テンキー）と IME 開閉の連動、長押し（リピート・`longpress_variation`） |
| M4 | 設定ファイルと設定ダイアログ、スタートアップ登録（詳細は「M4 設定の決定事項」） |
| M5 | JIS フルキーボード（Sticky 修飾キー、F キー）。画面幅いっぱいのドック表示 |
| M6 | インストーラー（Inno Setup） |
| 後回し | 絵文字タブ（下記） |

## M4 設定の決定事項（2026-12-13）

| 項目 | 決定 |
|---|---|
| 設定画面の開き方 | トレイアイコンの右クリックメニュー「設定...」のみ |
| 入力の挙動 | ガラケー打ち ON/OFF、ガラケー打ちの待ち時間、フリック判定距離、長押しの時間 |
| 表示 | フリックガイドの表示 ON/OFF、ウィンドウの大きさ |
| スタートアップ | Windows 起動時の自動起動 ON/OFF（HKCU の Run キー） |
| 状態の復元 | ウィンドウ位置と最後に使っていたタブを次回起動時に復元 |
| 書き出し・読み込み | 今回は作らない（設定ファイルのコピーで共有可能） |

## 絵文字タブ計画（後回し）

Gboard の絵文字画面はキー配列ではなく、カテゴリータブ＋スクロール一覧の専用画面のため、custard JSON では表さずネイティブ画面として実装する。

| 機能 | 方針 |
|---|---|
| 絵文字 | 作る。最近使った絵文字＋カテゴリー別（顔、人、動物、食べ物、旅行、活動、物、記号、旗）。データは Unicode の `emoji-test.txt` からビルド時に生成。描画は Direct2D のカラーフォント（Segoe UI Emoji）。表示中の行だけ描く |
| 顔文字（`:-)`） | 作る。一覧は自前で用意（Gboard と同一ではない） |
| 記号（☆） | 作る。カテゴリーは Gboard に合わせる（`1?#` / `()` / `→` / `+-×÷` / `①` / `◇` / `[全]`）。中身は完全一致ではない |
| 検索 / GIF / ステッカー | 作らない（ネットワークや大きなデータが必要で軽量性と両立しない） |
| 下段バー | `あいう`（戻る）/ 絵文字 / 顔文字 / 記号 / BackSpace |
| 最近使ったもの | 設定フォルダに保存 |

## 未決事項

- 英字タブのスペース長押し（`toggle_cursor_bar`）の動作: Gboard と同じ「長押し＋左右ドラッグでカーソル移動」を予定
