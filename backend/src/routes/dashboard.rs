// =============================================================================
// routes/dashboard.rs — ダッシュボード関連のルーティング定義
// =============================================================================
//
// /api/dashboard 配下のルートを定義します。
// main.rs で .nest("/api/dashboard", routes::dashboard::router()) としてマウント。
//
// 定義されるルート:
//   GET /api/dashboard/stats → dashboard::stats  ダッシュボード統計
// =============================================================================

use axum::routing::get;
use axum::Router;

use crate::handlers;
use crate::SharedState;

/// ダッシュボードのルーターを構築して返す。
/// 現在は統計エンドポイント 1 つのみ。
pub fn router() -> Router<SharedState> {
    // "/stats" は nest のプレフィックスと結合して "/api/dashboard/stats" になります。
    Router::new().route("/stats", get(handlers::dashboard::stats))
}
