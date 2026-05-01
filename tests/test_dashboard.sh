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

print_summary() {
    echo ""
    echo "========================================="
    echo "  結果: ${PASS} 成功 / ${FAIL} 失敗"
    echo "========================================="
    if [ "$FAIL" -gt 0 ]; then
        exit 1
    fi
}

echo "--- ダッシュボードテスト ---"

# 前準備: カテゴリ2件 + チケット複数件作成
STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/categories" \
    -H "Content-Type: application/json" \
    -d '{"name": "ダッシュボードカテゴリA", "description": "テスト"}')
CAT_A_ID=$(cat /tmp/db_response.json | jq -r '.id')

STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/categories" \
    -H "Content-Type: application/json" \
    -d '{"name": "ダッシュボードカテゴリB", "description": "テスト"}')
CAT_B_ID=$(cat /tmp/db_response.json | jq -r '.id')

TICKET_IDS=()

# チケット1: open / low / カテゴリA
STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d "{\"title\": \"ダッシュボードテスト1\", \"priority\": \"low\", \"category_id\": \"${CAT_A_ID}\"}")
TICKET_IDS+=($(cat /tmp/db_response.json | jq -r '.id'))

# チケット2: open / high / カテゴリB
STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d "{\"title\": \"ダッシュボードテスト2\", \"priority\": \"high\", \"category_id\": \"${CAT_B_ID}\"}")
TICKET_IDS+=($(cat /tmp/db_response.json | jq -r '.id'))

# チケット3: in_progress / medium / カテゴリA
STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d "{\"title\": \"ダッシュボードテスト3\", \"priority\": \"medium\", \"category_id\": \"${CAT_A_ID}\"}")
TK3_ID=$(cat /tmp/db_response.json | jq -r '.id')
TICKET_IDS+=("$TK3_ID")

# チケット3 をin_progressに更新
curl -s -o /dev/null \
    -X PUT "${BASE_URL}/api/tickets/${TK3_ID}" \
    -H "Content-Type: application/json" \
    -d '{"status": "in_progress"}'

# チケット4: resolved / critical / カテゴリなし
STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d '{"title": "ダッシュボードテスト4", "priority": "critical"}')
TK4_ID=$(cat /tmp/db_response.json | jq -r '.id')
TICKET_IDS+=("$TK4_ID")

curl -s -o /dev/null \
    -X PUT "${BASE_URL}/api/tickets/${TK4_ID}" \
    -H "Content-Type: application/json" \
    -d '{"status": "resolved"}'

# ダッシュボード統計取得
STATUS=$(curl -s -o /tmp/db_response.json -w "%{http_code}" \
    "${BASE_URL}/api/dashboard/stats")
BODY=$(cat /tmp/db_response.json)
assert_status "ダッシュボード統計取得" "200" "$STATUS"

# total_tickets >= 4
TOTAL=$(echo "$BODY" | jq '.total_tickets')
if [ "$TOTAL" -ge 4 ]; then
    echo -e "${GREEN}[PASS]${NC} total_tickets >= 4 (total: $TOTAL)"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} total_tickets < 4 (total: $TOTAL)"
    FAIL=$((FAIL + 1))
fi

# by_status の各キー存在確認
for key in open in_progress resolved closed; do
    HAS_KEY=$(echo "$BODY" | jq --arg k "$key" '.by_status | has($k)')
    if [ "$HAS_KEY" = "true" ]; then
        echo -e "${GREEN}[PASS]${NC} by_status に $key が存在"
        PASS=$((PASS + 1))
    else
        echo -e "${RED}[FAIL]${NC} by_status に $key が存在しない"
        FAIL=$((FAIL + 1))
    fi
done

# by_priority の各キー存在確認
for key in low medium high critical; do
    HAS_KEY=$(echo "$BODY" | jq --arg k "$key" '.by_priority | has($k)')
    if [ "$HAS_KEY" = "true" ]; then
        echo -e "${GREEN}[PASS]${NC} by_priority に $key が存在"
        PASS=$((PASS + 1))
    else
        echo -e "${RED}[FAIL]${NC} by_priority に $key が存在しない"
        FAIL=$((FAIL + 1))
    fi
done

# by_category が配列であることを確認
BY_CAT_TYPE=$(echo "$BODY" | jq -r '.by_category | type')
if [ "$BY_CAT_TYPE" = "array" ]; then
    echo -e "${GREEN}[PASS]${NC} by_category が配列"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} by_category が配列でない (type: $BY_CAT_TYPE)"
    FAIL=$((FAIL + 1))
fi

# recent_tickets が配列で最大5件
RT_TYPE=$(echo "$BODY" | jq -r '.recent_tickets | type')
RT_LEN=$(echo "$BODY" | jq '.recent_tickets | length')
if [ "$RT_TYPE" = "array" ] && [ "$RT_LEN" -le 5 ]; then
    echo -e "${GREEN}[PASS]${NC} recent_tickets が配列 (length: $RT_LEN <= 5)"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} recent_tickets が不正 (type: $RT_TYPE, length: $RT_LEN)"
    FAIL=$((FAIL + 1))
fi

# 後片付け
for tid in "${TICKET_IDS[@]}"; do
    curl -s -o /dev/null -X DELETE "${BASE_URL}/api/tickets/${tid}" 2>/dev/null || true
done
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/categories/${CAT_A_ID}" 2>/dev/null || true
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/categories/${CAT_B_ID}" 2>/dev/null || true

print_summary
