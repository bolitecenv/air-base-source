# AIR BASE

ローカルの設計フォルダで、回路、機構、ソフトウェアの依存関係と変更、部品表を管理する PDM です。macOS アプリと CLI に読み取り用 MCP を同梱します。手元の管理にはアカウントやクラウド接続は不要です。

## 始め方

Git と Docker を用意し、次を実行します。初回に公開 SDK と依存ライブラリを取得します。

```sh
git clone https://github.com/bolitecenv/air-base-source.git
cd air-base-source
make test
```

[ビルドと操作](docs/desktop.md) ・ [サンプル](examples/robot.project.json) ・ [テスト](TESTING.md) ・ [ライセンス](LICENSE)

登録は手元のフォルダに .airbase/project.json を作成します。Git の push や作品公開は別操作です。MCP には必要なプロジェクトだけを公開してください。

開発はこのリポジトリで行います。設計変更の影響確認、公開前のファイル選択、MCP の設定については [Desktop](docs/desktop.md) を参照してください。
