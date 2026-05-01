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
