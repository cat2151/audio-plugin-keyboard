../cat-plugin-player/AGENTS.md と ../cat-smf-editor/AGENTS.md を読むこと

- 互換性不要、まだこのアプリはuserが作者一人のプロトタイピング段階である。移行処理・互換層は作らない
- 兄弟 repo（`../cat-plugin-player` の `shared/`・`shim/`・`patches/`、`../cat-smf-editor` など）のファイルを変えない。公開範囲などが足りないときは、この repo 側で包んで済ませる。理由: 兄弟 repo の build に影響する
  - 例外: 共有のコードに原因があり、この repo だけで直すと同じ処理の写しが増えて他のアプリに不具合が残る場合は、兄弟 repo のファイルを事前承認なしで変更してよい。空きを確かめてから直し、影響するアプリの build とテストを通し、完了報告で事後に報告する。例: JC-303 が勝手に鳴り、その後鳴らない不具合。player のアプリ側だけにあった対策を、3アプリが使う `../cat-plugin-player/shared/chain.rs` へ移して直す
  - 先に user へ相談するのは、音や操作感が変わる・補修をやめて上流の実装に任せる・ADR の決定を変える・機能を消す・影響範囲が読めない、のどれかに当たるときだけ（[ADR 0010](docs/adr/0010-edit-sibling-repos-without-prior-approval.md)）
- もしrelease build時にビルド対象アプリが起動中のせいでrelease buildが落ちたら、アプリをkillしてrelease buildをしなおすこと
- 仕様の基準は cat-smf-editor の Virtual MIDI keyboard（見た目と挙動を元のまま再現する）。違えるときは理由を `docs/adr/` に書く
- E2E（`scripts/e2e_*.py`）は `LOCALAPPDATA` を `target/e2e/` の下に向けて起動し、作者の実データを読み書きしない。起動した exe は必ず終了させる
