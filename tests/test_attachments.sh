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

echo "--- 添付ファイルテスト ---"

# テスト用 PDF ファイルの確認
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PDF_FILE="${SCRIPT_DIR}/test_document.pdf"

if [ ! -f "$PDF_FILE" ]; then
    echo -e "${RED}[ERROR]${NC} test_document.pdf が見つかりません: $PDF_FILE"
    echo "  tests/test_document.md から PDF を生成してください（VSCode 拡張等）"
    exit 1
fi

# 前準備: チケット・コメント作成
STATUS=$(curl -s -o /tmp/at_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets" \
    -H "Content-Type: application/json" \
    -d '{"title": "添付テスト用チケット"}')
TICKET_ID=$(cat /tmp/at_response.json | jq -r '.id')

STATUS=$(curl -s -o /tmp/at_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets/${TICKET_ID}/comments" \
    -H "Content-Type: application/json" \
    -d '{"body": "添付テスト用コメント"}')
COMMENT_ID=$(cat /tmp/at_response.json | jq -r '.id')

# 1. チケットへの PDF アップロード
STATUS=$(curl -s -o /tmp/at_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets/${TICKET_ID}/attachments" \
    -F "file=@${PDF_FILE}")
BODY=$(cat /tmp/at_response.json)
assert_status "チケットへの PDF アップロード" "201" "$STATUS"
assert_json_field "アップロード - file_name" "$BODY" ".file_name" "test_document.pdf"
assert_json_field "アップロード - content_type" "$BODY" ".content_type" "application/pdf"

FILE_SIZE=$(echo "$BODY" | jq '.file_size')
if [ "$FILE_SIZE" -gt 0 ]; then
    echo -e "${GREEN}[PASS]${NC} アップロード - file_size > 0 (size: $FILE_SIZE)"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} アップロード - file_size が 0"
    FAIL=$((FAIL + 1))
fi
ATTACHMENT_ID=$(echo "$BODY" | jq -r '.id')

# 2. コメントへの PDF アップロード
STATUS=$(curl -s -o /tmp/at_response.json -w "%{http_code}" \
    -X POST "${BASE_URL}/api/tickets/${TICKET_ID}/comments/${COMMENT_ID}/attachments" \
    -F "file=@${PDF_FILE}")
BODY=$(cat /tmp/at_response.json)
assert_status "コメントへの PDF アップロード" "201" "$STATUS"
COMMENT_ATTACHMENT_ID=$(echo "$BODY" | jq -r '.id')

# 3. ファイルダウンロード（バイナリ比較）
STATUS=$(curl -s -o /tmp/downloaded_file.pdf -w "%{http_code}" \
    "${BASE_URL}/api/attachments/${ATTACHMENT_ID}/download")
assert_status "PDF ダウンロード" "200" "$STATUS"

ORIGINAL_SIZE=$(wc -c < "$PDF_FILE" | tr -d ' ')
DOWNLOADED_SIZE=$(wc -c < /tmp/downloaded_file.pdf | tr -d ' ')
if [ "$ORIGINAL_SIZE" = "$DOWNLOADED_SIZE" ]; then
    echo -e "${GREEN}[PASS]${NC} ダウンロードファイルサイズが一致 (${ORIGINAL_SIZE} bytes)"
    PASS=$((PASS + 1))
else
    echo -e "${RED}[FAIL]${NC} ダウンロードファイルサイズ不一致 (original: ${ORIGINAL_SIZE}, downloaded: ${DOWNLOADED_SIZE})"
    FAIL=$((FAIL + 1))
fi

# 4. AI 要約
STATUS=$(curl -s -o /tmp/at_response.json -w "%{http_code}" --max-time 120 \
    -X POST "${BASE_URL}/api/attachments/${ATTACHMENT_ID}/summarize")
if [ "$STATUS" = "503" ]; then
    echo -e "${GREEN}[PASS]${NC} AI 要約 - 未設定時 503 (status: $STATUS)"
    PASS=$((PASS + 1))
elif [ "$STATUS" = "200" ]; then
    BODY=$(cat /tmp/at_response.json)
    SUMMARY=$(echo "$BODY" | jq -r '.ai_summary')
    if [ "$SUMMARY" != "null" ] && [ -n "$SUMMARY" ]; then
        echo -e "${GREEN}[PASS]${NC} AI 要約 - 成功 (ai_summary が非空)"
        PASS=$((PASS + 1))
    else
        echo -e "${RED}[FAIL]${NC} AI 要約 - 200 だが ai_summary が空"
        FAIL=$((FAIL + 1))
    fi
else
    echo -e "${RED}[FAIL]${NC} AI 要約 - 予期しないステータス (status: $STATUS)"
    FAIL=$((FAIL + 1))
fi

# 5. 添付ファイル削除
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    -X DELETE "${BASE_URL}/api/attachments/${ATTACHMENT_ID}")
assert_status "添付ファイル削除" "204" "$STATUS"

# 6. 削除済み添付ファイルダウンロード
STATUS=$(curl -s -o /dev/null -w "%{http_code}" \
    "${BASE_URL}/api/attachments/${ATTACHMENT_ID}/download")
assert_status "削除済みダウンロード → 404" "404" "$STATUS"

# 後片付け
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/attachments/${COMMENT_ATTACHMENT_ID}" 2>/dev/null || true
curl -s -o /dev/null -X DELETE "${BASE_URL}/api/tickets/${TICKET_ID}"
rm -f /tmp/downloaded_file.pdf

print_summary
