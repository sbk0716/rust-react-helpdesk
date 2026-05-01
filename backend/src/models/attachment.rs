// =============================================================================
// models/attachment.rs — 添付ファイル関連のデータモデル定義
// =============================================================================
//
// チケットまたはコメントに添付されるファイルのデータモデルです。
// ファイルの実体は Azure Blob Storage に保存され、
// DB にはメタ情報（ファイル名、サイズ、Blob のパス等）を保持します。
//
// 構造体の役割:
//   - Attachment: DB の attachment テーブルとの 1:1 マッピング（レスポンス兼用）
//   - AiSummaryResponse: AI 要約結果のレスポンス
// =============================================================================

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Attachment — 添付ファイルの DB 行マッピング & レスポンス型
// ---------------------------------------------------------------------------
// #[derive(Debug, sqlx::FromRow, Serialize, Clone)] で 4 つのトレイトを自動実装。
//
// Clone を derive している理由:
//   handlers/tickets.rs の fetch_ticket_detail() で、全添付ファイルのベクタから
//   .iter().filter().cloned().collect() で条件に合うものをコピーして新しい
//   Vec<Attachment> を作成しています。.cloned() は Clone トレイトが必要です。
//
// ticket_id と comment_id の関係:
//   - チケットに直接添付: ticket_id = Some(id), comment_id = None
//   - コメントに添付: ticket_id = Some(id), comment_id = Some(id)
//   ticket_id は常にセットされ、comment_id は「どのコメント経由か」を示します。
#[derive(Debug, sqlx::FromRow, Serialize, Clone)]
pub struct Attachment {
    pub id: Uuid,
    /// 添付先チケットの ID。チケット直接添付でもコメント経由でも設定される。
    pub ticket_id: Option<Uuid>,
    /// 添付先コメントの ID。チケットに直接添付した場合は None。
    pub comment_id: Option<Uuid>,
    /// アップロード時のファイル名（例: "report.pdf"）
    pub file_name: String,
    /// ファイルサイズ（バイト数）。i64 なのは PostgreSQL の bigint に合わせるため。
    pub file_size: i64,
    /// MIME タイプ（例: "application/pdf", "image/png"）
    pub content_type: String,
    /// Azure Blob Storage 上のパス（例: "tickets/{ticket_id}/{uuid}_{file_name}"）
    /// このパスを使って Blob の取得・削除を行います。
    pub blob_path: String,
    /// AI による要約テキスト。まだ要約されていない場合は None。
    /// POST /api/attachments/{id}/summarize で生成されます。
    pub ai_summary: Option<String>,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// AiSummaryResponse — AI 要約結果のレスポンス型
// ---------------------------------------------------------------------------
// POST /api/attachments/{id}/summarize のレスポンス。
// 添付ファイルの ID と生成された要約テキストを返します。
#[derive(Debug, Serialize)]
pub struct AiSummaryResponse {
    /// 要約対象の添付ファイル ID
    pub id: Uuid,
    /// AI が生成した要約テキスト
    pub ai_summary: String,
}
