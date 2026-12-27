# ADR 0003: コマンドパレットを cat-plugin-player と同じ仕様にする

- 状態: 採用。候補のラベル・日本語・検索語は暫定
- 決定者: user（cat-plugin-player のコマンドパレットと同じ仕様にすること・開くキーを Ctrl+Shift+P にすること・Migemo で絞り込むこと）。player の code を写すこと・辞書を写さず読むこと・modifiers 付きの合成 key で実行すること・画面を pane に読み替えること・履歴の保存先・開いた瞬間に pad を離すこと・入力中と確認中に開かないこと・窓ごとに開き help 窓では開かないこと・ラベルの形は AI の提案で、user が承認した。Ctrl+Shift+P を前の Container から外すこと・受理の判定・target の中身・候補の語は AI の設計
- 関連: [0002](0002-dock-like-repl-plugin-player.md)（pane と float 窓）、cat-plugin-player の `docs/command-palette.md`

## 決定

- 仕様の基準は cat-smf-editor の Virtual MIDI keyboard でなく cat-plugin-player のコマンドパレット（`docs/command-palette.md` と実装の挙動）にする。開く・絞り込む・選ぶ・閉じる・履歴の順位・見た目・入力の退避は player と同じ。
- player の `command_palette` を `src/command_palette/` へ写し、pane に依存する候補と行き先は `src/keyboard/palette/` に置く。Migemo 辞書は player の `assets/` を `include_bytes!` で読む。
- player の「画面」を pane（Keyboard・Settings・History・Piano）に読み替える。他 pane の候補を選ぶと、その pane を開いて focus を移し、次の frame にその pane に focus があるときだけ key を流す。無ければ同じ検索文字列で開き直す。float 窓ではその窓に palette を出す。help 窓では開かない。
- 実行は、候補の key を modifiers 付きの合成 key event として既存の key 処理へ流す。受理は「その frame で key 処理のどれかの arm に当たったか」で判定し、当たれば履歴に残し、当たらなければ開き直す。
- Ctrl+Shift+P は palette が先に取る。設定の Sound の表示から `Ctrl+Shift+P`（前の Container）を外し、前の Container は ← と palette の候補で使う。
- 実行直前に候補を作り直し、target（選択中の container とその数、Settings なら選択中の項目、History なら選択行）が選んだときと違えば実行せずに開き直す。閉じていた History を開いて実行する候補は、選んだ時点の target（container だけ）が今の container と一致するときに限り、開いて読んだ行を target に足してから実行する。
- 履歴は `%LOCALAPPDATA%\audio-plugin-keyboard\command-palette-history.json`。

## 理由

- user は「cat-plugin-player と同じ仕様」を選んだ。player 自身が cat-smf-editor の palette を基準にしているので、player に合わせれば両方と揃う。
- player の `command_palette` は `shared/` に無く player の `App` に依存するので、`#[path]` では読めない。兄弟 repo を変えない規則（`AGENTS.md`）のため、写して `Session` 向けに直した。辞書（1.4MB）は `shared/` と同じく読むだけで済むので写さない。
- この repo の操作の多くは Ctrl 付きのキーで、player の `Modifiers::NONE` 固定の注入では流せない。
- この repo の key 処理は event を consume しない。player と同じ「注入した key が残っていなければ受理」にすると、実 key を後段の widget（History の ComboBox・finder の入力欄）から奪う変更が要る。arm に当たったかなら既存の分岐に1行ずつ足すだけで済む。
- Ctrl+Shift+P は既に前の Container だったが、開くキーを Ctrl+Shift+P にすることは user の決定。前の Container は ← で届く。
- 閉じた History には行が無いので、閉じているときに選んだ History の候補は target に行を持てない。retarget しないと、開いた次の frame に必ず target が変わって開き直す。

## 却下した案

- **player の code を `#[path]` で読む。** `crate::App` に依存していて build できない。兄弟 repo を変えて共通化するのは規則に反する。
- **他 pane の候補を、pane を開いた同じ frame に実行する。** focus が移る前の pane に plain の key が流れ、Keyboard で pad が鳴る。
- **pane の開閉を toggle の1候補にする。** ラベルから開くか閉じるかが分からない。`open-*` と `close-*` に分け、今の状態で使えない方を出さない。
- **Ctrl+Shift+P を前の Container のまま残し、別のキーで palette を開く。** user の決めた開くキーと違う。

## 結果

- Ctrl+Shift+P で前の Container に移れなくなった（cat-smf-editor の Virtual MIDI keyboard とは違う）。
- Ctrl+T や effect の列から開く player の browser の中の操作は、この palette からは実行できない（browser では player 自身の palette を使う）。
- 効果の無い操作（音域が上限など）も arm には当たるので受理として履歴に残る。実行して意味の無い候補は使えない条件で出さないことで補う。
- native の float 窓で palette が開いて実行できることは、実 exe の E2E（`scripts/e2e_palette.py`）でしか確かめられない。headless では float 窓は本体に埋め込まれ、本体の palette がその窓の候補を出す。
