# ADR 0004: Rnd は plugin を選んでからその中の patch を選ぶ

- 状態: 採用
- 決定者: user（Rnd で plugin をランダムに選び、その中の patch をランダムに選ぶこと）。plugin を `plugin_id` で区別すること（同じ plugin の CLAP が複数入っていても1つとして数える）は AI の提案で、user が承認した
- 関連: [0011](0011-random-from-chord-role-and-spare-chains.md)（候補の範囲と予備の chain）、cat-plugin-player の ADR 0019（全候補 patch から均等に選ぶ）

## 決定

- Rnd（F2）は、インストール済みの候補から `plugin_id` の異なる plugin を等確率に1つ選び、次にその plugin の patch を等確率に1つ選ぶ（`src/catalog.rs` の `choose`）。

## 理由

- user が Rnd を押すとほぼ Dexed になって戸惑った。全 patch から均等に選ぶと、patch 数が桁違いに多い Dexed がほぼ毎回当たる。
- keyboard の Rnd は音色の幅を試す入口で、patch 数の多い1音源に偏ると他の音源を試せない。player の ADR 0019 は全 patch 均等を採り音源均等を却下したが、player の Random は Browse patches で絞り込んだ結果から選ぶので音源で絞れる。keyboard の F2 には絞り込みが無い。

## 却下した案

- **player と同じく全 patch から均等に選ぶ。** 上の偏りがそのまま残る。
- **Dexed だけ重みを下げる・当たったら引き直す。** plugin ごとの個別処理になり、次に patch 数の多い音源が入ると同じ偏りが出る。

## 結果

- patch 数の少ない plugin の同じ patch が繰り返し当たりやすくなる。
- player の Random とは当たり方が違う。
