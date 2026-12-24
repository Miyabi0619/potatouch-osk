# 入力方式（TSF のテキストサービス）としての potatouch

potatouch を、設定の「既定の入力方式の上書き」に Google 日本語入力や Microsoft IME と並んで出る入力方式にするための作業メモ。

## 構成

| 部分 | 役割 |
|---|---|
| `potatouch.exe` | これまでどおりのキーボード画面。読みと変換候補もここで持つ |
| `potatouch_tip.dll`（`tip/`） | 入力方式の本体。potatouch を選んだアプリの中に Windows が読み込む |
| `potatouch-link`（`link/`） | 上の二つが共有する名前（ウィンドウクラス、メッセージの種類、CLSID） |
| `potatouch-tip-harness`（`tip-harness/`） | CI の通しテスト。登録した DLL を入力欄で有効にし、キーボードと同じ方法で文字を渡して、入ったかを確かめる |

- DLL は、有効になっているスレッドごとにメッセージ専用ウィンドウ（クラス `PotatouchTipSink`）を一つ持つ
- キーボードは文字を送るとき、前面のウィンドウと同じスレッドにあるこのウィンドウを探し、`WM_COPYDATA` で文字を渡す。DLL は TSF の編集セッションで、選択位置に文字を入れてカーソルをその後ろに置く
- 見つからないとき（potatouch 以外の入力方式、管理者権限のアプリ、応答しないアプリ）は、これまでどおり `SendInput` で送る。どちらで送っても入るのは一度だけ
- BackSpace、Enter、矢印などのキーは、これまでどおり `SendInput` で送る。DLL はキーを横取りしない
- DLL が受け取るのはキーボードのウィンドウ（クラス `PotatouchKeyboard`）から来たものだけ

## 決めたこと（2026-12-17）

| 項目 | 決定 |
|---|---|
| 変換エンジン | まず今の Windows の変換 API（`Windows.Data.Text`）をキーボード側でそのまま使う。あとで Mozc に差し替えられるようにする |
| 署名 | 最初は署名なし。スタートの検索、設定、ストアアプリで必要になったら自己署名を試す |
| 物理キーボード | 最初は画面キーボードだけ。タイプカバーからのローマ字入力はあとの段階で DLL に足す |
| CPU | 64bit と 32bit の DLL を両方作る |

## 段階

| 段階 | 内容 | 状態 |
|---|---|---|
| T1 | 何もしない入力方式として登録でき、一覧に出る | このブランチ |
| T2 | キーボードの文字を DLL 経由でアプリに入れる | このブランチ |
| T3 | 入力欄に触れたら自動でキーボードを出す（DLL がフォーカスの変化をキーボードに知らせる） | 未着手 |
| T4 | 読みを未確定文字列としてアプリに表示し、物理キーボードのローマ字入力を受け持つ | 未着手 |
| T5 | 変換エンジンを Mozc に差し替える | 未着手 |
| - | 管理者権限で DLL を登録するインストーラー | このブランチ |

## 試し方

CI の成果物 `potatouch-setup` のインストーラーを使う。起動時に管理者の確認が出る。

- `C:\Program Files\potatouch` に `potatouch.exe` と、`tip\x64`、`tip\x86` の DLL を入れる
- 2つの DLL を登録する（Inno Setup の `regserver`）
- `InstallLayoutOrTip` で、インストールしたユーザーの入力方式一覧に「日本語 - potatouch」を足す
- 0.2.0 までのユーザー単位のインストール（`%LOCALAPPDATA%\Programs\potatouch`）があれば、先にアンインストールする

アンインストールすると、一覧から外し、DLL の登録を解除して消す。アプリが DLL を読み込んだままのときは、消すのと入れ替えるのは次の再起動のときになる。

インストーラーを使わずに試すときは、成果物 `potatouch-tip` の DLL を置いて、管理者の PowerShell で登録する。

```
regsvr32 "C:\Program Files\potatouch\tip\x64\potatouch_tip.dll"
C:\Windows\SysWOW64\regsvr32.exe "C:\Program Files\potatouch\tip\x86\potatouch_tip.dll"
```

外すときは同じコマンドに `/u` を付ける。この方法では一覧への追加は行われないので、「時刻と言語 > 言語と地域 > 日本語 > 言語のオプション」の「キーボードの追加」から potatouch を足す。

## ログ

文字が入らないときは、次の2つのログに届け先と結果が残る。打った文字そのものは記録しない。

- `%LOCALAPPDATA%\potatouch\trace\keyboard.log`: キーボードが前面のどのウィンドウに送ろうとし、受け取られたか
- `%LOCALAPPDATA%\potatouch\trace\tip.log`: DLL が有効になったアプリと、文字を入れた結果

## 確認すること

- [ ] 一覧に「日本語 - potatouch」が出る
- [ ] メモ帳で、日本語フリックの変換候補を確定すると文字が入り、カーソルが文字の後ろに来る
- [ ] 英字タブ、記号、絵文字も入る
- [ ] 文字の直後の Enter や BackSpace が、文字より先に働いてしまわない
- [ ] 入力方式を Microsoft IME に戻すと、これまでどおり `SendInput` で入る
- [ ] Edge や Chrome、Word で入る
- [ ] スタートの検索、設定アプリ、ストアアプリで入るか（署名なしでは入らない見込み）
- [ ] 32bit のアプリで入る

## 今の制限

- 「日本語フリックの変換候補をキーボードに表示」をオフにした設定（MS-IME にローマ字を送る方式）は、potatouch を入力方式にしている間は働かない。ローマ字がそのまま入る
- 入力方式のアイコンはまだない（白黒のアイコンを DLL に入れる必要がある）
- 物理キーボードからは英字しか打てない（T4 まで）
- 署名がないので、Windows の検索や設定などでは読み込まれない可能性が高い

## 参考

- [Input Method Editor (IME) requirements](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editor-requirements)
- [Third-party input method editors](https://learn.microsoft.com/en-us/windows/compatibility/third-party-input-method-editors)
