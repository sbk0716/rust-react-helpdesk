// =============================================================================
// models/ticket.rs — チケット関連のデータモデル定義
// =============================================================================
//
// このモジュールはチケットに関連する全ての構造体を定義しています。
// Rust では構造体に derive マクロを使って様々なトレイトを自動実装します。
//
// 主要な derive トレイト:
//   - Serialize: Rust構造体 → JSON 変換（レスポンス用）
//   - Deserialize: JSON → Rust構造体 変換（リクエスト用）
//   - sqlx::FromRow: DB のクエリ結果行 → Rust構造体 変換
//   - Debug: {:?} によるデバッグ出力
//
// 設計パターン:
//   - DB の行をそのまま受け取る「Row 型」(TicketWithCategoryRow)
//   - API レスポンス用に整形した「レスポンス型」(TicketWithCategory, TicketDetail)
//   - API リクエストを受け取る「リクエスト型」(CreateTicketRequest, UpdateTicketRequest)
//   これらを From トレイトで変換する「Row → レスポンス」パターンが中心です。
//
// → 詳しくは docs/backend/models-and-database.md 参照
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「derive マクロ」参照
// =============================================================================

// chrono: 日付・時刻を扱うクレート。DateTime<Utc> は UTC タイムゾーンの日時型。
use chrono::{DateTime, Utc};
// serde: シリアライズ/デシリアライズのフレームワーク。
//   Serialize: 構造体 → JSON（レスポンス送信時に使用）
//   Deserialize: JSON → 構造体（リクエスト受信時に使用）
use serde::{Deserialize, Serialize};
// uuid::Uuid: UUID v4 型。DB の主キーに使用。
use uuid::Uuid;

// super:: は親モジュール（models/mod.rs）を指します。
// そこから attachment::Attachment と comment::CommentWithAttachments をインポート。
// TicketDetail の中で使うためです。
use super::attachment::Attachment;
use super::comment::CommentWithAttachments;

// ---------------------------------------------------------------------------
// Ticket — DB テーブルとの 1:1 マッピング（基本型）
// ---------------------------------------------------------------------------
// sqlx::FromRow: sqlx の query_as() で DB の行を自動的にこの構造体に変換するためのトレイト。
// フィールド名が DB のカラム名と一致している必要があります。
//
// status / priority はDBでは ENUM 型ですが、Rust 側では String で受け取っています。
// SQL で `t.status::text` とキャストすることで文字列として取得します。
#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct Ticket {
    pub id: Uuid,
    pub title: String,
    /// Option<String>: description は NULL 許容カラムのため Option で表現。
    /// NULL → None, 値あり → Some("テキスト")
    pub description: Option<String>,
    /// DB では helpdesk.ticket_status ENUM。SQL で ::text キャストして文字列で受け取る。
    pub status: String,
    /// DB では helpdesk.ticket_priority ENUM。同様に ::text キャスト。
    pub priority: String,
    /// カテゴリとの外部キー。カテゴリ未設定の場合は None。
    pub category_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// TicketWithCategory — API レスポンス用（カテゴリ情報をネスト）
// ---------------------------------------------------------------------------
// 一覧 API のレスポンスで使用。category を CategoryRef オブジェクトとして
// ネストすることで、フロントエンドが扱いやすい形式にしています。
//
// sqlx::FromRow を derive していない理由:
//   この構造体には category フィールドがあり、DB のフラットな行とは構造が異なります。
//   DB の行は TicketWithCategoryRow で受け取り、From トレイトで変換します。
#[derive(Debug, Serialize)]
pub struct TicketWithCategory {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub priority: String,
    pub category_id: Option<Uuid>,
    /// カテゴリ情報（id + name）。カテゴリ未設定なら None。
    /// JSON では { "category": { "id": "...", "name": "..." } } のようにネストされる。
    pub category: Option<CategoryRef>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// TicketWithCategoryRow — DB クエリ結果の行マッピング用
// ---------------------------------------------------------------------------
// LEFT JOIN で category テーブルを結合した結果をフラットに受け取る構造体。
// DB の行は「ticket のカラム + category_name カラム」というフラットな構造なので、
// ネストした TicketWithCategory ではなく、この中間型で受け取ります。
//
// この Row 型 → TicketWithCategory への変換は下の From 実装で行います。
#[derive(Debug, sqlx::FromRow)]
pub struct TicketWithCategoryRow {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub priority: String,
    pub category_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// LEFT JOIN で取得したカテゴリ名。カテゴリ未設定なら None。
    /// SQL: `c.name AS category_name`
    pub category_name: Option<String>,
}

// ---------------------------------------------------------------------------
// From<TicketWithCategoryRow> for TicketWithCategory — 型変換の実装
// ---------------------------------------------------------------------------
// From トレイトを実装すると、.into() メソッドで型変換ができるようになります。
// 例: let ticket: TicketWithCategory = row.into();
//
// この変換ではフラットな (category_id, category_name) を
// ネストした CategoryRef オブジェクトに組み立てています。
//
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「From トレイト」参照
impl From<TicketWithCategoryRow> for TicketWithCategory {
    fn from(row: TicketWithCategoryRow) -> Self {
        // (Option<Uuid>, Option<String>) のタプルでパターンマッチ。
        // 両方 Some の場合のみ CategoryRef を作成し、それ以外は None。
        // match のアーム `_` は「それ以外のすべて」を意味するワイルドカードパターン。
        let category = match (row.category_id, row.category_name) {
            (Some(id), Some(name)) => Some(CategoryRef { id, name }),
            _ => None,
        };
        // Self はこの impl の対象型（TicketWithCategory）の省略形。
        // フィールド名と変数名が同じ場合、`id: row.id` の代わりに
        // 構造体更新構文は使えないので個別に指定しています。
        Self {
            id: row.id,
            title: row.title,
            description: row.description,
            status: row.status,
            priority: row.priority,
            category_id: row.category_id,
            category,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

// ---------------------------------------------------------------------------
// CategoryRef — チケット内でカテゴリを参照するための軽量型
// ---------------------------------------------------------------------------
// カテゴリの全情報ではなく id と name だけを含む軽量な構造体。
// チケット一覧のレスポンスサイズを抑えるために使用。
#[derive(Debug, Serialize)]
pub struct CategoryRef {
    pub id: Uuid,
    pub name: String,
}

// ---------------------------------------------------------------------------
// TicketDetail — チケット詳細 API のレスポンス型
// ---------------------------------------------------------------------------
// チケットの基本情報に加えて、コメント一覧と添付ファイル一覧を含む
// 「詳細表示」用のフルレスポンス型です。
// GET /api/tickets/{id} のレスポンスとして使用します。
#[derive(Debug, Serialize)]
pub struct TicketDetail {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub priority: String,
    pub category_id: Option<Uuid>,
    pub category: Option<CategoryRef>,
    /// このチケットに紐づくコメント一覧（各コメントに添付ファイルを含む）
    pub comments: Vec<CommentWithAttachments>,
    /// このチケットに直接紐づく添付ファイル一覧（コメント経由でないもの）
    pub attachments: Vec<Attachment>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// CreateTicketRequest — チケット作成リクエストボディ
// ---------------------------------------------------------------------------
// Deserialize: JSON リクエストボディを自動的にこの構造体に変換。
// Axum の Json<CreateTicketRequest> エクストラクタで使用。
//
// priority, category_id は Option なので、リクエストに含めなくてもOK。
// ハンドラ側で priority のデフォルト値（"medium"）を設定しています。
#[derive(Debug, Deserialize)]
pub struct CreateTicketRequest {
    pub title: String,
    pub description: Option<String>,
    /// 優先度（"low" / "medium" / "high" / "urgent"）。省略時は "medium"。
    pub priority: Option<String>,
    /// カテゴリID。省略可能。
    pub category_id: Option<Uuid>,
}

// ---------------------------------------------------------------------------
// UpdateTicketRequest — チケット更新リクエストボディ
// ---------------------------------------------------------------------------
// 部分更新（PATCH 的な更新）をサポートするため、全フィールドが Option です。
// フィールドが None の場合は更新しない（既存値を維持）という意味です。
//
// 特殊なのは category_id: Option<Option<Uuid>> です。
//   - None: category_id フィールド自体がリクエストに含まれない → 更新しない
//   - Some(None): category_id: null が明示的に送信された → カテゴリを解除
//   - Some(Some(uuid)): category_id: "uuid" が送信された → カテゴリを変更
// この二重 Option パターンにより「未送信」と「null を明示送信」を区別できます。
#[derive(Debug, Deserialize)]
pub struct UpdateTicketRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    /// 二重 Option: 「フィールド未送信」と「null 明示送信」を区別するため。
    /// → handlers/tickets.rs の update() でこの区別を活用しています。
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub category_id: Option<Option<Uuid>>,
}

/// カスタムデシリアライザ: JSON フィールドの「未送信」と「null 送信」を区別する。
/// - フィールドなし → `#[serde(default)]` により `None`（変更なし）
/// - `null` → `Some(None)`（NULL にセット）
/// - 値あり → `Some(Some(value))`（新しい値にセット）
fn deserialize_optional_field<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::deserialize(deserializer)?))
}

// ---------------------------------------------------------------------------
// ListTicketsParams — チケット一覧のクエリパラメータ
// ---------------------------------------------------------------------------
// Deserialize: URL クエリパラメータを自動的にこの構造体に変換。
// Axum の Query<ListTicketsParams> エクストラクタで使用。
// 例: GET /api/tickets?status=open&priority=high&page=2&per_page=10
//
// 全フィールドが Option なので、どのパラメータも省略可能です。
#[derive(Debug, Deserialize)]
pub struct ListTicketsParams {
    /// ステータスでフィルタ（例: "open", "in_progress", "resolved", "closed"）
    pub status: Option<String>,
    /// 優先度でフィルタ（例: "low", "medium", "high", "urgent"）
    pub priority: Option<String>,
    /// カテゴリIDでフィルタ
    pub category_id: Option<Uuid>,
    /// タイトル・説明のテキスト検索（ILIKE による部分一致）
    pub search: Option<String>,
    /// ページ番号（1始まり）。デフォルト: 1
    pub page: Option<i64>,
    /// 1ページあたりの件数。デフォルト: 20、最大: 100
    pub per_page: Option<i64>,
}

// ---------------------------------------------------------------------------
// RecentTicket — ダッシュボードの最新チケット表示用
// ---------------------------------------------------------------------------
// ダッシュボード API で使用する、チケットの要約情報のみを含む軽量型。
#[derive(Debug, Serialize)]
pub struct RecentTicket {
    pub id: Uuid,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub created_at: DateTime<Utc>,
}
