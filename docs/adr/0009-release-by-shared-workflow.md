# ADR 0009: release は cat-smf-editor の共有 workflow を呼んで行う

- 状態: 採用
- 決定者: user（兄弟 repo を参考に GitHub Actions で release すること）。共有 workflow を呼ぶ形は AI の設計
- 関連: cat-plugin-player の ADR 0023（静的リンク版だけを CI で毎日公開する方針。この repo も従う）

## 決定

- `.github/workflows/release.yml` は、cat-smf-editor の `uapmd-windows-release.yml` を `@main` で呼ぶだけにする。この repo に置くのは、設定（`.github/release.json`）・build script（`scripts/release.ps1`）・release ノートの原文だけ。
- CRT の検査は cat-plugin-player の `scripts/crt_linkage.py` を使う。
- uapmd は ADR 0023 と同じく、上流の main の最新を使う。

## 理由

- 共有 workflow はアプリ名を持たず、呼び出し元の repo を build するように作られている。写すと、直すたびに同じ修正が要る。
- exe は player の Migemo 辞書を埋め込むので、辞書のライセンスを zip に入れる。共有 workflow は repo の外のファイルを zip に入れないので、build script が `target/licenses/` へ写す。

## 却下した案

- **cat-plugin-player・repl-plugin-player のように workflow 全体を持つ。** 同じ処理の写しが増える。
- **uapmd を手元で確認した commit に固定する。** user が ADR 0023 で、上流の新要素を優先して退けた。

## 結果

- 共有 workflow の変更は、この repo の release にもすぐ効く。
- 上流の uapmd の変更に player の補修（`patches/uapmd/`）が追従するまで、この repo の release も止まる（公開済みの版は残る）。
- path 依存の兄弟 repo を増やしたら、`release.json` の `dependencies` にも足す。足し忘れると CI の build だけが落ちる。
