# KNOWN-ISSUES（AI が気づいて残した件）

- 鍵盤の音量が cat-smf-editor の Virtual MIDI keyboard と違って聞こえる（元は master に auto gain を掛けて -12 dBFS RMS 付近に揃えるが、このアプリは chain の出力をそのまま足している）
- 別窓にした pane（tab を右 click →「フローティングする」）の窓で Alt+F4 を押すと、アプリは終わらずその pane が本体へ戻る（cat-smf-editor ではどの窓からでもアプリが終わる）
- モニターを外したり配置を変えたりした後に起動すると、鍵盤窓や別窓にした pane が画面の外に開いて見えないことがある（前回の窓の位置をそのまま使い、今の画面に収まるかを確かめていない）
- 大きな音色で一日にたくさん弾いた後、フレーズの切れ目（2秒の無音の後）で鍵の反応が一瞬遅れることがある（履歴に1件足すたびに、その日のファイル全体を UI thread で書き直している。音色の state が大きいとファイルも大きくなる）
- 何ヶ月分も弾いた後、Ctrl+J で History pane を開くたびにアプリが一瞬止まる。History pane を開いたまま終了すると、次の起動で最初に弾いた鍵の音が遅れることがある（pane が現れた frame で全部の日付ファイルを UI thread で読む。音色の state が大きいとファイルも大きい）
- History pane で昔の件を試聴すると、弾いたときの音色でなく、同じ名前の container の今の音色で鳴る
- 起動してすぐ F2 を押すと、音色が変わるまで5秒ほどかかる（音色の catalog を読み終えるのを待つ）
- 起動直後の数秒は、Drum の container が Kick などの音でなく Init Saw の音で鳴る
- Drum の container では F2・Ctrl+T・Ctrl+X で音色も effect も変えられない（cat-smf-editor では Ctrl+T で Kick の行の音色が変わる）
- 履歴の件を Loop にしたり試聴したりすると、Modulation（CC1）が直前に鳴らした値のまま残り、弾いたときと音色の揺れ方が違うことがある（元の、container の頭に CC1 0 を置く処理を写していない）
- 新しい container の dialog で Drum Kit を選んでから container が増えるまで数秒〜十数秒かかり、その間は画面に何も出ない（cat-plugin-player に既定の kit とその state を作らせて待っている）
- 設定の Note base で Ctrl+Shift+N を押すと、音域が下がらず新しい container の dialog が開く（Settings の表示は `Ctrl+N / Ctrl+Shift+N`。cat-smf-editor の Virtual MIDI keyboard でも同じ）
- Full で録音しながら Modulation の sweep が上がっている最中に Simple へ切り替えると、その時の揺れ（ビブラート）がかかったまま残る（Simple は CC1 を何も送らないので、直前に送った CC1 の値が音色に残る）
- Six Sines の音色で Macro の行を初めて click すると、画面が3秒ほど固まり、その間その音が途切れる（Macro の parameter を使う準備を、最初に sweep を始めたときに UI thread で、音を止めて行う。Six Sines はこの準備が遅い）
- Surge XT の Macro を MIDI learn で別の CC に割り当てていると、Simple 表示で F3 を押して Macro の数字が動いても音色が変わらない（patch に CC の割り当てが無いときは CC41〜48 で送っている）
- repl-plugin-player で JC-303 を鳴らすと、再生中に弾いていない音が勝手に鳴り、弾いた音が鳴らないおそれがある（`seqSyncMode` を Internal へ直す処理が入っていない。症状が出るかは未確認。直し方は cat-plugin-player の ADR 0044 と `shared/playable_state.rs`）
