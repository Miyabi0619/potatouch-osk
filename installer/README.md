# potatouch インストーラー

potatouch の Windows 用インストーラーを Inno Setup 6 で作成するための手順です。

## 前提条件

- [Inno Setup 6](https://jrsoftware.org/isinfo.php) がインストールされていること

winget を使う場合は次のコマンドでインストールできます。

```powershell
winget install JRSoftware.InnoSetup
```

## ビルド手順

1. リリースビルドを作成します。

   ```powershell
   cargo build --release
   ```

2. インストーラーをビルドします。

   ```cmd
   "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" installer\potatouch.iss
   ```

## 出力先

ビルドしたインストーラーは `dist\` に出力されます。

```text
dist\potatouch-setup-0.2.0.exe
```

バージョンは `installer\potatouch.iss` 冒頭の `MyAppVersion` で管理しています。

GitHub Actions の CI でもインストーラーをビルドしており、各実行の成果物 `potatouch-setup` からダウンロードできます。

## リリース

`v0.1.0` や `0.1.0` のようなタグを push すると、GitHub Actions がインストーラーをビルドし、そのタグの GitHub リリースに添付します。CI の成果物は 90 日で消えますが、リリースの添付ファイルは残ります。

GitHub の画面でリリースと一緒にタグを作った場合など、ワークフローが動かなかったときは、Actions の「Release」から「Run workflow」を押し、タグ名を入れて実行します。

```sh
git tag v0.1.0
git push origin v0.1.0
```

タグのバージョンは `installer\potatouch.iss` の `MyAppVersion` と `Cargo.toml` の `version` に合わせてください。合っていないとワークフローが止まります。同じタグのリリースがすでにある場合は、インストーラーを差し替えます。

## サイレントインストール

```cmd
potatouch-setup-0.2.0.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
```

自動起動を登録しない場合は `/MERGETASKS="!startup"` を付けます。アンインストールは `%LOCALAPPDATA%\Programs\potatouch\unins000.exe /VERYSILENT` です。

## インストールについて

- 管理者権限は不要です。ユーザーごとにインストールされます。
- インストール先は `%LOCALAPPDATA%\Programs\potatouch` です。
- スタートメニューにショートカットを作成します。
- アンインストールは Windows の「設定 > アプリ > インストールされているアプリ」から行えます。
- 設定ファイル（`%APPDATA%\potatouch`）はアンインストール後も残ります。

## スタートアップ設定

セットアップ時に「Windows の起動時に potatouch を自動起動する」を選択できます（既定でオン）。

このオプションを有効にすると、次のレジストリに自動起動の設定が登録されます。

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
```

値名は `potatouch`、値には `"{app}\potatouch.exe"` が設定されます。アンインストール時にはこの値も削除されます。セットアップ時にオフにして、後から potatouch の設定画面でオンにした場合も同じです。

インストールの完了時には、potatouch を起動するかどうかを選択できます。
