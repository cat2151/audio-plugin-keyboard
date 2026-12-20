# ADR 0005: オシロスコープ・リサジュー・スペクトラムアナライザを cat-plugin-player の部品で pane にする

- 状態: 採用
- 決定者: user（3つを別々の pane にすること・開く入口を設定 pane にすること・keyboard 側に最小のオシロを書く fallback を作らないこと）。全 container を足した出力を見ること・置き場所を右に分割して本体窓を広げること・これらの pane に focus がある間の打鍵を Piano pane と同じ扱いにすること・開いている間だけ解析と描き直しをすることは AI の提案で、user が承認した
- 関連: [0002](0002-dock-like-repl-plugin-player.md)（dock の開き方と窓の広げ方）、cat-plugin-player の ADR 0001（note を基準に波形の位置を揃える）

## 決定

- 解析は cat-plugin-player の `src/scope*.rs`（capture・trigger・drift 補正）と `shared/spectrum.rs`・`lissajous.rs`・`correlation.rs`、描画は `shared/spectrum_ui.rs`・`lissajous_ui.rs`・`correlation_ui.rs` を `#[path]` でそのまま使う。オシロの描画だけは player の `scope_ui.rs` が player の `App` と menu に結びついていて読めないので、keyboard 側に `scope::Display` を描く部分（`src/keyboard/analysis_panes.rs`）を書く。
- 見るのは audio callback で全 container の chain と metronome を足した後の stereo（耳に届く音と同じ）。callback は player の `Capture::record` に渡すだけで、lock も allocate もしない。
- オシロの窓の基準 note は、その block の全 container の words のうち最後の Note On。
- `Pane` に Oscilloscope・Lissajous・Spectrum を足し、設定 pane の `配置をリセット` の上の行から開閉する（Enter・click・←→）。開くと Keyboard の右に分割し、本体窓をその分広げる（ADR 0002 と同じ）。
- 3つのどれかが開いている間だけ解析を動かし、描き直しを続ける。全部閉じると解析を止め、queue は UI thread で手放す。
- これらの pane に focus がある間の打鍵は Piano pane と同じく pad を鳴らす。
- オシロは player の既定（4 周期・Similarity trigger・guide 無し）で固定し、player の Analysis メニューは出さない。pane の中に見出しや凡例の文字は出さず、tooltip に出す。

## 理由

- user が cat-plugin-player にある3つが無くて戸惑った。player と同じ部品を使えば、見え方と解析の性質（note 基準で揃うオシロなど）が player と一致し、解析系を二重に持たない。
- 実際に `#[path]` で読み、足りなかったのは test 用の `crate::seq` だけだった（player 側の test が keyboard でも通る）。
- queue が満杯のときは新しい方を捨てる。player の queue は callback が書き位置だけを動かす SPSC で、古い方を捨てるには callback が読み位置も書く必要があり競合する。捨てた分は serial の飛びで分かり、player の worker はそこで解析をやり直す。
- keyboard の words は timestamp を持たず block の先頭に揃うので、同じ block の先の Note On はすぐ後の Note On に上書きされる。
- 閉じている間に解析を止めるのは、使わない人に負荷を足さないため。

## 却下した案

- **使えなければ keyboard 側に最小のオシロ（立ち上がりの 0 交差で揃える）を書く fallback。** user が却下した。使わない予備の実装が技術的負債になる。
- **container ごとの音を分けて見る。** 耳に届く音と違うものを見せることになり、user の要件にも無い。
- **☰ メニューやショートカットキーを入口にする。** user が入口を設定 pane と決めた。

## 結果

- player の `src/scope*.rs` や `shared/` の解析・描画を変えると keyboard の見え方も変わる。player の `scope_ui.rs` の描き方を変えたときは、keyboard の `analysis_panes.rs` の写した部分（`display_peak`・`normalized_amplitude` と線の引き方）を合わせる必要がある。
- オシロの周期数・trigger は切り替えられない。
- drum の container の Note On もオシロの基準 note になる。
