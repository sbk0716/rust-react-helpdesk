// =============================================================================
// models/mod.rs — データモデルモジュールのルート
// =============================================================================
//
// このファイルは models/ ディレクトリのモジュール定義です。
// Rust では、ディレクトリをモジュールとして認識させるには mod.rs が必要です。
//
// models/ 配下のモジュール構成:
//   - ticket.rs:     チケット関連の構造体（リクエスト / レスポンス / DB行マッピング）
//   - category.rs:   カテゴリ関連の構造体
//   - comment.rs:    コメント関連の構造体
//   - attachment.rs:  添付ファイル関連の構造体
//
// 加えて、このファイル自体に PaginatedResponse<T> を定義しています。
// これは全一覧系 API で共通的に使うページネーションレスポンスの型です。
// =============================================================================

// サブモジュールの宣言（pub で公開）
pub mod attachment;
pub mod category;
pub mod comment;
pub mod ticket;

// serde::Serialize: 構造体を JSON に変換（シリアライズ）するためのトレイト。
// #[derive(Serialize)] を使うと自動実装されます。
use serde::Serialize;

// ---------------------------------------------------------------------------
// PaginatedResponse<T> — ページネーション付きレスポンスの汎用型
// ---------------------------------------------------------------------------
// ジェネリクス <T: Serialize> により、T にどんな型（TicketWithCategory, Category 等）でも
// 使える汎用的なページネーション構造体になっています。
//
// `T: Serialize` はトレイト境界（trait bound）です。
// 「T は Serialize を実装している型でなければならない」という制約です。
// これにより、PaginatedResponse<T> 全体を JSON にシリアライズできることが保証されます。
//
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「トレイト」セクション参照
//
// #[derive(Debug, Serialize)] で以下を自動実装:
//   - Debug: デバッグ出力用（{:?} フォーマット）
//   - Serialize: JSON シリアライズ（Axum の Json<T> でレスポンスに変換）
#[derive(Debug, Serialize)]
pub struct PaginatedResponse<T: Serialize> {
    /// 現在のページに含まれるデータの配列
    /// Vec<T> は可変長配列（動的配列）です。
    pub data: Vec<T>,

    /// 全件数（フィルター条件を満たす全レコード数）
    /// i64 を使っているのは PostgreSQL の COUNT() が bigint（= i64）を返すためです。
    pub total: i64,

    /// 現在のページ番号（1 始まり）
    pub page: i64,

    /// 1ページあたりの件数
    pub per_page: i64,

    /// 総ページ数（total / per_page の切り上げ）
    pub total_pages: i64,
}
