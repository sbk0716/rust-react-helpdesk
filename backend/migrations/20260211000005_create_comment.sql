-- =============================================================================
-- マイグレーション 005: comment テーブルの作成
-- =============================================================================
--
-- 【このテーブルの目的】
--   チケットに対するコメント（やり取り）を管理します。
--   1つのチケットに複数のコメントが紐づく（1:N の関係）。
--
-- 【Rust モデルとの対応】
--   このテーブルは models/comment.rs の以下の構造体に対応:
--     - Comment: DB の行データ（sqlx::FromRow で自動マッピング）
--     - CommentWithAttachments: Comment + Vec<Attachment>（API レスポンス用）
--   → 詳しくは models/comment.rs のコメント参照
--
-- 【他テーブルとの関係】
--   comment → ticket（N:1）: 各コメントは1つのチケットに紐づく（必須）
--   comment ← attachment（1:N）: 1つのコメントに複数の添付ファイル
-- =============================================================================

-- ---------------------------------------------------------------------------
-- comment テーブル
-- ---------------------------------------------------------------------------
-- 各カラムの解説:
--
--   id UUID PRIMARY KEY DEFAULT gen_random_uuid()
--     - 主キー。UUID v4 で自動生成。
--
--   ticket_id UUID NOT NULL REFERENCES helpdesk.ticket(id) ON DELETE CASCADE
--     - 【NOT NULL の意味】
--       コメントは必ずチケットに紐づく（独立したコメントは存在しない）。
--
--     - 【ON DELETE CASCADE の解説】
--       参照先のチケットが削除された場合、このコメントも自動的に削除される。
--       これは「チケットが消えたらコメントも不要」という業務要件を反映。
--       → ticket の ON DELETE SET NULL（カテゴリ削除時）との違いに注目:
--         カテゴリ削除: チケットは残る（SET NULL）
--         チケット削除: コメントは消える（CASCADE）
--
--     - 【Rust コードとの関連】
--       handlers/tickets.rs の delete() では、CASCADE により DB 側で
--       コメントが自動削除されるため、明示的な DELETE 文は不要。
--       ただし、添付ファイルの Blob Storage 上のデータは CASCADE では消えないため、
--       Rust 側で明示的に Blob を削除している。
--
--   body TEXT NOT NULL
--     - コメントの本文。必須。長さ制限なし。
--
--   created_at TIMESTAMPTZ NOT NULL DEFAULT now()
--     - 作成日時。
--     - 【updated_at がない理由】
--       コメントは一度投稿したら編集しない仕様のため、updated_at は不要。
--       （必要になった場合は ALTER TABLE で追加可能）
CREATE TABLE IF NOT EXISTS helpdesk.comment (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    ticket_id  UUID        NOT NULL REFERENCES helpdesk.ticket(id) ON DELETE CASCADE,
    body       TEXT        NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ---------------------------------------------------------------------------
-- インデックス
-- ---------------------------------------------------------------------------
-- ticket_id にインデックスを作成。
-- 「特定のチケットのコメント一覧を取得」するクエリ
-- （WHERE ticket_id = $1 ORDER BY created_at ASC）を高速化する。
-- → handlers/comments.rs の list() や handlers/tickets.rs の fetch_ticket_detail() で使用
CREATE INDEX IF NOT EXISTS idx_comment_ticket_id ON helpdesk.comment (ticket_id);
