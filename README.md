# potatouch-osk

低スペック Windows タブレット向けの軽量オンスクリーンキーボードです。
Win32 API を直接使い、GUI フレームワークを使わない常駐型アプリとして動作します。
通知領域のアイコンを左クリックするとキーボードの表示/非表示を切り替え、右クリックメニューから終了できます。

## ビルド

```
cargo build --release
```

生成物は `target/release/potatouch.exe` です。

## ライセンス

MIT License です。詳しくは [LICENSE](LICENSE) を見てください。
