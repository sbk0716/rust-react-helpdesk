#!/bin/bash
set -euo pipefail

BASE_URL="${BASE_URL:-http://localhost:8080}"

GREEN='\033[0;32m'
RED='\033[0;31m'
NC='\033[0m'

PASS=0
FAIL=0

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

print_summary() {
    echo ""
    echo "========================================="
    echo "  結果: ${PASS} 成功 / ${FAIL} 失敗"
    echo "========================================="
    if [ "$FAIL" -gt 0 ]; then
        exit 1
    fi
}

echo "--- チケット CRUD テスト ---"

# 前準備: カテゴリ作成
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/categories" \
    -H "Content-Type: application/json" \
    -d '{"name": "チケットテスト用カテゴリ", "description": "テスト"}')
CATEGORY_ID=$(cat /tmp/tk_response.json | jq -r '.id')

# 1. チケット作成（最小フィールド）
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d '{"title": "最小チケット"}')
BODY=$(cat /tmp/tk_response.json)
assert_status "チケット作成（最小）" "201" "$STATUS"
assert_json_field "最小 - status" "$BODY" ".status" "open"
assert_json_field "最小 - priority" "$BODY" ".priority" "medium"
TICKET_MIN_ID=$(echo "$BODY" | jq -r '.id')

# 2. チケット作成（全フィールド）
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d "{\"title\": \"全フィールドチケット\", \"description\": \"詳細な説明\", \"priority\": \"high\", \"category_id\": \"${CATEGORY_ID}\"}")
BODY=$(cat /tmp/tk_response.json)
assert_status "チケット作成（全フィールド）" "201" "$STATUS"
assert_json_field "全フィールド - priority" "$BODY" ".priority" "high"
TICKET_FULL_ID=$(echo "$BODY" | jq -r '.id')

# 3. チケット一覧取得
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    "${BASE_URL}/api/tickets")
BODY=$(cat /tmp/tk_response.json)
assert_status "チケット一覧取得" "200" "$STATUS"

TOTAL=$(echo "$BODY" | jq '.total')
if [ "$TOTAL" -ge 2 ]; then
    echo -e "${GREEN}[PASS]${NC} 一覧 - total >= 2 (total: $TOTAL)"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} 一覧 - total >= 2 (total: $TOTAL)"
    FAIL=$((FAIL + 1))
fi

DATA_LEN=$(echo "$BODY" | jq '.data | length')
if [ "$DATA_LEN" -ge 1 ]; then
    echo -e "${GREEN}[PASS]${NC} 一覧 - data 配列が存在する (length: $DATA_LEN)"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} 一覧 - data 配列が空"
    FAIL=$((FAIL + 1))
fi

# 4. ステータスフィルタ
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    "${BASE_URL}/api/tickets?status=open")
BODY=$(cat /tmp/tk_response.json)
assert_status "ステータスフィルタ" "200" "$STATUS"

ALL_OPEN=$(echo "$BODY" | jq '[.data[] | select(.status != "open")] | length')
if [ "$ALL_OPEN" = "0" ]; then
    echo -e "${GREEN}[PASS]${NC} フィルタ - 全件 status=open"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} フィルタ - open 以外のチケットが含まれる"
    FAIL=$((FAIL + 1))
fi

# 5. 優先度フィルタ
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    "${BASE_URL}/api/tickets?priority=high")
assert_status "優先度フィルタ" "200" "$STATUS"

# 6. キーワード検索
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    "${BASE_URL}/api/tickets?search=%E5%85%A8%E3%83%95%E3%82%A3%E3%83%BC%E3%83%AB%E3%83%89")
BODY=$(cat /tmp/tk_response.json)
assert_status "キーワード検索" "200" "$STATUS"

# 7. チケット詳細取得
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    "${BASE_URL}/api/tickets/${TICKET_FULL_ID}")
BODY=$(cat /tmp/tk_response.json)
assert_status "チケット詳細取得" "200" "$STATUS"

COMMENTS_TYPE=$(echo "$BODY" | jq -r '.comments | type')
ATTACHMENTS_TYPE=$(echo "$BODY" | jq -r '.attachments | type')
if [ "$COMMENTS_TYPE" = "array" ] && [ "$ATTACHMENTS_TYPE" = "array" ]; then
    echo -e "${GREEN}[PASS]${NC} 詳細 - comments/attachments が配列"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} 詳細 - comments/attachments の型が不正 (comments=$COMMENTS_TYPE, attachments=$ATTACHMENTS_TYPE)"
    FAIL=$((FAIL + 1))
fi

# 8. チケット更新
STATUS=$(curl -s -o /tmp/tk_response.json -w "%{http_code}" \
    -X PUT "${BASE_URL}/api/tickets/${TICKET_FULL_ID}" \
    -H "Content-Type: application/json" \
    -d '{"status": "in_progress"}')
BODY=$(cat /tmp/tk_response.json)
assert_status "チケット更新" "200" "$STATUS"
assert_json_field "更新 - status" "$BODY" ".status" "in_progress"

# 9. チケット削除
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    -X DELETE "${BASE_URL}/api/tickets/${TICKET_FULL_ID}")
assert_status "チケット削除" "204" "$STATUS"

# 10. 削除済みチケット取得
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    "${BASE_URL}/api/tickets/${TICKET_FULL_ID}")
assert_status "削除済みチケット取得 → 404" "404" "$STATUS"

# 後片付け
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/tickets/${TICKET_MIN_ID}"
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/categories/${CATEGORY_ID}"

print_summary
