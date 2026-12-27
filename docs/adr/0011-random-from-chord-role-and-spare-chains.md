# ADR 0011: Rnd は和音の Mode では chord role から選び、音源ごとに予備の chain を持つ

- 状態: 採用。和音の Mode で chord role だけから選ぶこと・overlay の出し方は、今後の UX の検証で変わりうる（user）
- 決定者: user（和音の Mode では chord role の中だけから選ぶこと・全音源のインスタンスを裏で少しずつ確保し、メモリを使ってでもすぐ切り替わるようにすること・インスタンスがまだ無いときは overlay を出すこと）。和音以外の Mode は全 role のままにすること・Rnd に範囲を書くこと・今の音色を候補から外すこと・確保する時機・予備の戻し方は AI の設計
- 関連: [0004](0004-random-patch-per-plugin.md)（plugin を選んでから patch を選ぶ）、[0006](0006-simple-and-full-keyboard-view.md)（Rnd の位置）、[0008](0008-niner-never-unloaded.md)、clap-mml-play-server の ADR 0008（予備インスタンスプール）、cat-smf-editor の `docs/plugin-instance-cache.md`、clap-mml-render-tui の ADR 0037（単音と分かっている音色を chord role から外す）

## 決定

- Mode が Triad・Seventh とその転回形のとき、Rnd は cmrt の `PatchRole::Chord` の patch だけを候補にする。plugin の等確率（0004）は、候補の patch を持つ plugin の中で守る。それ以外の Mode は全 role から選ぶ。
- Rnd のボタンに範囲を `Rnd: chord`・`Rnd: all` と書く。今鳴っている patch は候補から外す。
- 音源ごとに、lane に載っていない予備の chain を1つ持つ（`src/engine/spares.rs`）。音色の切り替えは、予備に state を読み込んで lane と差し替え、外した chain を予備へ戻す。追い出しはしない。
- 予備は catalog を読み終えた後、1 frame に1つ、手が休んでいる間だけ開く（`Session::resting`）。
- 予備へ戻すときに全 Note Off・CC120・CC1 0 を送り、残響が消えるまで空回しする。
- 予備がまだ無い音源と、予備があっても読み込みが 150ms を超えた音色では、pad の上に何を待っているかを出す。

## 理由

- user が Space を押しても、音色が変わるまで画面に何も出ず戸惑った。音源を開く処理は UI thread でしか呼べず、Surge XT で 0.7〜2 秒止まる。開いてある chain へ読み込むだけなら、多くの音源で数十 ms で済む。
- 7th の pad に mono の lead・bass・drum が当たっても使えない（user）。
- 開く処理の間は描けないので、overlay を画面に出した次の frame で開く。
- 同じ patch がもう一度当たると、押しても何も変わらないように見える。chord role の patch が1つしかない音源で起きる。
- 外した chain は、押したままの鍵の Note Off を受け取らない。残響も止まったまま残り、次にその音源が当たったとき、弾いていないのに鳴る。

## 却下した案

- **次の1音色だけを先に用意する。** 使う instance は減るが、Mode を変えると用意した音色が無駄になり、続けて押すと待つ。user は全音源の確保を選んだ。
- **worker で開く。** host の制約で、最初に plugin を開いた thread 以外では開けない。
- **予備が揃うまで、揃った音源だけから選ぶ。** 待たずに済むが、起動直後だけ当たる音源が偏る。
- **和音以外の Mode も、lead などの role に絞る。** user が求めたのは和音の Mode だけ。

## 結果

- 13 音源で memory が約 1.1GB 増える。
- effect の付いた container は予備を使えず、別の音源が当たるたびに開くのを待つ。
- 手を止めた直後に弾き始めると、開いている最中の音源1つ分だけ最初の音が遅れることがある。
- 単音と分かっている音色は chord role に入らないので、和音の Mode の Rnd では当たらない。単音かどうかの判定が無い音色（Surge XT の一部、Sforzando・Floe）は chord role に残り、その中に単音でしか鳴らない物があれば当たる。
