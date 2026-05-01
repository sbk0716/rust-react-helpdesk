#!/usr/bin/env bash
# =============================================================================
# DB 管理スクリプト — マイグレーション状況確認・バックアップ・リカバリ
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
BACKUP_DIR="$PROJECT_ROOT/backups"
COMPOSE_FILE="$PROJECT_ROOT/compose.yaml"

# .env から DB 接続情報を読み込む
if [ -f "$PROJECT_ROOT/.env" ]; then
    set -a
    # shellcheck disable=SC1091
    source "$PROJECT_ROOT/.env"
    set +a
fi

DB_USER="${POSTGRES_USER:-helpdesk}"
DB_NAME="${POSTGRES_DB:-helpdesk}"
DB_SERVICE="db"

# ---------------------------------------------------------------------------
# ヘルパー関数
# ---------------------------------------------------------------------------
info()  { echo -e "\033[0;36m[INFO]\033[0m  $*"; }
warn()  { echo -e "\033[0;33m[WARN]\033[0m  $*"; }
error() { echo -e "\033[0;31m[ERROR]\033[0m $*"; }
ok()    { echo -e "\033[0;32m[OK]\033[0m    $*"; }

check_db_running() {
    if ! docker compose -f "$COMPOSE_FILE" ps --status running "$DB_SERVICE" 2>/dev/null | grep -q "$DB_SERVICE"; then
        error "PostgreSQL コンテナ ($DB_SERVICE) が起動していません"
        error "  → docker compose up -d db"
        exit 1
    fi
}

db_exec() {
    docker compose -f "$COMPOSE_FILE" exec -T "$DB_SERVICE" \
        psql -U "$DB_USER" -d "$DB_NAME" "$@"
}

# ---------------------------------------------------------------------------
# status — マイグレーション適用状況を表示
# ---------------------------------------------------------------------------
cmd_status() {
    info "マイグレーション適用状況を確認中..."
    check_db_running

    # _sqlx_migrations テーブルの存在確認
    local exists
    exists=$(db_exec -tAc "SELECT EXISTS(SELECT 1 FROM information_schema.tables WHERE table_name = '_sqlx_migrations');")

    if [ "$exists" != "t" ]; then
        warn "_sqlx_migrations テーブルが存在しません（マイグレーション未実行）"
        return
    fi

    echo ""
    echo "=== 適用済みマイグレーション ==="
    db_exec -c "SELECT version, description, installed_on, success FROM _sqlx_migrations ORDER BY version;"
    echo ""

    # 失敗レコードの確認
    local failed_count
    failed_count=$(db_exec -tAc "SELECT COUNT(*) FROM _sqlx_migrations WHERE success = false;")

    if [ "$failed_count" -gt "0" ]; then
        warn "失敗したマイグレーションが ${failed_count} 件あります"
        warn "  → ./scripts/db-manage.sh reset-failed で失敗レコードを削除し、再実行可能にできます"
    else
        ok "全マイグレーション正常"
    fi
}

# ---------------------------------------------------------------------------
# backup — DB バックアップ（pg_dump）
# ---------------------------------------------------------------------------
cmd_backup() {
    check_db_running
    mkdir -p "$BACKUP_DIR"

    local timestamp
    timestamp=$(date +%Y%m%d_%H%M%S)
    local backup_file="$BACKUP_DIR/${DB_NAME}_${timestamp}.sql"

    info "バックアップ中: $backup_file"
    docker compose -f "$COMPOSE_FILE" exec -T "$DB_SERVICE" \
        pg_dump -U "$DB_USER" -d "$DB_NAME" --clean --if-exists > "$backup_file"

    local size
    size=$(wc -c < "$backup_file" | tr -d ' ')
    ok "バックアップ完了: $backup_file (${size} bytes)"
}

# ---------------------------------------------------------------------------
# restore <file> — バックアップからリストア
# ---------------------------------------------------------------------------
cmd_restore() {
    local file="$1"
    if [ ! -f "$file" ]; then
        error "ファイルが見つかりません: $file"
        exit 1
    fi

    check_db_running

    warn "データベース '$DB_NAME' を '$file' からリストアします"
    warn "現在のデータは上書きされます"
    read -r -p "続行しますか？ (y/N): " confirm
    if [ "$confirm" != "y" ] && [ "$confirm" != "Y" ]; then
        info "キャンセルしました"
        exit 0
    fi

    info "リストア中..."
    docker compose -f "$COMPOSE_FILE" exec -T "$DB_SERVICE" \
        psql -U "$DB_USER" -d "$DB_NAME" < "$file"

    ok "リストア完了"
}

# ---------------------------------------------------------------------------
# reset-failed — 失敗したマイグレーションレコードを削除
# ---------------------------------------------------------------------------
cmd_reset_failed() {
    check_db_running

    local exists
    exists=$(db_exec -tAc "SELECT EXISTS(SELECT 1 FROM information_schema.tables WHERE table_name = '_sqlx_migrations');")

    if [ "$exists" != "t" ]; then
        warn "_sqlx_migrations テーブルが存在しません"
        return
    fi

    local failed_count
    failed_count=$(db_exec -tAc "SELECT COUNT(*) FROM _sqlx_migrations WHERE success = false;")

    if [ "$failed_count" -eq "0" ]; then
        ok "失敗したマイグレーションはありません"
        return
    fi

    warn "失敗したマイグレーション ${failed_count} 件を表示:"
    db_exec -c "SELECT version, description FROM _sqlx_migrations WHERE success = false ORDER BY version;"

    read -r -p "これらのレコードを削除しますか？ (y/N): " confirm
    if [ "$confirm" != "y" ] && [ "$confirm" != "Y" ]; then
        info "キャンセルしました"
        exit 0
    fi

    db_exec -c "DELETE FROM _sqlx_migrations WHERE success = false;"
    ok "失敗レコードを削除しました。アプリケーション再起動でマイグレーションが再実行されます"
    info "  → docker compose restart backend"
}

# ---------------------------------------------------------------------------
# メイン
# ---------------------------------------------------------------------------
usage() {
    cat <<EOF
使い方: $0 <command> [args]

コマンド:
  status          マイグレーション適用状況を表示
  backup          DB バックアップを backups/ に保存
  restore <file>  バックアップファイルからリストア
  reset-failed    失敗したマイグレーションレコードを削除（再実行可能にする）

例:
  $0 status
  $0 backup
  $0 restore backups/helpdesk_20260211_120000.sql
  $0 reset-failed
EOF
}

case "${1:-}" in
    status)       cmd_status ;;
    backup)       cmd_backup ;;
    restore)
        if [ -z "${2:-}" ]; then
            error "リストアファイルを指定してください"
            echo "  例: $0 restore backups/helpdesk_20260211_120000.sql"
            exit 1
        fi
        cmd_restore "$2"
        ;;
    reset-failed) cmd_reset_failed ;;
    *)            usage; exit 1 ;;
esac
