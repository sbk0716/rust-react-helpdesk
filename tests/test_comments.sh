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

echo "--- コメント CRUD テスト ---"

# 前準備: チケット作成
STATUS=$(curl -s -o /tmp/cm_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d '{"title": "コメントテスト用チケット"}')
TICKET_ID=$(cat /tmp/cm_response.json | jq -r '.id')

# 1. コメント作成
STATUS=$(curl -s -o /tmp/cm_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets/${TICKET_ID}/comments" \
    -H "Content-Type: application/json" \
    -d '{"body": "テストコメント"}')
BODY=$(cat /tmp/cm_response.json)
assert_status "コメント作成" "201" "$STATUS"
assert_json_field "作成 - body" "$BODY" ".body" "テストコメント"
COMMENT_ID=$(echo "$BODY" | jq -r '.id')

# 2. コメント一覧取得
STATUS=$(curl -s -o /tmp/cm_response.json -w "%{http_code}" \
    "${BASE_URL}/api/tickets/${TICKET_ID}/comments")
BODY=$(cat /tmp/cm_response.json)
assert_status "コメント一覧取得" "200" "$STATUS"

FOUND=$(echo "$BODY" | jq --arg id "$COMMENT_ID" '[.[] | select(.id == $id)] | length')
if [ "$FOUND" = "1" ]; then
    echo -e "${GREEN}[PASS]${NC} 一覧に作成したコメントが含まれる"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} 一覧に作成したコメントが含まれない"
    FAIL=$((FAIL + 1))
fi

# 3. コメント削除
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    -X DELETE "${BASE_URL}/api/tickets/${TICKET_ID}/comments/${COMMENT_ID}")
assert_status "コメント削除" "204" "$STATUS"

# 4. 存在しないチケットへのコメント
STATUS=$(curl -s -o /tmp/cm_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets/00000000-0000-0000-0000-000000000000/comments" \
    -H "Content-Type: application/json" \
    -d '{"body": "存在しないチケット"}')
assert_status "存在しないチケットへのコメント → 404" "404" "$STATUS"

# 後片付け
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/tickets/${TICKET_ID}"

print_summary
