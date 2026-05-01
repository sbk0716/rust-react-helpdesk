// =============================================================================
// models/comment.rs — コメント関連のデータモデル定義
// =============================================================================
//
// チケットに対するコメントのデータモデルです。
//
// 構造体の役割:
//   - Comment: DB の行と 1:1 マッピング
//   - CommentWithAttachments: コメント + 添付ファイル一覧（API レスポンス用）
//   - CreateCommentRequest: コメント作成リクエストボディ
// =============================================================================

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// 親モジュール（models/mod.rs）経由で attachment モジュールにアクセス
use super::attachment::Attachment;

// ---------------------------------------------------------------------------
// Comment — DB の comment テーブルとの 1:1 マッピング
// ---------------------------------------------------------------------------
// #[derive(Debug, sqlx::FromRow, Serialize, Clone)] で 4 つのトレイトを自動実装。
//
// Clone を derive している理由:
//   handlers/tickets.rs の fetch_ticket_detail() で、Comment のベクタをイテレートして
//   CommentWithAttachments に変換する際、into_iter() で所有権が移動します。
//   Comment 自体は Clone 可能にしておくことで、必要に応じてコピーできます。
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
#[derive(Debug, sqlx::FromRow, Serialize, Clone)]
pub struct Comment {
    pub id: Uuid,
    /// このコメントが紐づくチケットの ID
    pub ticket_id: Uuid,
    /// コメント本文
    pub body: String,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// CommentWithAttachments — コメント + 添付ファイル一覧（レスポンス用）
// ---------------------------------------------------------------------------
// チケット詳細 API（TicketDetail）のレスポンスに含まれるコメント情報。
// 各コメントに紐づく添付ファイル一覧を含みます。
//
// sqlx::FromRow を derive していない理由:
//   DB のクエリ結果はフラットな行なので、「コメント + 添付ファイルの配列」という
//   ネスト構造は直接マッピングできません。
//   handlers/tickets.rs の fetch_ticket_detail() で手動で組み立てています。
#[derive(Debug, Serialize)]
pub struct CommentWithAttachments {
    pub id: Uuid,
    pub ticket_id: Uuid,
    pub body: String,
    pub created_at: DateTime<Utc>,
    /// このコメントに紐づく添付ファイル一覧
    pub attachments: Vec<Attachment>,
}

// ---------------------------------------------------------------------------
// CreateCommentRequest — コメント作成リクエストボディ
// ---------------------------------------------------------------------------
// POST /api/tickets/{ticket_id}/comments のリクエストボディ。
// body のみの単純な構造。ticket_id はURLパスから取得するためここには含みません。
#[derive(Debug, Deserialize)]
pub struct CreateCommentRequest {
    /// コメント本文（必須）
    pub body: String,
}
