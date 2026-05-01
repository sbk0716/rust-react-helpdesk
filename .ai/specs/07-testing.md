# テスト（bash + curl）

## テスト構成

```
tests/
├── run_all.sh              # 全テスト実行
├── test_categories.sh      # カテゴリ CRUD テスト
├── test_tickets.sh         # チケット CRUD テスト
├── test_comments.sh        # コメント CRUD テスト
├── test_attachments.sh     # 添付ファイルテスト
└── test_dashboard.sh       # ダッシュボードテスト
```

## 共通規約

- 全スクリプトは `bash` で記述し、`set -euo pipefail` を設定する
- `BASE_URL` 環境変数でバックエンド URL を指定可能（デフォルト: `http://localhost:8080`）
- JSON パースに `jq` を使用する
- カラー出力: 成功=緑、失敗=赤
- 各スクリプトは冪等（テストデータの作成と削除をセットで行う）

## ヘルパー関数

各テストスクリプトの先頭で共通のヘルパー関数を定義する。

```bash
#!/bin/bash
set -euo pipefail

BASE_URL="${BASE_URL:-http://localhost:8080}"

GREEN='\033[0;32m'
RED='\033[0;31m'
NC='\033[0m' # No Color

PASS=0
FAIL=0

# HTTP ステータスコードをアサートする
assert_status() {
    local description="$1"
    local expected="$2"
    local actual="$3"

    if [ "$actual" = "$expected" ]; then
        echo -e "${GREEN}[PASS]${NC} $description (status: $actual)"
        PASS=$((PASS + 1))
    else
        echo -e "${RED}[FAIL]${NC} $description (expected: $expected, actual: $actual)"
        FAIL=$((FAIL + 1))
    fi
}

# JSON フィールドの値をアサートする
assert_json_field() {
    local description="$1"
    local json="$2"
    local field="$3"
    local expected="$4"

    local actual
    actual=$(echo "$json" | jq -r "$field")

    if [ "$actual" = "$expected" ]; then
        echo -e "${GREEN}[PASS]${NC} $description ($field = $actual)"
        PASS=$((PASS + 1))
    else
        echo -e "${RED}[FAIL]${NC} $description ($field: expected=$expected, actual=$actual)"
        FAIL=$((FAIL + 1))
    fi
}

# テスト結果サマリーを表示
print_summary() {
    echo ""
    echo "========================================="
    echo "  結果: ${PASS} 成功 / ${FAIL} 失敗"
    echo "========================================="
    if [ "$FAIL" -gt 0 ]; then
        exit 1
    fi
}
```

## run_all.sh

```bash
#!/bin/bash
set -euo pipefail

BASE_URL="${BASE_URL:-http://localhost:8080}"

echo "=== ヘルスチェック待機 ==="
for i in $(seq 1 30); do
    if curl -sf "${BASE_URL}/api/health" > /dev/null 2>&1; then
        echo "バックエンド起動確認"
        break
    fi
    if [ "$i" = "30" ]; then
        echo "バックエンドが起動しません。タイムアウト。"
        exit 1
    fi
    echo "待機中... ($i/30)"
    sleep 2
done

echo ""
TOTAL_PASS=0
TOTAL_FAIL=0
SCRIPTS=(
    "test_categories.sh"
    "test_tickets.sh"
    "test_comments.sh"
    "test_attachments.sh"
    "test_dashboard.sh"
)

for script in "${SCRIPTS[@]}"; do
    echo "=== ${script} ==="
    if bash "$(dirname "$0")/${script}"; then
        echo -e "\033[0;32m${script}: 成功\033[0m"
    else
        echo -e "\033[0;31m${script}: 失敗\033[0m"
        TOTAL_FAIL=$((TOTAL_FAIL + 1))
    fi
    echo ""
done

echo "========================================="
if [ "$TOTAL_FAIL" -gt 0 ]; then
    echo "  全体結果: ${TOTAL_FAIL} スクリプトが失敗"
    exit 1
else
    echo "  全体結果: 全テスト成功"
fi
echo "========================================="
```

## テストシナリオ

### test_categories.sh

1. **カテゴリ作成** (`POST /api/categories`)
   - name: "テスト用カテゴリ", description: "テスト用の説明"
   - ステータス `201` を確認
   - レスポンスの `name` が一致することを確認
   - `id` を変数に保存

2. **カテゴリ一覧取得** (`GET /api/categories`)
   - ステータス `200` を確認
   - 作成したカテゴリが含まれることを確認

3. **カテゴリ詳細取得** (`GET /api/categories/:id`)
   - ステータス `200` を確認
   - `name` が一致することを確認

4. **カテゴリ更新** (`PUT /api/categories/:id`)
   - name: "更新後カテゴリ" に変更
   - ステータス `200` を確認
   - `name` が更新されていることを確認

5. **重複カテゴリ作成** (`POST /api/categories`)
   - 同じ name で作成を試みる
   - ステータス `409` を確認

6. **カテゴリ削除** (`DELETE /api/categories/:id`)
   - ステータス `204` を確認

7. **削除済みカテゴリ取得** (`GET /api/categories/:id`)
   - ステータス `404` を確認

### test_tickets.sh

1. **テスト用カテゴリ作成**（前準備）

2. **チケット作成（最小フィールド）** (`POST /api/tickets`)
   - title のみ指定
   - ステータス `201` を確認
   - `status` が `open`、`priority` が `medium` であることを確認

3. **チケット作成（全フィールド）** (`POST /api/tickets`)
   - title, description, priority, category_id を全て指定
   - ステータス `201` を確認
   - `id` を変数に保存

4. **チケット一覧取得** (`GET /api/tickets`)
   - ステータス `200` を確認
   - `total` が 2 以上であることを確認
   - `data` 配列が存在することを確認

5. **ステータスフィルタ** (`GET /api/tickets?status=open`)
   - ステータス `200` を確認
   - 全件の `status` が `open` であることを確認

6. **優先度フィルタ** (`GET /api/tickets?priority=high`)
   - ステータス `200` を確認

7. **キーワード検索** (`GET /api/tickets?search=...`)
   - ステータス `200` を確認

8. **チケット詳細取得** (`GET /api/tickets/:id`)
   - ステータス `200` を確認
   - `comments` と `attachments` が配列であることを確認

9. **チケット更新** (`PUT /api/tickets/:id`)
   - status を `in_progress` に変更
   - ステータス `200` を確認
   - `status` が `in_progress` であることを確認

10. **チケット削除** (`DELETE /api/tickets/:id`)
    - ステータス `204` を確認

11. **削除済みチケット取得** (`GET /api/tickets/:id`)
    - ステータス `404` を確認

12. **テスト用データ削除**（後片付け）

### test_comments.sh

1. **テスト用チケット作成**（前準備）

2. **コメント作成** (`POST /api/tickets/:ticket_id/comments`)
   - body: "テストコメント"
   - ステータス `201` を確認
   - `id` を変数に保存

3. **コメント一覧取得** (`GET /api/tickets/:ticket_id/comments`)
   - ステータス `200` を確認
   - 作成したコメントが含まれることを確認

4. **コメント削除** (`DELETE /api/tickets/:ticket_id/comments/:id`)
   - ステータス `204` を確認

5. **存在しないチケットへのコメント** (`POST /api/tickets/00000000-.../comments`)
   - ステータス `404` を確認

6. **テスト用データ削除**（後片付け）

### test_attachments.sh

1. **テスト用チケット・コメント作成**（前準備）

2. **チケットへのファイルアップロード** (`POST /api/tickets/:ticket_id/attachments`)
   - テスト用テキストファイルを作成してアップロード（`multipart/form-data`）
   - ステータス `201` を確認
   - `file_name`, `file_size`, `content_type` を確認
   - `id` を変数に保存

3. **コメントへのファイルアップロード** (`POST /api/tickets/:ticket_id/comments/:comment_id/attachments`)
   - ステータス `201` を確認

4. **ファイルダウンロード** (`GET /api/attachments/:id/download`)
   - ステータス `200` を確認
   - ダウンロードした内容がアップロードした内容と一致することを確認

5. **AI 要約** (`POST /api/attachments/:id/summarize`)
   - AI 未設定の場合: ステータス `503` を確認
   - AI 設定済みの場合: ステータス `200` を確認、`ai_summary` が非空であることを確認

6. **添付ファイル削除** (`DELETE /api/attachments/:id`)
   - ステータス `204` を確認

7. **削除済み添付ファイルダウンロード** (`GET /api/attachments/:id/download`)
   - ステータス `404` を確認

8. **テスト用データ削除**（後片付け）

### test_dashboard.sh

1. **テスト用データ作成**（前準備）
   - カテゴリ2件作成
   - チケットを複数件作成（ステータス・優先度・カテゴリを分散）

2. **ダッシュボード統計取得** (`GET /api/dashboard/stats`)
   - ステータス `200` を確認
   - `total_tickets` がテスト用チケット数以上であることを確認
   - `by_status` の各キーが存在することを確認
   - `by_priority` の各キーが存在することを確認
   - `by_category` が配列であることを確認
   - `recent_tickets` が配列で最大5件であることを確認

3. **テスト用データ削除**（後片付け）

## テスト実行方法

```bash
# Docker Compose 起動後に実行
docker compose up --build -d

# 全テスト実行
bash tests/run_all.sh

# 個別テスト実行
bash tests/test_tickets.sh

# バックエンド URL を指定して実行
BASE_URL=http://localhost:8080 bash tests/run_all.sh
```

## curl コマンド例

```bash
# JSON POST
STATUS=$(curl -s -o /tmp/response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d '{"title": "テストチケット", "priority": "high"}')
BODY=$(cat /tmp/response.json)

# ファイルアップロード
echo "テストファイルの内容" > /tmp/test_file.txt
STATUS=$(curl -s -o /tmp/response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets/${TICKET_ID}/attachments" \
    -F "file=@/tmp/test_file.txt")

# ファイルダウンロード
curl -s -o /tmp/downloaded_file.txt "${BASE_URL}/api/attachments/${ATTACHMENT_ID}/download"

# DELETE（ボディなし）
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    -X DELETE "${BASE_URL}/api/tickets/${TICKET_ID}")
```
