// =============================================================================
// models/category.rs — カテゴリ関連のデータモデル定義
// =============================================================================
//
// チケットを分類するための「カテゴリ」に関する構造体を定義します。
//
// 構造体の役割:
//   - Category: DB のカラムとの完全なマッピング（レスポンス兼用）
//   - CategorySummary: id と name のみの軽量版
//   - CreateCategoryRequest: 作成リクエストの JSON ボディ
//   - UpdateCategoryRequest: 更新リクエストの JSON ボディ
// =============================================================================

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Category — カテゴリの DB 行マッピング & レスポンス型
// ---------------------------------------------------------------------------
// #[derive(Debug, sqlx::FromRow, Serialize)] で 3 つのトレイトを自動実装:
//   - Debug: デバッグ出力用
//   - sqlx::FromRow: DB のクエリ結果行 → この構造体への自動変換
//     query_as::<_, Category>() で使用。フィールド名がカラム名と一致する必要がある。
//   - Serialize: 構造体 → JSON 変換。Axum の Json<Category> でレスポンス送信に使用。
//
// この構造体は「DB 行の受け取り」と「API レスポンス」の両方に使われています。
// シンプルな CRUD ではこの兼用パターンが一般的です。
// より複雑なケース（チケットの TicketWithCategoryRow → TicketWithCategory 変換のような）
// では、DB 用とレスポンス用で構造体を分けることもあります。
#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    /// カテゴリの説明文。省略可能。
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// CategorySummary — ID と名前のみの軽量版
// ---------------------------------------------------------------------------
// ダッシュボード API やドロップダウン選択肢等、
// カテゴリの詳細が不要な場面で使用する軽量な構造体です。
#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct CategorySummary {
    pub id: Uuid,
    pub name: String,
}

// ---------------------------------------------------------------------------
// CreateCategoryRequest — カテゴリ作成リクエストボディ
// ---------------------------------------------------------------------------
// Deserialize: JSON → 構造体の自動変換。
// Axum の Json<CreateCategoryRequest> エクストラクタで使用。
//
// Serialize を derive していない理由:
//   この構造体はリクエストの受け取り専用で、レスポンスとして返すことがないためです。
//   不要なトレイトは derive しないことで、コンパイル時間と生成コードを削減できます。
#[derive(Debug, Deserialize)]
pub struct CreateCategoryRequest {
    /// カテゴリ名（必須）
    pub name: String,
    /// カテゴリの説明文（省略可能）
    pub description: Option<String>,
}

// ---------------------------------------------------------------------------
// UpdateCategoryRequest — カテゴリ更新リクエストボディ
// ---------------------------------------------------------------------------
// 部分更新をサポートするため、全フィールドが Option です。
// None のフィールドは SQL で COALESCE により既存値が維持されます。
#[derive(Debug, Deserialize)]
pub struct UpdateCategoryRequest {
    /// 新しいカテゴリ名。None なら更新しない。
    pub name: Option<String>,
    /// 新しい説明文。None なら更新しない。
    pub description: Option<String>,
}
