# ADR 0006: Keyboard pane に Simple 表示と Full 表示を持たせる

- 状態: 採用。☰ の行・パレットの候補・Mode の label の文字と、patch 名の削り方は暫定
- 決定者: user（Keyboard pane を1つのまま Simple と Full を切り替えること・Full は元の仕様のまま・Simple は container 名でなく「plugin / patch」を出し、container の切り替えを使わせないこと・見えている pane ごとにどの音色で鳴るかを出すこと・Simple に録音ボタンを出さず History への自動の記録に任せること・Simple では CC1 を送らず Macro の行を出すこと・Simple の Space を Random にし、Rnd を Space の位置に出して Space を押すと光らせること・Simple に repeat の checkbox を出し、repeat しながら Space で音色を変えられるようにすること・repeat を BPM・小節・録音の操作に縛らないこと・繰り返している最中に弾くと止めて、弾いたフレーズに差し替えること）。repeat の長さを最後の鍵を離してから 0.5 秒後までにすること・on / off を保存しないこと・Full へ切り替えたら off にすることは AI の設計。切り替えの入口を ☰ とパレットだけにすること・最後の表示を `status.json` に覚えて初回を Simple にすること・Drum の container を Simple でもそのまま鳴らすこと・Simple へ切り替えたら take を Stop と同じく終えて Phrase loop を止めること・LED と browse・Rnd を Full でも常に出すこと・Simple の Rnd を1か所だけにすることとその幅・高さ・光り方・既定の窓を Full も含めて高くすること・Tab で egui の focus を動かさないことは AI の提案で、user が承認した。☰ の行とパレットの候補の形・Loop を全 container で止めること・patch 名の削り方・Drum の LED・Mode の label・help を表示ごとに絞ること・key の無いパレット候補は AI の設計
- 関連: [0002](0002-dock-like-repl-plugin-player.md)（pane と ☰）、[0003](0003-command-palette-like-cat-plugin-player.md)（パレットの実行）、[0007](0007-macro-sweep-per-instrument.md)（Simple の Macro の行）、[0015](0015-instrument-and-effects-as-a-row-of-images.md)（音源と effect の列）、[0017](0017-arpeggiator-in-simple-view.md)（アルペジオ）

## 決定

- `Session` に `View`（Simple / Full）を持ち、`status.json` の `view` に保存する。`view` が無いファイルは Simple として読む。
- 切り替えは ☰ の1行（`Full 表示`。Full のとき選択状態）と、パレットの `Keyboard: Simple view`・`Keyboard: Full view`（今の表示で使えない方は出さない）。専用キーは付けない。☰ は両方の表示に出す（ADR 0002 で Keyboard の tab を閉じさせない理由がそのまま効く）。
- Simple では、上の行から ● Rec・■ Stop・Phrase loop の輪・`to song`・container メニュー・`mod` を出さず、`repeat` の checkbox と「アルペジオ」ボタンを出す。Esc は、`hold` で鳴り続けているアルペジオを止めるときだけ効く（[0017](0017-arpeggiator-in-simple-view.md)）。Shift+Esc・Shift+Space・Ctrl+E・Ctrl+Enter・← / →・Ctrl+P・Ctrl+Shift+N・Ctrl+W / Ctrl+Shift+W は何もしない。パレットと F1 の help にもそれらを出さない。Ctrl+Shift+N は Note base の割り当てへも落とさない。
- Simple の修飾なしの Space は、鍵盤を弾ける pane で Random（F2 と同じ）。cat-smf-editor の Virtual MIDI keyboard の Space は録音開始で、Full はそのまま残す。
- Rnd は、Full では LED の行、Simple では pad の行の下に、`z` の行の `c` の左端から `n` の右端まで、高さは pad の 0.6 倍で1つだけ出す。Space かマウスで押している間、押している pad と同じ色で塗る。既定の窓は、Macro の行が1行出ても Rnd が欠けない高さにする。
- pad にキーが行く pane では、egui の focus をどの widget にも置かない。focus のあるボタンは Space で click されるので、Tab で focus が動くと、Mode を変えた後の Space が別の操作になる。
- Simple の repeat は、2秒の無音で区切ったフレーズ（History へ自動で記録するのと同じ塊）の最後の1つを、弾いたままのタイミングで、最初の鍵から最後の鍵を離して 0.5 秒後までの長さで繰り返す。on にした時点でフレーズを弾いている最中なら、そのフレーズが終わってから始める。繰り返している最中に鍵を押すと止め、そのフレーズが終わったらそれを繰り返す。音は container の lane の phrase（Phrase loop と同じ `Command::Play`）で鳴らす。
- Simple へ切り替えると、録音中の take は Stop と同じく終え、全 container の Phrase loop を止める。読み込んだ `status.json` の `phrase_loop` も、表示が Full のときだけ効かせる。Full へ切り替えると Macro の sweep と repeat を止め、アルペジオの pane を閉じる。
- 両方の表示で、上の行の下に LED を常に出し「plugin / patch」を出す。音源と effect の列は、鍵盤とは別の pane に出す（ADR 0015）。patch 名は catalog の display から tag・dir・拡張子を落とした最後の component（`.syx` の中の program なら先頭の番号も落とす）。instrument の無い container は `Surge XT / Init Saw`、Drum の container は `Drums`。Piano pane の左上にも同じ LED を出す。今の Mode は上の行でなく、`q` の左に描く幅1.5鍵の `Tab` キーに短く出す（`Seventh` / `inv.` の2行など）。Tab で切り替わることがキーの位置で分かるため。
- 実際に送る CC1 の Modulation は `Session::played_modulation()` の1か所で決め、Simple では `Off`。Full の設定値は書き換えない。
- パレットに key の無い候補を足す。`command_palette::keyless` がその frame に選ばれた候補の id を返し、`keyboard::palette::begin` が実行して受理に数える。ADR 0003 の「候補の key を合成して流す」に、流す key の無い操作の実行の道を足す。

## 理由

- user が使っていて戸惑った: Keyboard だけ別の音色にしたつもりが Piano も同じ音色で鳴った・今どの plugin が鳴っているか分からない・音色を変えても container 名の `Init Saw` が出たまま・Tab で Mode が変わるのに画面に出ていない・rec と loop rec のボタンが2つある・CC1 でビブラートがかかった。Simple はこれらを解いた最小の画面にする。
- 演奏中に F2 へは手を伸ばせない（user）。Simple は take を録らないので Space が空いている。Rnd を Space の位置に出すと、押すキーがそのまま見える。
- container の切り替えを Simple で使わせないのは、UX を確かめる間の凍結（user の決定）。Full には残す。
- Simple には Stop も Phrase loop の輪も無いので、切り替えた後に残った take や Loop を止める手段が無い。他の container の Loop も同じ理由で止める。
- Phrase loop の1小節の取り込みは、BPM と小節の制約に縛られ、一節ずつ録る操作が要り、user にとって認知負荷が高い（user）。弾いた音は録音の操作なしにフレーズとして記録しているので、その最後の1つを繰り返せば録る操作が要らない。
- repeat の音は container の lane が鳴らし、patch を替えても lane は残るので、Space で音色を変えても鳴り続ける。
- catalog の patch の `preset_name` は `ProgramData/.../Wide Winds.fxp:o` のような display で、そのまま出すと LED が path で埋まった。Drum の container は instrument を持たないので、`label()` のままだと Init Saw と誤って出る。
- 切り替えの操作はキーを持たないので、ADR 0003 の「key を流して既存の key 処理で実行する」では実行できない。

## 却下した案

- **Simple 用の pane を別に足す。** user は Keyboard pane を1つのまま切り替えることを選んだ。
- **切り替えの専用キー。** ☰ とパレットで成立する。
- **Simple / Full を1つの toggle 候補にする。** ラベルから行き先が分からない（ADR 0003 の open / close と同じ）。
- **Simple へ切り替えた瞬間に CC1 0 を送る。** 「Simple は CC1 を `Off` と同じ扱い」を優先した。
- **Rnd を LED の行と Space の位置の両方に出す。** 同じボタンが2つあると紛らわしい。
- **Random のキーをアプリの中で選び直せるようにする。** user は Space に固定することを選んだ。
- **Simple の repeat を Phrase loop（次に弾いた1小節を取り込んで繰り返す）の checkbox にする。** BPM・小節・一節ずつ録る操作が認知負荷になると user が判断した。
- **繰り返している最中に弾いた音を重ね、弾き終えたら差し替える／on にした時点のフレーズを固定する。** user は止めて差し替える方を選んだ。

## 結果

- Keyboard と Piano は常に選択中の container の同じ音色で鳴る。別々の音色にはできない（同じ音色だと画面で分かるようにしただけ）。
- 既定の窓の高さは Full と共通なので、Full の既定の窓では pad が Simple より少し大きい。
- History の行は container 名のまま（「plugin / patch」ではない）。
- Full で録音しながら Modulation の sweep が上がっている最中に Simple へ切り替えると、直前の CC1 の値が音色に残る。
- `status.json` に `view` が無い既存のファイルは Simple で開き、保存されていた Phrase loop は止まる。
- repeat の頭は、フレーズが終わる2秒の無音の後か、checkbox を押した瞬間で、弾いていた拍には合わない。
