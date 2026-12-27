# ADR 0014: 画面の文言を repl-plugin-player と同じ仕組みで日本語・英語の2カ国語にする

- 状態: 採用。en の訳語は暫定
- 決定者: user（repl-plugin-player・cat-plugin-player・audio-plugin-keyboard・cat-smf-editor の4アプリを2カ国語にすること、Correlation・Lissajous・Spectrum pane の中は英語のままでよいこと）。仕組み・対象の範囲・訳さないもの・キー名・テストの言語は AI の提案で、user が承認した
- 関連: repl-plugin-player の i18n（`src/i18n.rs`・`src/i18n/catalog.rs`、ADR 0005 locale overlay）、[0003](0003-command-palette-like-cat-plugin-player.md)（コマンドパレット）、[0005](0005-scope-panes-from-cat-plugin-player.md)（cat-plugin-player と共有する scope pane）

## 決定

- 仕組みは repl と同じ。`locales/ja.toml`・`locales/en.toml`（flat TOML）を `include_str!` で埋め込み、`i18n::t(key)` / `i18n::render(key, &[(name, value)])` で引く。placeholder は `{$name}`。ja と en のキー集合と placeholder の一致をテストで保証し、起動時にも検査して食い違えば起動を止める。
- 言語は起動時に1回決めて固定する。既定は OS の UI 言語（`GetUserDefaultUILanguage` の primary language が 0x11 なら ja、他は en）、`--lang ja|en` で上書きする。不正値・2回指定・値なしは stderr に出して exit 2。
- 対象は画面に出る文言（ラベル・ボタン・メニュー・palette の行・tooltip・status・画面に出すエラーと待ち表示）。ログ・stderr・テスト内の文字列・コードの識別子・palette の検索語（`words`）は対象外。
- ja の値は今の画面の文言そのまま（`Piano`・`Container`・`Note base` など英語の語も残す）。en は全部英語。
- palette の行は ja で `Screen: English / 日本語`、en で `Screen: English`。英語は en、日本語は ja の catalog から同じキーで引く。palette の履歴 file の識別子は英語で作り、言語を替えても同じ履歴で並ぶ。
- 訳さないもの: 主窓の title `Virtual MIDI keyboard`、音名・和音記号、キー名と shortcut の表記、数と単位、保存されるデータの名前（container の既定名・履歴の track 名・`layout-auto.toml` の view 名と key 名）、`../cat-plugin-player/shared/` と `src/scope*.rs` の中の文言、外から来たエラー文（OS・plugin・共有コード。`{$error}` に差し込むだけ）。
- 日本語 font は既存の `japanese_font` を en でも読む。
- キー名は `<画面>_<名前>`（`pane_settings`・`help_rec_start`・`cmd_help` など）。
- テストの既定言語は ja。`#[cfg(test)] i18n::with_language(lang, f)` がその thread の中だけ言語を替え、`i18n::text_in(lang, key)` で期待値を引く。E2E は `--lang ja` で起動する。

## 理由

- 同じ形にしておけば、4アプリで2つ目の仕組みを作らずに済む。
- ja の値を今の文言のままにすると、ja の画面・既存テスト・E2E が変わらず、置き換えを機械的に確かめられる。ja の英語の語を日本語にするかは別の判断として残した。
- palette の ja の行に英語も残すと、英語でも日本語でも探せる今の挙動が保たれる。
- 主窓は title で探す処理（`dock/float.rs` の `owner::adopt`）があり、訳すと別窓が owner を失う。保存されるデータの名前は、言語を替えて起動すると別物になる。
- 共有 file に `crate::i18n` を呼ばせると、同じ file を読む兄弟アプリにも同じキーが要り、それぞれの i18n の完了が前提になる。
- テストは並列に走るので、global の言語を書き換えると別のテストの期待値が崩れる。
- E2E は窓を日本語の title で探しているので、OS の言語に依存させない。

## 却下した案

- **locale overlay（`%LOCALAPPDATA%` の訳の上書き）と、repo 内 exe がディスクの `locales/` を読む分岐。** 無くても2カ国語は成立する。ディスクから読む理由は overlay を入れないと残らない。
- **実行中の言語切替・設定項目・palette 項目。** repl にも無く、`--lang` で足りる。
- **repl の `m000` 形式のキー。** locales を見ても何の文言か分からない。
- **repl の `i18n::fonts` の移植。** 日本語 font は既に読んでいる。

## 結果

- `--lang en` で起動しても、Correlation・Lissajous・Spectrum pane の中の見出しと tooltip、共有コードのエラー文は英語のまま（ja でも英語）。
- ja でも英語の文言のうち、両言語で同じ値になるものもキーを持つ（82 キー）。英語だけの内部エラー（`Kit layer mismatch` など）はキーにせずコードに置いた。ja を日本語にすると決めたらキーにする。
- 本番で `initialize` の前に `t` を呼ぶと panic する。bin（`src/main/`）のテストは lib を `cfg(test)` 無しで使うので、先に `i18n::initialize` を呼ぶ。
