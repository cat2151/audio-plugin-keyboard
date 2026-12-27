# ADR 0013: 名前付きの配置を選ぶ layout preset を repl-plugin-player と同じにする

- 状態: 採用。初期 preset 6つの名前と比率は暫定
- 決定者: user（コマンドパレットで `layout` と打って layout preset を選べるようにすること・repl-plugin-player の layout preset と同じものにすること・[0002](0002-dock-like-repl-plugin-player.md) で却下した picker（preset 一覧）と確定した配置の保存をこの範囲で採ること）。palette の候補名と検索語・初期 preset・コードの置き方・module 名・一覧を開いている間に止める物・`[main]` の無い preset で本体窓を広げること・先頭を既定の配置と同じ「音源と鍵盤」にし、「鍵盤だけ」以外の全部に音源と effect の列（[0015](0015-instrument-and-effects-as-a-row-of-images.md)）を入れることは AI の提案で、user が承認した
- 関連: [0002](0002-dock-like-repl-plugin-player.md)（dock と `layout-auto.toml`）、[0003](0003-command-palette-like-cat-plugin-player.md)（コマンドパレット）、[0012](0012-layout-history-like-repl-plugin-player.md)（同じ picker を使う配置履歴）、repl-plugin-player の layout preset（`src/gui/dock/picker.rs`・`picker/preset.rs`・`layout-presets.toml`）

## 決定

- コマンドパレットに、全 pane 共通・キー無しの候補「Layout presets / レイアウトプリセット」を置く。`layout`・`配置`・`preset`・`プリセット` で出る。
- 一覧は [0012](0012-layout-history-like-repl-plugin-player.md) と同じ picker（別の OS 窓、本体が owner、title「レイアウトプリセット」）。行0「開いたときの配置」の下に preset 名を file の順に並べる。↑↓ で本体にすぐ出し、Enter で確定、Esc と窓の × で開いたときの配置に戻す。「初期レイアウト」行・名前の編集・pin は無い。
- preset は repo root の手書きの `layout-presets.toml`（`[[preset]]` に `name` と `layout-auto.toml` と同じ形の配置）。アプリは書かない。exe に埋め込み、この repo の中で build した exe は source tree の file を最初に一覧を開いたときに1回だけ読む。
- 読めない preset（`keyboard` が無い・`name` が無いなど）は誤りを付けて一覧に残し、Enter で確定しない。`name` の無い preset は `#N` と出す。top-level に `preset` 以外の key があれば file 全体を読まない。
- preset に `[main]` があれば本体窓をその位置と大きさへ動かす。無ければ位置は保ち、大きさは preset の pane が既定の大きさ以上で入る大きさにする（分割の比率で割り戻した大きさ）。
- 一覧を開いている間に止める物と、開いたまま終了したときの扱いは [0012](0012-layout-history-like-repl-plugin-player.md) と同じ。

## 理由

- [0002](0002-dock-like-repl-plugin-player.md) で picker を却下したのは小さく始めるためだった。計画のフェーズが進み、UX 検証の結果、機能を実現するのが良いと user が判断した。
- 一覧を開いている間に 500ms poll が書くと、preview が `layout-auto.toml` に残り、Esc で戻しても次の起動で preview の配置が開く。
- repl は `[main]` が無ければ大きさも保つ。この repo の pad と Piano の鍵は既定の大きさより縮まない（[0002](0002-dock-like-repl-plugin-player.md)）ので、大きさを保つと pane の多い preset で潰れる。pane の room を単純に足すと、3:2 の分割で鍵盤が room より細くなる。
- 音源と effect の列を入れない preset は、選んだとたんに画像が消える。
- repo 内の exe が file をディスクから読むと、preset を書き換えて試すのに build が要らない（repl と同じ）。

## 却下した案

- **preset をアプリの中で保存・改名・削除する。** repl にも無い。手で `layout-presets.toml` を書く。
- **preset を `%LOCALAPPDATA%` に置く。** repl と置き方が変わり、初期 preset を配る手段が別に要る。
- **共有 crate に切り出す。** 兄弟 repo 全部に及ぶ。
- **repl の `config.toml` の `[layout]` との切り替え。** このアプリに `config.toml` が無い（0002 の却下のまま）。

## 結果

- 「鍵盤だけ」を選ぶと、本体窓は既定の大きさより小さい、鍵盤だけの窓の大きさに縮む。
- grid の preset の大きさは、列数を ⌈√n⌉ と見積もる近似。egui_tiles は窓の縦横比で列数を決めるので、実際の配置と違うことがある。
- 一覧の窓のキーは help の「レイアウト履歴」と同じ（F2 は効かない）。
