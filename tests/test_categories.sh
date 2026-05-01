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

echo "--- カテゴリ CRUD テスト ---"

# 1. カテゴリ作成
STATUS=$(curl -s -o /tmp/cat_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/categories" \
    -H "Content-Type: application/json" \
    -d '{"name": "テスト用カテゴリ", "description": "テスト用の説明"}')
BODY=$(cat /tmp/cat_response.json)
assert_status "カテゴリ作成" "201" "$STATUS"
assert_json_field "作成 - name" "$BODY" ".name" "テスト用カテゴリ"
CATEGORY_ID=$(echo "$BODY" | jq -r '.id')

# 2. カテゴリ一覧取得
STATUS=$(curl -s -o /tmp/cat_response.json -w "%{http_code}" \
    "${BASE_URL}/api/categories")
BODY=$(cat /tmp/cat_response.json)
assert_status "カテゴリ一覧取得" "200" "$STATUS"

FOUND=$(echo "$BODY" | jq --arg id "$CATEGORY_ID" '[.[] | select(.id == $id)] | length')
if [ "$FOUND" = "1" ]; then
    echo -e "${GREEN}[PASS]${NC} 一覧に作成したカテゴリが含まれる"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} 一覧に作成したカテゴリが含まれない"
    FAIL=$((FAIL + 1))
fi

# 3. カテゴリ詳細取得
STATUS=$(curl -s -o /tmp/cat_response.json -w "%{http_code}" \
    "${BASE_URL}/api/categories/${CATEGORY_ID}")
BODY=$(cat /tmp/cat_response.json)
assert_status "カテゴリ詳細取得" "200" "$STATUS"
assert_json_field "詳細 - name" "$BODY" ".name" "テスト用カテゴリ"

# 4. カテゴリ更新
STATUS=$(curl -s -o /tmp/cat_response.json -w "%{http_code}" \
    -X PUT "${BASE_URL}/api/categories/${CATEGORY_ID}" \
    -H "Content-Type: application/json" \
    -d '{"name": "更新後カテゴリ", "description": "更新後の説明"}')
BODY=$(cat /tmp/cat_response.json)
assert_status "カテゴリ更新" "200" "$STATUS"
assert_json_field "更新 - name" "$BODY" ".name" "更新後カテゴリ"

# 5. 重複カテゴリ作成
STATUS=$(curl -s -o /tmp/cat_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/categories" \
    -H "Content-Type: application/json" \
    -d '{"name": "更新後カテゴリ", "description": "重複テスト"}')
assert_status "重複カテゴリ作成 → 409" "409" "$STATUS"

# 6. カテゴリ削除
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    -X DELETE "${BASE_URL}/api/categories/${CATEGORY_ID}")
assert_status "カテゴリ削除" "204" "$STATUS"

# 7. 削除済みカテゴリ取得
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    "${BASE_URL}/api/categories/${CATEGORY_ID}")
assert_status "削除済みカテゴリ取得 → 404" "404" "$STATUS"

print_summary
