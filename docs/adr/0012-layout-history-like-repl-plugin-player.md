# ADR 0012: 配置を控えて選び直す layout history を repl-plugin-player と同じにする

- 状態: 採用
- 決定者: user（コマンドパレットで `layout` と打って layout history を選べるようにすること・repl-plugin-player の layout history と同じものにすること・[0002](0002-dock-like-repl-plugin-player.md) で却下した配置履歴と picker をこの範囲で採ること）。palette の候補名と検索語・コードの置き方・module 名・一覧を開いている間に止める物・「配置をリセット」の前にも控えること・外部編集では控えないことは AI の提案で、user が承認した
- 関連: [0002](0002-dock-like-repl-plugin-player.md)（dock と `layout-auto.toml`）、[0003](0003-command-palette-like-cat-plugin-player.md)（コマンドパレット）、repl-plugin-player の layout history（`src/gui/dock/history.rs`・`picker.rs`）

## 決定

- コマンドパレットに、全 pane 共通・キー無しの候補「Layout history / レイアウト履歴」を置く。`layout`・`配置`・`history`・`履歴` で出る。
- 一覧は repl と同じ picker で、別の OS 窓に出し、本体の窓を owner にする。行0「開いたときの配置」、行1「初期レイアウト」（[0002](0002-dock-like-repl-plugin-player.md) の既定の配置。「配置をリセット」と同じ）、その下に控えた配置を pin 済みを先に、各群は新しい順に並べる。↑↓ で選んだ配置を本体にすぐ出し、Enter で確定、Esc と窓の × で開いたときの配置に戻す。F2 で名前を付け、行ごとの pin ボタンで上に留める。
- 配置は `%LOCALAPPDATA%\audio-plugin-keyboard\layouts\` に1件1ファイル（`YYYY-MM-DD_hh-mm-ss_NNN.toml`、本文は `layout-auto.toml` と同じ形に `name`・`pinned` を足した物）で控える。同じ内容は控えない。
- 控えるのは、一覧で確定する前・終了時・「配置をリセット」の前。`layout-auto.toml` の外部編集を読み込んだときは控えない。`layout-auto.toml` が読めない間は控えない。
- 確定の前に控えられなかったとき、または `layout-auto.toml` がアプリの外で書き換わっていたときは確定しない。
- 一覧を開いている間は、`layout-auto.toml` の 500ms poll の読み書き・コマンドパレット・pane への入力を止める。開いたまま終了したら、開いたときの配置に戻してから保存する。
- repl のコードはこの repo へ写し（`src/keyboard/dock/layout_history.rs`・`picker.rs`）、共有 crate には切り出さない。フレーズ履歴（`history`）と紛らわしいので `layout_history` と呼ぶ。

## 理由

- [0002](0002-dock-like-repl-plugin-player.md) で配置履歴と picker を却下したのは小さく始めるためだった。計画のフェーズが進み、UX 検証の結果、機能を実現するのが良いと user が判断した。
- palette で `layout` と打っても何も出なかった（user の報告）。`layout` を語に持つ候補は設定の「配置をリセット」だけで、その行にいるときしか出ない。
- 一覧を開いている間に poll が書くと、preview が `layout-auto.toml` に残り、Esc で戻しても次の起動で preview の配置が開く。
- 「配置をリセット」は配置全体を置き換える。控えないと、リセットで消えた配置を一覧から戻せない。
- 外部編集で控えると、`layout-auto.toml` を毎回書き換える E2E が履歴を埋める（repl も控えない）。
- 確定の前に外で書き換わった `layout-auto.toml` を上書きすると、その編集が消える。

## 却下した案

- **undo/redo。** user が求めたのは repl の layout history で、配置全体の snapshot を選び直す仕組み。
- **共有 crate に切り出す。** 兄弟 repo 全部に及ぶ。
- **repl の `config.toml` の `[layout]` との切り替え。** このアプリに `config.toml` が無い（0002 の却下のまま）。

## 結果

- 控えの本文は `layout-auto.toml` と同じ writer で書くので、折りたたみや本体窓の位置だけが違う配置も別の1件になる。
- 控えた配置を一覧から消す操作は無い（repl にも無い）。消すときは `layouts\` のファイルを手で消す。
- 一覧の窓の F2 は「名前を編集」で、本体の F2（Random patch）とは別。一覧を開いている間は本体の F2 は効かない。
