// =============================================================================
// handlers/dashboard.rs — ダッシュボード統計ハンドラ
// =============================================================================
//
// ダッシュボード画面で表示する各種統計情報を集計して返します。
//
// エンドポイント:
//   GET /api/dashboard/stats → stats() ダッシュボード統計取得
//
// 返す情報:
//   - チケット総数
//   - ステータス別件数（open / in_progress / resolved / closed）
//   - 優先度別件数（low / medium / high / critical）
//   - カテゴリ別件数
//   - 最新チケット 5 件
//
// 設計ポイント:
//   - 複数のクエリを順次実行して統計情報を収集
//   - DB の行（Row 型）をレスポンス用の構造体に手動変換
//   - ENUM 値は ::text でキャストして String として受け取り、match で仕分け
// =============================================================================

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::ticket::RecentTicket;
use crate::SharedState;

// ---------------------------------------------------------------------------
// レスポンス型定義
// ---------------------------------------------------------------------------
// ダッシュボード専用のレスポンス構造体群。
// この handler ファイル内で定義しているのは、他のハンドラから参照されないためです。
// 共有が必要なら models/ に移動しますが、ダッシュボード固有なのでここに定義。

/// ダッシュボード統計のトップレベルレスポンス
#[derive(Debug, Serialize)]
pub struct DashboardStats {
    /// チケット総数
    pub total_tickets: i64,
    /// ステータス別件数
    pub by_status: StatusCounts,
    /// 優先度別件数
    pub by_priority: PriorityCounts,
    /// カテゴリ別件数の配列
    pub by_category: Vec<CategoryCount>,
    /// 最新チケット 5 件
    pub recent_tickets: Vec<RecentTicket>,
}

/// ステータス別件数
#[derive(Debug, Serialize)]
pub struct StatusCounts {
    pub open: i64,
    pub in_progress: i64,
    pub resolved: i64,
    pub closed: i64,
}

/// 優先度別件数
#[derive(Debug, Serialize)]
pub struct PriorityCounts {
    pub low: i64,
    pub medium: i64,
    pub high: i64,
    pub critical: i64,
}

/// カテゴリ別件数（API レスポンス用）
#[derive(Debug, Serialize)]
pub struct CategoryCount {
    pub category_id: Option<Uuid>,
    /// カテゴリ名（未分類の場合は "未分類" を設定）
    pub category_name: String,
    pub count: i64,
}

// ---------------------------------------------------------------------------
// DB 行マッピング用の内部構造体（Row 型）
// ---------------------------------------------------------------------------
// これらは DB クエリ結果をフラットに受け取るための内部構造体です。
// Serialize を derive していないのは API レスポンスとして直接使わないためです。
// pub も付けていません（このファイル内でのみ使用）。

/// ステータス別 GROUP BY の行
#[derive(Debug, sqlx::FromRow)]
struct StatusCountRow {
    status: String,
    count: i64,
}

/// 優先度別 GROUP BY の行
#[derive(Debug, sqlx::FromRow)]
struct PriorityCountRow {
    priority: String,
    count: i64,
}

/// カテゴリ別 GROUP BY の行
#[derive(Debug, sqlx::FromRow)]
struct CategoryCountRow {
    category_id: Option<Uuid>,
    /// LEFT JOIN でカテゴリ名を取得。カテゴリ未設定のチケットは None。
    category_name: Option<String>,
    count: i64,
}

/// 最新チケットの行
#[derive(Debug, sqlx::FromRow)]
struct RecentTicketRow {
    id: Uuid,
    title: String,
    status: String,
    priority: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

// ---------------------------------------------------------------------------
// stats — ダッシュボード統計取得
// ---------------------------------------------------------------------------
// GET /api/dashboard/stats
//
// 5 つの DB クエリを実行して統計情報を集約します。
// 各クエリは独立しているため、パフォーマンスが必要なら tokio::join! で
// 並行実行することも可能ですが、現状はシーケンシャルに実行しています。
pub async fn stats(
    State(state): State<SharedState>,
) -> Result<Json<DashboardStats>, AppError> {
    // -----------------------------------------------------------------------
    // 1. チケット総数を取得
    // -----------------------------------------------------------------------
    // query_scalar::<_, i64> は単一カラム・単一行の値を i64 として取得します。
    // COUNT(*) は PostgreSQL では bigint（= i64）を返します。
    let total_tickets =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM helpdesk.ticket")
            .fetch_one(&state.db)
            .await?;

    // -----------------------------------------------------------------------
    // 2. ステータス別件数を取得
    // -----------------------------------------------------------------------
    // GROUP BY status で各ステータスの件数を集計。
    // status::text で ENUM を文字列にキャスト（Rust 側で String として受け取るため）。
    let status_rows = sqlx::query_as::<_, StatusCountRow>(
        "SELECT status::text, COUNT(*) as count FROM helpdesk.ticket GROUP BY status",
    )
    .fetch_all(&state.db)
    .await?;

    // let mut で可変変数として初期化。後で各フィールドを更新するため mut が必要。
    let mut by_status = StatusCounts {
        open: 0,
        in_progress: 0,
        resolved: 0,
        closed: 0,
    };
    // &status_rows で参照イテレート（所有権を保持）
    for row in &status_rows {
        // .as_str() は String → &str の変換。match の各パターンと比較するために必要。
        // _ => {} はどのパターンにもマッチしなかった場合（未知のステータス）。何もしない。
        match row.status.as_str() {
            "open" => by_status.open = row.count,
            "in_progress" => by_status.in_progress = row.count,
            "resolved" => by_status.resolved = row.count,
            "closed" => by_status.closed = row.count,
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // 3. 優先度別件数を取得
    // -----------------------------------------------------------------------
    let priority_rows = sqlx::query_as::<_, PriorityCountRow>(
        "SELECT priority::text, COUNT(*) as count FROM helpdesk.ticket GROUP BY priority",
    )
    .fetch_all(&state.db)
    .await?;

    let mut by_priority = PriorityCounts {
        low: 0,
        medium: 0,
        high: 0,
        critical: 0,
    };
    for row in &priority_rows {
        match row.priority.as_str() {
            "low" => by_priority.low = row.count,
            "medium" => by_priority.medium = row.count,
            "high" => by_priority.high = row.count,
            "critical" => by_priority.critical = row.count,
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // 4. カテゴリ別件数を取得
    // -----------------------------------------------------------------------
    // LEFT JOIN でカテゴリ名を結合。カテゴリ未設定のチケットも含める。
    // ORDER BY count DESC で件数の多い順にソート。
    let category_rows = sqlx::query_as::<_, CategoryCountRow>(
        r#"SELECT t.category_id, c.name AS category_name, COUNT(*) AS count
           FROM helpdesk.ticket t
           LEFT JOIN helpdesk.category c ON c.id = t.category_id
           GROUP BY t.category_id, c.name
           ORDER BY count DESC"#,
    )
    .fetch_all(&state.db)
    .await?;

    // Row 型 → レスポンス型への変換
    // .into_iter(): 所有権を移動してイテレート（元のベクタは使えなくなる）
    // .map(|r| ...): 各行を CategoryCount に変換
    // .collect(): イテレータを Vec に収集
    let by_category: Vec<CategoryCount> = category_rows
        .into_iter()
        .map(|r| CategoryCount {
            category_id: r.category_id,
            // .unwrap_or_else(): None の場合にクロージャを実行してデフォルト値を返す。
            // カテゴリ未設定（NULL）のチケットは "未分類" と表示。
            category_name: r.category_name.unwrap_or_else(|| "未分類".to_string()),
            count: r.count,
        })
        .collect();

    // -----------------------------------------------------------------------
    // 5. 最新チケット 5 件を取得
    // -----------------------------------------------------------------------
    // LIMIT 5 で最新 5 件のみ取得。ダッシュボードのプレビュー表示用。
    let recent_rows = sqlx::query_as::<_, RecentTicketRow>(
        r#"SELECT id, title, status::text, priority::text, created_at
           FROM helpdesk.ticket
           ORDER BY created_at DESC
           LIMIT 5"#,
    )
    .fetch_all(&state.db)
    .await?;

    // RecentTicketRow → RecentTicket への変換
    let recent_tickets: Vec<RecentTicket> = recent_rows
        .into_iter()
        .map(|r| RecentTicket {
            id: r.id,
            title: r.title,
            status: r.status,
            priority: r.priority,
            created_at: r.created_at,
        })
        .collect();

    // -----------------------------------------------------------------------
    // レスポンスの組み立て
    // -----------------------------------------------------------------------
    Ok(Json(DashboardStats {
        total_tickets,
        by_status,
        by_priority,
        by_category,
        recent_tickets,
    }))
}
