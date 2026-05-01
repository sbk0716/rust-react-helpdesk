// =============================================================================
// routes/mod.rs — ルーティングモジュールのルート
// =============================================================================
//
// URL パスと HTTP メソッドの組み合わせを、対応するハンドラ関数にマッピングする
// ルーティング定義を管理するモジュールです。
//
// 各サブモジュールは router() 関数を公開し、Router<SharedState> を返します。
// main.rs で .nest() を使ってプレフィックス付きでマウントされます。
//
// 例: routes::tickets::router() は main.rs で以下のように使われます:
//   .nest("/api/tickets", routes::tickets::router())
//   → "/api/tickets" + "/" = GET /api/tickets（一覧）
//   → "/api/tickets" + "/{id}" = GET /api/tickets/{id}（詳細）
//
// → 詳しくは docs/backend/routing-and-handlers.md 参照
// =============================================================================

pub mod attachments;
pub mod categories;
pub mod dashboard;
pub mod tickets;
