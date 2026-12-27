../cat-plugin-player/AGENTS.md と ../cat-smf-editor/AGENTS.md を読むこと

- 互換性不要、まだこのアプリはuserが作者一人のプロトタイピング段階である。移行処理・互換層は作らない
- 兄弟 repo（`../cat-plugin-player` の `shared/`・`shim/`・`patches/`、`../cat-smf-editor` など）のファイルを変えない。公開範囲などが足りないときは、この repo 側で包んで済ませる。理由: 兄弟 repo の build に影響する
  - 例外: 共有のコードに原因があり、この repo だけで直すと同じ処理の写しが増えて他のアプリに不具合が残る場合は、兄弟 repo のファイルを事前承認なしで変更してよい。空きを確かめてから直し、影響するアプリの build とテストを通し、完了報告で事後に報告する。例: JC-303 が勝手に鳴り、その後鳴らない不具合。player のアプリ側だけにあった対策を、3アプリが使う `../cat-plugin-player/shared/chain.rs` へ移して直す
  - 先に user へ相談するのは、音や操作感が変わる・補修をやめて上流の実装に任せる・ADR の決定を変える・機能を消す・影響範囲が読めない、のどれかに当たるときだけ（[ADR 0010](docs/adr/0010-edit-sibling-repos-without-prior-approval.md)）
- もしrelease build時にビルド対象アプリが起動中のせいでrelease buildが落ちたら、アプリをkillしてrelease buildをしなおすこと
- 仕様の基準は cat-smf-editor の Virtual MIDI keyboard（見た目と挙動を元のまま再現する）。違えるときは理由を `docs/adr/` に書く
- E2E（`scripts/e2e_*.py`）は `LOCALAPPDATA` を `target/e2e/` の下に向けて起動し、作者の実データを読み書きしない。起動した exe は必ず終了させる
  - 例外: `e2e_keys.py` の `--resident` と `--kit` が起動する cat-plugin-player は実データで動く。player は保存先を Windows の known folder から取り、`LOCALAPPDATA` の差し替えが効かない。書かれるのは普段の起動でも取り直す `patch-catalog` のファイルだけ

# 画面の文字
- 「～を押すと～できます」の操作説明や「今は～の状態です」の状態表示を、画面に文字で出すときは極力simpleにする。user承認がないなら仮として作成し最後にuserに相談する。例、「強弱比較(V)・40→80→127・500ms」ではなく「Vel」にしてtooltipに「Velocity V（このVはコマンドパレット同様のkeybinds表示のstyleで表示）」を表示。理由: 冗長な文字列は毎回だいたい邪魔になる。（`../cat-plugin-player/AGENTS.md` より）
- tooltip には名前と keybinds（`command_palette::shortcut_hint` でコマンドパレットと同じ見た目）を書き、補足は「名前を見ても押すと何が起こるか分からない」ときだけ短く足す（`panel::noted_hint`）。名前の言い直しや、試せばすぐ分かることの説明（AI にありがちな水増しの長い文章）は書かない。例: checkbox `repeat` に「最後に弾いたフレーズを繰り返し鳴らす。弾き直すと…」は NG、`to song` に「鳴っているLoopを履歴に保存してピン留め」は名前から分からないので OK。操作にキーがあれば tooltip にそのキーを書く。理由: 水増しの文章は情報を増やさずに認知負荷だけを上げる。
- キー割り当ては既存の help（`src/keyboard/help.rs`）・コマンドパレットと、関連する操作説明（tooltip 含む）へ反映する。常設の操作説明・状態文を増やして補わない。（`../cat-smf-editor/AGENTS.md` より）
