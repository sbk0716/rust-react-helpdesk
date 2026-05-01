// =============================================================================
// handlers/comments.rs — コメント CRUD ハンドラ
// =============================================================================
//
// チケットに対するコメントの一覧・作成・削除を提供します。
//
// エンドポイント:
//   GET    /api/tickets/{ticket_id}/comments                  → list()   コメント一覧
//   POST   /api/tickets/{ticket_id}/comments                  → create() コメント作成
//   DELETE /api/tickets/{ticket_id}/comments/{comment_id}     → delete() コメント削除
//
// 設計ポイント:
//   - コメントは必ずチケットに紐づくため、URL パスにチケット ID を含む
//   - 一覧取得時は各コメントに添付ファイル一覧をネストして返す
//   - 削除時は関連する Azure Blob Storage のファイルも削除する
//
// → 詳しくは docs/backend/routing-and-handlers.md 参照
// =============================================================================

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::attachment::Attachment;
use crate::models::comment::{Comment, CommentWithAttachments, CreateCommentRequest};
use crate::SharedState;

// ---------------------------------------------------------------------------
// list — コメント一覧取得（添付ファイル付き）
// ---------------------------------------------------------------------------
// GET /api/tickets/{ticket_id}/comments
//
// Path(ticket_id): URL パスの {ticket_id} を Uuid として抽出。
// 戻り値: Vec<CommentWithAttachments> — 各コメントに添付ファイルの配列をネスト。
//
// DB クエリを 2 回実行して、Rust 側でコメントと添付ファイルを結合しています。
// SQL の JOIN でも実現できますが、ネスト構造の組み立てが複雑になるため、
// Rust 側でマッピングするパターンを採用しています。
pub async fn list(
    State(state): State<SharedState>,
    Path(ticket_id): Path<Uuid>,
) -> Result<Json<Vec<CommentWithAttachments>>, AppError> {
    // 1. チケットの存在確認
    // 存在しないチケットのコメントを取得しようとした場合は 404 を返す。
    // query_scalar で id カラムのみを取得（存在確認だけなので軽量）。
    let exists =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM helpdesk.ticket WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(&state.db)
            .await?;

    if exists.is_none() {
        return Err(AppError::NotFound("チケット".to_string()));
    }

    // 2. コメント一覧を取得
    // ORDER BY created_at ASC: 古い順（時系列順）で取得
    let comments = sqlx::query_as::<_, Comment>(
        "SELECT id, ticket_id, body, created_at FROM helpdesk.comment WHERE ticket_id = $1 ORDER BY created_at ASC",
    )
    .bind(ticket_id)
    .fetch_all(&state.db)
    .await?;

    // 3. このチケットのコメントに紐づく全添付ファイルを一括取得
    // サブクエリ IN でこのチケットのコメント ID 一覧を取得し、
    // それに紐づく全添付ファイルをまとめて取得します。
    // コメントごとに別クエリを投げる「N+1 問題」を回避しています。
    let attachments = sqlx::query_as::<_, Attachment>(
        r#"SELECT id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at
           FROM helpdesk.attachment
           WHERE comment_id IN (SELECT id FROM helpdesk.comment WHERE ticket_id = $1)
           ORDER BY created_at ASC"#,
    )
    .bind(ticket_id)
    .fetch_all(&state.db)
    .await?;

    // 4. Rust 側でコメントと添付ファイルを結合
    //
    // .into_iter(): Vec<Comment> のイテレータを作成。
    //   into_iter() は要素の所有権を移動させます（元の Vec は使えなくなる）。
    //   .iter() だと参照のイテレータになりますが、ここでは所有権が必要です。
    //
    // .map(|c| { ... }): 各コメントを CommentWithAttachments に変換するクロージャ。
    //   |c| はクロージャの引数パターン。c: Comment が渡されます。
    //
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「クロージャとイテレータ」参照
    let result: Vec<CommentWithAttachments> = comments
        .into_iter()
        .map(|c| {
            // このコメントに紐づく添付ファイルだけをフィルタリング
            // .iter(): attachments の参照イテレータ（元のベクタは保持）
            // .filter(): 条件に合う要素だけを残す
            // .cloned(): &Attachment → Attachment にコピー（Clone トレイトが必要）
            // .collect(): イテレータの結果を Vec<Attachment> に収集
            let comment_attachments: Vec<Attachment> = attachments
                .iter()
                .filter(|a| a.comment_id == Some(c.id))
                .cloned()
                .collect();
            CommentWithAttachments {
                id: c.id,
                ticket_id: c.ticket_id,
                body: c.body,
                created_at: c.created_at,
                attachments: comment_attachments,
            }
        })
        .collect();

    Ok(Json(result))
}

// ---------------------------------------------------------------------------
// create — コメント作成
// ---------------------------------------------------------------------------
// POST /api/tickets/{ticket_id}/comments
//
// 引数順序: State, Path, Json
// Json はボディを消費するので最後。Path はボディを消費しないので途中に配置可能。
// → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序ルール」参照
pub async fn create(
    State(state): State<SharedState>,
    Path(ticket_id): Path<Uuid>,
    Json(body): Json<CreateCommentRequest>,
) -> Result<(StatusCode, Json<CommentWithAttachments>), AppError> {
    // バリデーション: 本文が空でないことを確認
    if body.body.is_empty() {
        return Err(AppError::BadRequest("コメント本文は必須です".to_string()));
    }

    // チケットの存在確認（存在しないチケットへのコメント作成を防止）
    let exists =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM helpdesk.ticket WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(&state.db)
            .await?;

    if exists.is_none() {
        return Err(AppError::NotFound("チケット".to_string()));
    }

    // INSERT ... RETURNING でコメントを作成し、作成された行を直接取得
    let comment = sqlx::query_as::<_, Comment>(
        "INSERT INTO helpdesk.comment (ticket_id, body) VALUES ($1, $2) RETURNING id, ticket_id, body, created_at",
    )
    .bind(ticket_id)
    .bind(&body.body)
    .fetch_one(&state.db)
    .await?;

    // 作成直後なので添付ファイルは空。
    // vec![] は空の Vec を作成するマクロです。
    Ok((
        StatusCode::CREATED,
        Json(CommentWithAttachments {
            id: comment.id,
            ticket_id: comment.ticket_id,
            body: comment.body,
            created_at: comment.created_at,
            attachments: vec![],
        }),
    ))
}

// ---------------------------------------------------------------------------
// delete — コメント削除
// ---------------------------------------------------------------------------
// DELETE /api/tickets/{ticket_id}/comments/{comment_id}
//
// Path((ticket_id, comment_id)): Path<(Uuid, Uuid)>
// URL パスに複数のパラメータがある場合、タプル型 (Uuid, Uuid) で一度に取得できます。
// 分割束縛で直接 ticket_id と comment_id に展開しています。
pub async fn delete(
    State(state): State<SharedState>,
    Path((ticket_id, comment_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    // 1. 関連する添付ファイルの Blob パスを取得
    // コメント削除前に Blob Storage 上のファイルを削除する必要があります。
    // query_scalar::<_, String> で blob_path カラムのみを String として取得。
    let blob_paths = sqlx::query_scalar::<_, String>(
        "SELECT blob_path FROM helpdesk.attachment WHERE comment_id = $1",
    )
    .bind(comment_id)
    .fetch_all(&state.db)
    .await?;

    // 2. Blob Storage からファイルを削除
    // &blob_paths でベクタの参照を取得し、for ループでイテレート。
    // let _ = ... は戻り値を明示的に無視するパターン。
    // Blob 削除が失敗してもコメント削除は続行します（ファイルの残留は許容）。
    for blob_path in &blob_paths {
        let _ = state.blob_service.delete(blob_path).await;
    }

    // 3. DB からコメントを削除
    // WHERE に ticket_id も含めることで、別のチケットのコメントが誤って削除されるのを防止。
    let result = sqlx::query(
        "DELETE FROM helpdesk.comment WHERE id = $1 AND ticket_id = $2",
    )
    .bind(comment_id)
    .bind(ticket_id)
    .execute(&state.db)
    .await?;

    // 影響行数 0 = コメントが存在しなかった → 404
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("コメント".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}
