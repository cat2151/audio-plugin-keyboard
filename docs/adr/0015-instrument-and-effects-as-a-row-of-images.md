# ADR 0015: 音源と effect を、鍵盤の上の pane の画像の列で見せて操作する

- 状態: 採用
- 決定者: user（鍵盤の上に音の流れる順で横1列に並べること・列を鍵盤とは別の pane にして、折りたためるようにすること・pane の日本語名も英語と同じ `Instrument & effects` にすること・画像は兄弟アプリの設定フォルダの物を使うこと・マウスの操作を cat-smf-editor の effect 画面と同じにすること・切っている effect の画像を暗くすること・画像の無い plugin は枠に名前を出すこと・`Ctrl+X` の間だけ cat-smf-editor と同じキーが効き Esc で演奏に戻ること・同じ plugin を2つ以上つなげること・Drum と Init Saw には effect をつながないこと）。画像の高さと下の名前・Simple と Full の両方に出すこと・`Effects` ボタンを消すこと・`Ctrl+X` では一覧を開かないこと・列の間のキーの割り当て・Delete に確認も元に戻す操作も付けないこと・操作中も repeat と Phrase loop を止めないこと・LED を鍵盤に残すこと・折りたたんでも窓の大きさを変えないこと・`Ctrl+X` で pane を開き、Esc の後も開いたままにすること・pad の click か折りたたみで操作を終えること・pane を × で閉じられ、☰ とパレットから専用のキー無しで開き直すことは AI の提案で、user が承認した。`Bypass` と `−` を画像に重ねること・選んでいる effect を枠の色だけで示すこと・一覧を開いたまま並びを変えたら選択を断ること・操作中に効かないキーの範囲・pane に focus があるだけなら pad を鳴らすこと・閉じる候補をこの pane に focus があるときだけパレットに出すことは AI の設計
- 関連: [0002](0002-dock-like-repl-plugin-player.md)（pane と既定の配置）、[0003](0003-command-palette-like-cat-plugin-player.md)（コマンドパレット）、[0006](0006-simple-and-full-keyboard-view.md)（Simple と Full の画面の行）、[0009](0009-release-by-shared-workflow.md)（path 依存の repo）

## 決定

- 鍵盤の上の別の pane に、`[音源] → [effect] → … → [＋]` を1列に出す。入り切らなければ横に scroll し、選んだ effect と足した effect を見える所へ動かす。Drum の container は `Drums` だけを出す。
- 折りたたみ・閉じる・開き直しは、ほかの pane と同じ dock の仕組みを使う（[0002](0002-dock-like-repl-plugin-player.md)）。LED の行は鍵盤に残す。
- 画像は repl-plugin-player の `plugin-images` で、cat-plugin-player が保存した物を読む。読むのは最初に描いた後の別 thread で、起動して音が出るまでの経路には足さない。
- キーを取るのは鍵盤か列のどちらか一方にする。`Ctrl+X` で列が取り、押していた pad を離す。pane が閉じているか折りたたまれていれば開き、鍵盤へ戻した後も開いたままにする。画像の click などで pane に focus があるだけなら、キーは鍵盤のまま。Esc・Enter のほか、container・pane・表示を変えたときと、窓の focus が外れたときに鍵盤へ戻す。player の一覧に focus が移っている間は列のままにし、続けて次の effect を足せるようにする。
- 画面とキーは変更を頼むだけで、main が chain に適用できてから `Session` に残す。選んでいる effect も、適用された後に動かす。
- bypass は `Chain::set_bypass` で、開いている chain のまま切り替える。外すと並べ替えは `Engine::retune` を通す。
- 同じ plugin を重ねてつなぐのを断らない。
- player の一覧は開いたときの effect の番号を覚えているので、その間に外すか移したら、その一覧からの選択を断る。

## 理由

- 何の plugin を弾いているか、何の effect がどの順でかかっているかが、文字の LED だけでは一目で分からなかった。
- 列だけ折りたたむと、見た目がシンプルになる（user）。鍵盤の pane の中に置くと列だけを隠す設定が別に要るが、別の pane なら dock の折りたたみで済む。
- 折りたたんでも、今の音色の名前は鍵盤の LED で分かる。
- 折りたたんだまま操作すると、どの effect に効くか見えない。
- パレットの閉じる候補をいつも出すと、鍵盤で `effect` と打って Enter を押したとき、先頭に来て pane を閉じる。
- Surge XT Effects は1つの plugin が Chorus や Reverb などを切り替える作りなので、重複を断ると Chorus と Reverb を重ねられない。同じ plugin でも instance ごとに別の state と bypass を持ち、混ざらずに鳴る。
- 操作のキー（`a`・`x`・`b` など）は pad のキーと重なる。両方へ渡すと、effect を変えるたびに音が鳴る。
- `retune` で bypass を切り替えると、鳴っている音が途切れて有り無しを聞き比べられない。
- 頼んだ時点で選択を動かすと、適用に失敗したとき別の effect を指す。

## 却下した案

- **`Ctrl+X` で今までどおり一覧をすぐ開く。** 切る・外すだけのときも一覧を閉じる手間がかかる。
- **`Bypass` と `−` を常に出す。** 小さい画像の上の方が隠れ、何の plugin か分かりにくい。
- **`Effects` ボタンも残す。** 列の `＋` と画像の click が同じ役目をする。

## 結果

- 既定の窓は上の pane の分だけ高い。折りたたんで空いた高さは鍵盤が使う。
- 窓を縦に広げると上の pane も比率で高くなるが、画像の大きさは変わらず、下が空く。
- この pane の無い保存済みの配置には足さないので、☰・パレット・`Ctrl+X` で開くまで列は出ない。
- effect を外すときは chain を開き直すので、画面とキーが1〜2秒止まる。
- `Ctrl+X` から一覧が開くまでに、キーが1つ増えた。
- cat-plugin-player が画像を保存していない plugin は名前で出る。
- `plugin-images` は path 依存なので、release の build にも repl-plugin-player が要る。
