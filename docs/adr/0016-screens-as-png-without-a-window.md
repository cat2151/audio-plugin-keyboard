# ADR 0016: 画面を、窓を開かずに PNG へ書き出す

- 状態: 採用
- 決定者: user（窓を開かずに PNG へ書き出すこと）。アプリの中に書き出しの操作を作らないことは AI の提案で、user が承認した。example にすること・書き出す画面の中身・固定する表示の設定は AI の設計
- 関連: [0015](0015-instrument-and-effects-as-a-row-of-images.md)（画面の列）

## 決定

- `cargo run --example screens` が、決まった画面を `%LOCALAPPDATA%\audio-plugin-keyboard\screens\` へ PNG で書く。同じ名前は上書きし、ほかのファイルは消さない。
- 描くのは本番と同じ `keyboard::frame` で、`egui_kittest` の `wgpu` で絵にする。日本語・暗い theme・2倍に固定する。
- 中身は作者の保存データでなく、画面ごとに作った container にする。アプリの保存先は `Session` に渡さない。plugin の画像だけは、このマシンの cat-plugin-player の物を読む。

## 理由

- 実際の窓を撮ると、画面とキーの focus を奪うので、PC を使っている間は撮れない。
- 画面を直すのは AI なので、AI が走らせれば足りる。アプリの操作にすると、使わないボタンが残る。
- 作者のデータを写すと、中身が変わるたびに絵が変わり、画面を直した前後を比べられない。
- example と dev-dependency なので、本番の exe に `wgpu` が入らない。

## 却下した案

- **`Harness::build_ui` の中身にそのまま描く。** 周りに余白が付いて透明に抜け、画面もその分縮む。窓全体の領域を作って描く。
- **E2E の窓の画像を使う。** 画面とキーの focus を奪う。実際の窓で画像と focus が出ることを確かめる役目だけを残す。

## 結果

- 画面の名前を変えると、古い名前の PNG が残る。
- `egui_kittest` の版は、アプリの egui と同じ版に固定する。緩めると egui 本体の版も上がる。
