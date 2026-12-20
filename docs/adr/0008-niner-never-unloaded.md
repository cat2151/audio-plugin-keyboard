# ADR 0008: Niner の本体は一度読み込んだら process が終わるまで解放しない

- 状態: 採用
- 決定者: AI の設計
- 関連: [0004](0004-random-patch-per-plugin.md)（F2 のランダム選択）、cat-plugin-player の ADR 0048（Niner の GUI）

## 決定

- 音源の chain は `src/plugin_module.rs` の `open_chain` で開く。音源が Niner（`com.hyperfocusdsp.niner`）のときは、開く前に本体を余分に1回読み込み、解放しない。

## 理由

- Niner は instance ごとに、process が終わるまで回り続ける thread を立てる。chain を閉じて本体が解放されると、その thread が解放済みのコードへ戻り、process が access violation で落ちる。F2 で Niner の次に別の音源が選ばれると、この順になる。

## 却下した案

- **全部の音源の本体を解放しない。** 落ちるのは Niner だけで、他の音源は使い終えても memory に残り、起動中に plugin を更新できなくなる。
- **共有の `shared/chain.rs`・`shim/` で解放を止める。** 兄弟 repo は変えない（AGENTS）。
- **Niner を F2 の候補から外す。** player の browser から選んだときに同じ順で落ちる。

## 結果

- Niner を一度でも鳴らすと、アプリを終えるまで Niner の file を更新できない。
- `Chain::open` を直接呼ぶ経路を足すと、そこから開いた Niner を閉じたときに落ちる。
