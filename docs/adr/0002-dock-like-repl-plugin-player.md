# ADR 0002: 窓を repl-plugin-player と同じ dock（tab・分割・折りたたみ・float）にする

- 状態: 採用
- 決定者: user（docking・pane・折りたたみ・tab の仕組みを repl-plugin-player と同じにすること・CLI と script で動かして観測できるようにすること・機能を削らず鍵盤・設定・Piano・History を全部残すこと・既定の配置を、上が音源と effect の列、下が鍵盤の2つの pane にすること）。pane の切り方・開き方と窓の広げ方・key の送り先・保存先と外部編集の反映・`status.json` から窓の key を消すこと、および下の「窓の大きさと読めない配置」の項目は AI の提案で、user が承認した
- 関連: [0001](0001-piano-closed-by-default.md)（Piano は既定で閉じる）、[0012](0012-layout-history-like-repl-plugin-player.md)（配置履歴）、[0013](0013-layout-presets-like-repl-plugin-player.md)（配置の preset）、[0015](0015-instrument-and-effects-as-a-row-of-images.md)（音源と effect の pane）、repl-plugin-player の ADR 0006・0008・0063

## 決定

- 鍵盤・設定・Piano・History を `egui_tiles`（repl と同じ `=0.19.0`）の pane にする。全 pane に tab があり、drag で分割・移動、tab の右 click で別の OS 窓（float）、float 窓の「ドッキングする」と × で本体へ戻す。群は帯に折りたためる。F6 / Shift+F6 で群の間の focus、Ctrl+F6 で focus の群を畳む、Ctrl+Shift+F6 で畳む群を名前で選ぶ。help は pane にせず別窓のまま。
- 既定の配置は、上が音源と effect の列、下が Keyboard で、focus は Keyboard。
- Keyboard の tab だけ × を出さない。
- 閉じている pane を開くと Keyboard の隣に分割して置き（音源と effect の列は上、Piano は下、ほかは右）、本体窓をその pane の既定の大きさだけ広げる。
- key は focus のある窓の、focus のある群の active pane へ送る。設定・History に focus がある間は pad が鳴らない。Ctrl+, は focus を動かさず、Ctrl+J は History へ移す。設定・History の pane で Esc はその pane を閉じる。
- 配置は `%LOCALAPPDATA%\audio-plugin-keyboard\layout-auto.toml` に repl と同じ形式（`[main]`・`[root]`・`[[window]]`・`folded_tabs`）で自動保存し、外から書き換えると次の poll（500ms）で反映する。読めない文は反映せず、Keyboard pane に赤字で出す。
- 窓の大きさと読めない配置: pane を閉じる・float すると、その分（分割の向きだけ）本体窓を縮める。外部編集の `[main]` は本体窓をその位置と大きさへ動かす（repl は動かさない）。`keyboard` の無い配置は読めない文として扱い、Keyboard を足して読まない。
- pad と Piano の鍵は、既定の大きさを最小として、pane が広いときは縦横比を保ったまま pane に収まる最大まで拡大する（Simple・Full とも）。拡大は user の要件、既定の大きさより縮めないことは AI の提案で user が承認した。
- 開閉の正本は配置にする。`status.json` から窓の開閉と位置の key を消し、設定の「窓の位置をリセット」は「配置をリセット」（既定の配置に戻す）にする。

## 理由

- 仕様の基準は cat-smf-editor の Virtual MIDI keyboard（設定・Piano・History が別の OS 窓）だが、user は窓の並べ方を repl-plugin-player と揃えることを選んだ。
- 開いた pane を tab にすると pad が裏に隠れ、割るだけだと既定の大きさより縮まない pad と鍵盤が潰れるので、横に分割して窓を広げる。
- Keyboard を閉じると ☰（他の pane を開く唯一の menu）が消えて開き直せない。repl は snippet で開き直せるが、このアプリにはその経路が無い。
- 配置のファイルを外部編集で動かせるようにすると、新しい CLI flag を作らずに script から操作し、同じファイルと OS 窓の一覧で結果を観測できる（`scripts/e2e_dock.py`）。
- pad と鍵盤は既定の大きさより縮まないので、外部編集で pane を足しても窓が広がらないと潰れる。そのため script が `[main]` で大きさも渡せるようにした。☰ は Keyboard にしか無いので、`keyboard` の無い配置を補って読むと、script の書き間違いに気づけない。
- 開閉を `status.json` と配置の2か所に持つと食い違う。`Status` は `deny_unknown_fields` なので key を残す互換層は作らず、作者の実ファイルは一度だけ書き換えた。

- 広い窓に既定の大きさの鍵盤だけが出ると戸惑う（user の報告）。縮めると文字が読めなくなるので、既定の大きさを最小にした。

## 却下した案

- **別窓のまま（cat-smf-editor のまま）。** user の要件に合わない。
- **repl の `config.toml` の `[layout]` との切り替え・`monitor_placement`。** dock の仕組みでなく配置の出どころの機能で、このアプリに `config.toml` が無い。配置履歴とその picker は [0012](0012-layout-history-like-repl-plugin-player.md)、preset の picker は [0013](0013-layout-presets-like-repl-plugin-player.md) で採った。
- **help も pane にする。** F1 で呼ぶ一時的な表示で、repl も tile にしていない。

## 結果

- float 窓の × と Alt+F4 は、アプリを終わらせずその pane を本体へ戻す（repl と同じ。cat-smf-editor はどの窓からでもアプリが終わる）。
- headless（`embed_viewports` が true）では float 窓は本体の中の埋め込みの窓になる。OS 窓の owner・× ・位置の保存は実 exe の E2E でしか確かめられない。
- 前回の位置をそのまま使うので、画面の構成が変わると窓が画面の外に開くことがある（`monitor_placement` を入れていない）。
