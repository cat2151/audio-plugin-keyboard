# ADR 0019: 音量は container ごとに、その音色の一番大きい音を基準に揃え、最後に limiter を掛ける

- 状態: 採用（目標の音量・補正の範囲 -24〜+18 dB・limiter の ceiling -1 dBFS は暫定値）
- 決定者: user（auto gain を付ける。狙いは Rnd で選んだ音色どうしの音量差の予防と、轟音の予防）。測り方・置き場所・切り替えの設定を作らないことは AI の設計
- 関連: cat-plugin-player の ADR 0054、cat-smf-editor の ADR 0029（同じ処理を使う）、repl-plugin-player の ADR 0025・0028

## 決定

- 処理は `../cat-plugin-player/shared/auto_gain.rs` に置き、3アプリで共有する。
- container ごとに、chain の出力の RMS と peak を測り、音色が替わってから一番大きかった音が目標に来るよう gain を掛ける。
- 下げるのは、その音が出る block の中で行う。上げるのは、鍵が押されていて音の伸びが止まってからにする。離鍵後と減衰中は上げない。
- 同じ音色の中では gain を保つ。和音のあとに同じ強さの単音を弾いたときだけ測り直す。Drum と Drum Kit の container では測り直さない。
- 全 container と metronome の和に、lookahead の無い limiter を掛ける。

## 理由

- Rnd の候補 64 音色を offline で鳴らすと、音量（最大の 400 ms、K-weighting）の 10〜90 パーセンタイルの幅が、補正なしで 18.5 dB、この方式で 7.5 dB になった。一番大きい音色は -4.4 LUFS から -15.0 LUFS へ下がった。
- 発音ごとに揃えると、弱く弾いた音やハイハットまで持ち上がり、velocity の sweep と kit のバランスが消える。
- 和音のあとの単音は、repl-plugin-player で user が見直しを求めたのでここでも測り直す。
- limiter の lookahead は、その長さだけ鍵の反応を遅らせる。

## 却下した案

- **cat-smf-editor の Master auto gain をそのまま使う。** 同じ測り方で、音色ごとに測り直させても幅が約 12 dB 残った。補正の範囲が狭く、上げる速さが 6 dB/秒なので、小さい音色が追いつかない。container の和で測るので、1つの音色が大きいと他の container まで下がる。
- **repl-plugin-player の pad の計測を共有する。** 上げるだけで下げないので大きい音色が残る。発音ごとに測り直すので、上の理由にも当たる。
- **音色ごとの音量を事前に測って持つ。** 1音目から揃うが、catalog の全音色を鳴らして測る必要がある。
- **on/off の設定を付ける。** 狙いは予防なので、切る場面が無い。

## 結果

- 小さい音色は、最初の1音の頭だけ小さく鳴ってから持ち上がる。
- 立ち上がりの鋭い短い音の音色は、peak で抑えるので、他の音色より小さく聴こえることがある。
