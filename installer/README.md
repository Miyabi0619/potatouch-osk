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
dist\potatouch-setup-0.1.0.exe
```

バージョンは `installer\potatouch.iss` 冒頭の `MyAppVersion` で管理しています。

## インストールについて

- 管理者権限は不要です。ユーザーごとにインストールされます。
- インストール先は `%LOCALAPPDATA%\Programs\potatouch` です。
- スタートメニューにショートカットを作成します。
- アンインストールは Windows の「設定 > アプリ > インストールされているアプリ」から行えます。

## スタートアップ設定

セットアップ時に「Windows の起動時に potatouch を自動起動する」を選択できます（既定でオン）。

このオプションを有効にすると、次のレジストリに自動起動の設定が登録されます。

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
```

値名は `potatouch`、値には `"{app}\potatouch.exe"` が設定されます。アンインストール時にはこの値も削除されます。

インストールの完了時には、potatouch を起動するかどうかを選択できます。
