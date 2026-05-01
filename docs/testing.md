# テスト

bash + curl による API 統合テストの仕組みを解説します。

## テスト方針

- **テストフレームワーク**: bash スクリプト + curl + jq
- **テスト対象**: バックエンドの REST API エンドポイント
- **テスト単位**: リソースごとにスクリプトを分割
- **冪等性**: 各スクリプトが自分でテストデータを作成し、終了時に削除

## テストスクリプト一覧

| ファイル | テスト数 | 対象 |
|---|---|---|
| `tests/test_categories.sh` | 11 | カテゴリ CRUD、重複チェック、404 |
| `tests/test_tickets.sh` | 18 | チケット CRUD、フィルタ、検索、ページネーション |
| `tests/test_comments.sh` | 6 | コメント一覧・作成・削除 |
| `tests/test_attachments.sh` | 10 | ファイルアップロード・ダウンロード・AI 要約・削除 |
| `tests/test_dashboard.sh` | 12 | ダッシュボード統計 |
| **合計** | **57** | |

## 実行方法

```bash
# 全テスト実行（バックエンドの起動を待機してから実行）
bash tests/run_all.sh

# 個別実行
bash tests/test_tickets.sh

# 別のホストに対して実行
BASE_URL=http://localhost:8080 bash tests/run_all.sh
```

`run_all.sh` はバックエンドの `/api/health` エンドポイントに対して最大 30 秒間ポーリングし、起動を待機してからテストを実行します。

## テストの仕組み

各テストスクリプトは共通のヘルパー関数を持っています。

- `assert_status` — HTTP ステータスコードの検証
- `assert_json_field` — JSON レスポンスの特定フィールドの値を検証
- `print_summary` — テスト結果（PASS / FAIL 件数）を表示し、FAIL があれば exit 1

テスト結果は色付きで表示されます（緑: PASS、赤: FAIL）。

## DB 管理スクリプト

テストのセットアップやトラブルシューティングに `scripts/db-manage.sh` が利用できます。

```bash
# マイグレーション適用状況を確認
./scripts/db-manage.sh status

# テスト前に DB バックアップ
./scripts/db-manage.sh backup

# 問題が起きたらバックアップからリストア
./scripts/db-manage.sh restore backups/helpdesk_20260211_120000.sql
```

> 詳しくは [インフラストラクチャ](./infrastructure.md) を参照してください。
