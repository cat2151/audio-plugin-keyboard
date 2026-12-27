# ADR 0018: Surge XT が無く、それを使う container があるときにインストールを勧める

- 状態: 採用
- 決定者: user（cat-plugin-player の Surge XT の自動インストールをこのアプリでも使えるようにし、できれば共通化すること）。出す条件・dialog の間は鍵盤を描かないこと・断っても起動のたびに出すことは AI の提案で、user が承認した。scan を足さないこと・開き直しの手順は AI の設計
- 関連: cat-plugin-player の ADR 0024（案内の文言・winget の実行・断っても毎回出すこと）、[0011](0011-random-from-chord-role-and-spare-chains.md)（Rnd の catalog と予備の chain）、[0014](0014-two-languages-like-repl.md)（言語）

## 決定

- dialog と winget の実行は、cat-plugin-player の `shared/first_instrument_install.rs` をそのまま使う。このアプリが持つのは、出す条件とインストール後の開き直しだけ。
- 起動時に Surge XT のファイルが無く、Surge XT を使う container が1つでもあるときに出す。cat-plugin-player の「検出した音源が0件」とは違える。
- 音源の scan は足さない。
- dialog が出ている間は鍵盤を描かない。
- インストールが終わったら、Surge XT が無くて開けなかった container を開き直し、音色の catalog を読み直す。読み直しは、ほかの state の準備が終わるのを待って始める。

## 理由

- 音源を選んでいない container（Init Saw）は Surge XT でしか鳴らない。別の音源が入っていても鍵盤は鳴らないので、「音源が0件」を条件にすると、鳴らないのに案内が出ない。
- Surge XT を使う container が無ければ、Surge XT が無くても鳴るので、勧めない。
- 条件に要るのは、決まった場所のファイル1つの有無だけ。scan はほかの音源まで調べるので起動の処理が増え、分かることは増えない。
- 鍵盤を描いたままにすると、dialog に向けた Space や英字が Rnd や pad に届く。
- インストール前に読んだ catalog には Surge XT の音色が無く、読み直さないと Rnd と Drum の container が使えない。state の準備が2つ重なると process が落ちるので、待ってから始める。

## 却下した案

- **cat-plugin-player と同じく、scan して音源が0件なら出す。** 上の理由のとおり、scan の処理が増え、別の音源だけがある PC で案内が出ない。
- **インストール後にアプリの起動し直しを求める。** 開けなかった container は、動いている stream のまま開き直せる。

## 結果

- Surge XT が決まった場所以外にあると、入っていても案内が出る。Init Saw もその場所から開くので、鳴らないことに変わりはない。
- 起動した後に Surge XT を使う container を足しても、案内は次の起動まで出ない。
