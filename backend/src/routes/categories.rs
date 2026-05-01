// =============================================================================
// routes/categories.rs — カテゴリ関連のルーティング定義
// =============================================================================
//
// /api/categories 配下の全ルートを定義します。
// main.rs で .nest("/api/categories", routes::categories::router()) としてマウント。
//
// 定義されるルート:
//   GET    /api/categories        → categories::list
//   POST   /api/categories        → categories::create
//   GET    /api/categories/{id}   → categories::get
//   PUT    /api/categories/{id}   → categories::update
//   DELETE /api/categories/{id}   → categories::delete
// =============================================================================

use axum::routing::get;
use axum::Router;

use crate::handlers;
use crate::SharedState;

/// カテゴリ CRUD のルーターを構築して返す。
pub fn router() -> Router<SharedState> {
    Router::new()
        // "/" → GET（一覧）+ POST（作成）
        .route(
            "/",
            get(handlers::categories::list).post(handlers::categories::create),
        )
        // "/{id}" → GET（詳細）+ PUT（更新）+ DELETE（削除）
        .route(
            "/{id}",
            get(handlers::categories::get)
                .put(handlers::categories::update)
                .delete(handlers::categories::delete),
        )
}
