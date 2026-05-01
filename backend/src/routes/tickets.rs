// =============================================================================
// routes/tickets.rs — チケット関連のルーティング定義
// =============================================================================
//
// /api/tickets 配下の全ルートを定義します。
// main.rs で .nest("/api/tickets", routes::tickets::router()) としてマウントされるため、
// ここでの "/" は実際には "/api/tickets" に対応します。
//
// 定義されるルート:
//   GET    /api/tickets                                           → tickets::list
//   POST   /api/tickets                                           → tickets::create
//   GET    /api/tickets/{id}                                      → tickets::get
//   PUT    /api/tickets/{id}                                      → tickets::update
//   DELETE /api/tickets/{id}                                      → tickets::delete
//   GET    /api/tickets/{ticket_id}/comments                      → comments::list
//   POST   /api/tickets/{ticket_id}/comments                      → comments::create
//   DELETE /api/tickets/{ticket_id}/comments/{id}                 → comments::delete
//   POST   /api/tickets/{ticket_id}/attachments                   → attachments::upload_to_ticket
//   POST   /api/tickets/{ticket_id}/comments/{comment_id}/attachments → attachments::upload_to_comment
//
// → 詳しくは docs/backend/routing-and-handlers.md 参照
// =============================================================================

// axum::routing から HTTP メソッドヘルパーをインポート
// delete, get, post: 各 HTTP メソッドに対応するルーティングヘルパー関数
// .put() はメソッドチェーンで使えるため、個別インポートは不要
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post};
// Router: ルーティングを定義する構造体
use axum::Router;

use crate::handlers;
use crate::SharedState;

// ---------------------------------------------------------------------------
// router() — チケット配下のルーターを構築
// ---------------------------------------------------------------------------
// 戻り値: Router<SharedState>
// ジェネリクスの <SharedState> は「このルーターが SharedState 型の State を使用する」
// ことを示します。main.rs で .with_state(state) する際に型が一致する必要があります。
//
// この関数は async ではありません（fn、not async fn）。
// ルーターの構築はアプリ起動時に 1 回だけ行われる同期的な処理です。
pub fn router() -> Router<SharedState> {
    Router::new()
        // -------------------------------------------------------------------
        // チケット CRUD
        // -------------------------------------------------------------------
        // .route(パス, ハンドラ): パスと HTTP メソッドの組み合わせを登録。
        //
        // "/" は nest のプレフィックス "/api/tickets" と結合されて "/api/tickets" になります。
        //
        // get(handler).post(handler): 同じパスに対して複数メソッドをチェーンで登録。
        // GET / → list(), POST / → create()
        .route("/", get(handlers::tickets::list).post(handlers::tickets::create))
        // "/{id}" は "/api/tickets/{id}" になります。
        // {id} は Axum 0.8 のパスパラメータ構文です。
        // （Axum 0.7 以前は :id でしたが、0.8 から {id} に変更されました）
        //
        // get().put().delete() で同じパスに 3 メソッドを登録。
        .route(
            "/{id}",
            get(handlers::tickets::get)
                .put(handlers::tickets::update)
                .delete(handlers::tickets::delete),
        )
        // -------------------------------------------------------------------
        // コメント（チケットのサブリソース）
        // -------------------------------------------------------------------
        // RESTful 設計: コメントはチケットの子リソースなので、
        // /api/tickets/{ticket_id}/comments のようにネストした URL にします。
        .route(
            "/{ticket_id}/comments",
            get(handlers::comments::list).post(handlers::comments::create),
        )
        // コメント削除: {ticket_id} と {id} の 2 つのパスパラメータ。
        // ハンドラでは Path((ticket_id, comment_id)): Path<(Uuid, Uuid)> で取得。
        .route(
            "/{ticket_id}/comments/{id}",
            delete(handlers::comments::delete),
        )
        // -------------------------------------------------------------------
        // 添付ファイルアップロード（チケット / コメントのサブリソース）
        // -------------------------------------------------------------------
        // チケットに直接添付: POST /api/tickets/{ticket_id}/attachments
        .route(
            "/{ticket_id}/attachments",
            post(handlers::attachments::upload_to_ticket),
        )
        // コメントに添付: POST /api/tickets/{ticket_id}/comments/{comment_id}/attachments
        .route(
            "/{ticket_id}/comments/{comment_id}/attachments",
            post(handlers::attachments::upload_to_comment),
        )
        // 添付ファイルアップロードのサイズ制限（10MB）
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024))
}
