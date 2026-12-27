# ADR 0007: Simple 表示の Macro の行を、Surge XT は CC、他の音源は CLAP parameter で sweep する

- 状態: 採用。Surge XT の既定 CC 41〜48 は暫定
- 決定者: user（Simple 表示で CC1 の代わりに cat-plugin-player と同じ Macro の行を出すこと・patch が使っている Macro だけ最大8つ・行が出たら既定で自動で sweep すること・自動 sweep の on / off ボタンを出すこと）。行の click で1つずつ切り替えること・F3 のキーは AI の提案で、user が承認した。自動 sweep の on / off を保存せず起動時は on にすること・F3 をボタンと同じ操作にすること・ボタンを Macro の行の先頭に置くこと・Surge XT を CC で送ること・既定の CC 番号・parameter の binding を作る時機・sweep を壁時計で回すこと・止めた値の見せ方・History に Macro を残さないことは AI の設計
- 関連: [0006](0006-simple-and-full-keyboard-view.md)（Simple 表示）、cat-plugin-player の ADR 0036（Surge XT の Macro）・0037（parameter を送る経路）・0039（Vaporizer2・Six Sines・Floe・Altitude の Macro）・0045（現在値を読まない metadata）・0050（一覧を作るときに表示文字を集めない補修）

## 決定

- 行は Settings に入っている patch の state から作る。使用判定は player の `shared/instrument_macros.rs`・`shared/surge_macros.rs` を `#[path]` で crate root に読む（`quick-xml` は player と同じ版）。instrument の無い container と Drum の container は行が無い。Floe の CC1 で動く Macro は行に出さない。
- **Surge XT** は CC で送る。CC 番号は state に割り当てがあればそれ、無ければ `40 + Macro 番号`（41〜48）。
- **Vaporizer2・Six Sines・Floe・Altitude** は player の ADR 0039 と同じく CLAP parameter で送る。player の `src/macro_parameters.rs` は player 固有の module に依存して読めないので、同じ処理を `src/engine/macro_parameters.rs` に書く。binding はその lane で最初に sweep を始めたときに1回だけ作り、chain を開いたときには作らない。作る間はその lane を止め、parameter は現在値を読まない `Chain::parameter_metadata` で探す。chain が替わると捨てる。binding のある lane は sweep 中の値を毎 block `process` の直前に送る。失敗したらその lane の Macro 送信だけを止め、画面に短く出す。
- sweep は player と同じ 0→127→0 の三角波で、片道は Macro 1〜8 で 2.9 / 3.7 / 4.3 / 5.3 / 6.1 / 7.1 / 7.9 / 8.9 秒、開始値 0。値は「sweep を始めた時刻からの経過」だけで決まる関数（`keyboard::macros::level`）で、画面と audio thread が同じ関数を使う。鍵盤を押していない間も壁時計で進む。
- 止めた Macro は何も送らない。画面は、一度も sweep していなければ patch の保存位置、止めた後は止めた瞬間の値を出す。
- 自動 sweep が on なら、行を読んだとき（起動・patch や container が変わったとき・Simple へ戻ったとき）に全部の行を今から始める。patch・container が変わったとき・Full へ切り替えたときは、いったん全部止める。
- Macro の行の先頭の `auto sweep` ボタンと F3 は同じ操作で、自動 sweep を on にして止まっている行を今から始めるか、off にして全部止める。行の click はその行だけを切り替え、自動 sweep の on / off は変えない。Full 表示と行の無いときは何もしない。
- 自動 sweep の on / off は保存せず、起動時は on。History の phrase に Macro の値は残さない。

## 理由

- keyboard の Surge の state は catalog の `.fxp` の中身で、factory 637 件中 CC の割り当て（`customcontrol_map`）を持つものは 0 件だった。player の規則（割り当てが分かった Macro だけ行を出す）では行が1つも出ない。player は動いている instance から state を読むが、keyboard の共有 `Chain` は state を取り出す口を持たない。
- `Basses/Bass 4.fxp` に CC41〜46 を 0 と 127 で送った音の similarity は 0.469 で、parameter で 1.0 を送った音と CC127 の音は 0.956 とほぼ同じだった。
- Surge を parameter で送ると、読み込み後に plugin が parameter の再走査を出して binding が拒まれ、作り直すには renderer を止める必要がある。
- binding は、Macro を動かすまで要らない。起動から音が鳴るまでの経路には、音を鳴らすのに必須の処理だけを置く（AGENTS の「起動から音が鳴るまで」）。
- binding に要るのは名前・範囲・宛先だけで、現在値は使わない。Six Sines では現在値の取得だけで 0.7 秒かかる。
- Floe は読み込み直後の event を捨てるので、値が変わらなくても毎 block 送る（player の ADR 0039 と同じ）。
- player は Macro の選択を patch が変わっても残すので、一度 sweep にすれば次の patch も最初から sweep する。keyboard は行の on / off を patch ごとに捨てるので、同じ使い心地を自動 sweep の on / off で持つ。
- Simple には録音が無く、player の sweep も再生中ずっと進むので、CC1 の sweep（録音中だけ進む）と違い壁時計で回す。
- 止めた Macro は楽器に最後に送った値のまま残る。保存位置へ戻して表示すると画面と音が食い違う。
- History の再生で Macro の値を送ると、今の patch の Macro を上書きする（Simple の CC1 も History に残していない）。

## 却下した案

- **Surge XT も CLAP parameter で送る。** 上の再走査で binding が拒まれる。
- **player の ADR 0036 どおり、割り当ての分からない Macro は行に出さない。** factory の patch で行が出ない。
- **chain を開いたときに binding を作る。** 起動から音までの経路に parameter の列挙が入る。
- **鳴らしたまま一覧を作り、その後で lane を止める。** 一覧を作る main thread と、plugin が出した parameter の変更を引く audio thread が、同じ map を排他なしで書き換える。
- **別の thread で一覧を作る。** CLAP の parameter の列挙は main thread で呼ぶ決まりになっている。
- **player の `macro_parameters.rs` を `#[path]` で読む。** player 固有の module に依存して build できず、兄弟 repo は変えない（AGENTS）。

## 結果

- user が Surge XT の Macro を MIDI learn で別の CC に割り当てていて、それが state に入っていなければ、sweep しても音が動かない。
- patch を変えるたびに Macro が 0 から動き出すので、patch に保存された Macro の値の音は、自動 sweep を off にしないと聞けない。
- parameter で送る音源は、patch を変えるたびに最初の sweep で binding を作るので、画面とその lane の音が一瞬止まる（画面は 30 ms 以下。音は Six Sines で 20 ms 以下）。
- Six Sines・Floe は Macro で音が変わることを数値で確かめていない（手元の patch で差が小さい・offline で無音）。
- Full 表示には Macro の行が無い。
