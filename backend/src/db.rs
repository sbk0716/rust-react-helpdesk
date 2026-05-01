// =============================================================================
// db.rs — PostgreSQL コネクションプールの作成
// =============================================================================
//
// このモジュールは sqlx の PgPool（PostgreSQL コネクションプール）を作成します。
//
// コネクションプールとは:
//   DB への接続を事前に複数作っておき、リクエストごとに使い回す仕組みです。
//   毎回接続を作り直すのは遅いため、プールを使うことで高速化できます。
//
// PgPool の内部構造:
//   PgPool は内部で Arc<SharedPool> を持っています。つまり PgPool を clone しても
//   実際のコネクションプールは共有されます（コピーされません）。
//   そのため AppState で PgPool を保持し、Arc<AppState> で包んでも
//   二重 Arc にはならず、パフォーマンスの問題もありません。
// → 詳しくは docs/backend/axum-patterns-guide.md「PgPool の内部 Arc」参照
// =============================================================================

// PgPoolOptions: プール作成時のオプション（最大接続数、タイムアウト等）を設定する構造体
// PgPool: PostgreSQL 専用のコネクションプール型（Pool<Postgres> の型エイリアス）
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// PostgreSQL コネクションプールを作成して返す非同期関数。
///
/// # 引数
/// - `database_url`: PostgreSQL の接続 URL（例: "postgres://user:pass@host:5432/db"）
///   `&str` は文字列の「借用」です。この関数は URL を読むだけで所有権は不要なので、
///   &str（参照）で受け取ります。
///   → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用」参照
///
/// # 戻り値
/// - `PgPool`: 作成されたコネクションプール
///
/// # パニック
/// - DB に接続できない場合、expect() により panic します。
///   アプリ起動時の初期化なので、DB に繋がらなければ続行不可能と判断しています。
pub async fn create_pool(database_url: &str) -> PgPool {
    PgPoolOptions::new()
        // 最大同時接続数。サーバーの同時リクエスト数に応じて調整します。
        // PostgreSQL のデフォルト最大接続数は 100 なので、余裕を持って 10 に設定。
        .max_connections(10)
        // database_url に接続してプールを構築します。
        // .await で非同期処理の完了を待ちます。接続に時間がかかる場合はここで一時停止し、
        // 他のタスクに制御を譲ります。
        // → 詳しくは docs/backend/rust-patterns-for-beginners.md「async/await」参照
        .connect(database_url)
        .await
        // expect() は Result が Err の場合に指定メッセージ付きで panic します。
        // 起動時の初期化でのみ使い、リクエスト処理中では ? 演算子を使うべきです。
        .expect("Failed to create database pool")
}
