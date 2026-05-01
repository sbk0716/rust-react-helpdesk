// =============================================================================
// routes/attachments.rs — 添付ファイル関連のルーティング定義
// =============================================================================
//
// /api/attachments 配下のルートを定義します。
// main.rs で .nest("/api/attachments", routes::attachments::router()) としてマウント。
//
// 注意: アップロードのルートはここにはありません。
// アップロードはチケット/コメントのサブリソースとして routes/tickets.rs で定義されています:
//   POST /api/tickets/{ticket_id}/attachments
//   POST /api/tickets/{ticket_id}/comments/{comment_id}/attachments
//
// このルーターは添付ファイルの「操作」（ダウンロード・削除・AI要約）を担当:
//   GET    /api/attachments/{id}/download   → attachments::download
//   DELETE /api/attachments/{id}            → attachments::delete
//   POST   /api/attachments/{id}/summarize  → attachments::summarize
// =============================================================================

use axum::routing::{get, post};
use axum::Router;

use crate::handlers;
use crate::SharedState;

/// 添付ファイル操作のルーターを構築して返す。
pub fn router() -> Router<SharedState> {
    Router::new()
        // ダウンロード: バイナリデータをレスポンスとして返す
        .route("/{id}/download", get(handlers::attachments::download))
        // 削除: Blob Storage と DB の両方から削除
        // axum::routing::delete() は完全修飾パスで使用。
        // 上の use で get, post だけインポートしているため。
        .route("/{id}", axum::routing::delete(handlers::attachments::delete))
        // AI 要約: Azure Document Intelligence + OpenAI で要約を生成
        .route("/{id}/summarize", post(handlers::attachments::summarize))
}
