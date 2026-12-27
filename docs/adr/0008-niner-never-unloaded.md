# ADR 0008: Niner の本体は一度読み込んだら process が終わるまで解放しない

- 状態: 採用
- 決定者: AI の設計（対策を共有のコードに置くことは user が承認）
- 関連: [0004](0004-random-patch-per-plugin.md)（F2 のランダム選択）、cat-plugin-player の ADR 0048（Niner の GUI と本体の扱い）

## 決定

- 音源の chain は共有の `Chain::open`（`../cat-plugin-player/shared/chain.rs`）で開く。Niner（`com.hyperfocusdsp.niner`）の本体は、`Chain` が instance を作る前に余分に1回読み込み、解放しない。この repo は対策を持たない。

## 理由

- Niner は instance ごとに、process が終わるまで回り続ける thread を立てる。chain を閉じて本体が解放されると、その thread が解放済みのコードへ戻り、process が access violation で落ちる。F2 で Niner の次に別の音源が選ばれると、この順になる。

## 却下した案

- **全部の音源の本体を解放しない。** 落ちるのは Niner だけで、他の音源は使い終えても memory に残り、起動中に plugin を更新できなくなる。
- **この repo だけで `Chain::open` を包む。** 同じ `Chain` を使う cat-smf-editor が同じ順で落ち、包みを通さない経路を足すとこの repo でも落ちる。
- **Niner を F2 の候補から外す。** player の browser から選んだときに同じ順で落ちる。

## 結果

- Niner を一度でも鳴らすと、アプリを終えるまで Niner の file を更新できない。
