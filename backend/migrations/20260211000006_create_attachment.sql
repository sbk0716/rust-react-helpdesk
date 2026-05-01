-- =============================================================================
-- マイグレーション 006: attachment テーブルの作成
-- =============================================================================
--
-- 【このテーブルの目的】
--   チケットまたはコメントに添付されたファイルのメタ情報を管理します。
--   ファイルの実体は Azure Blob Storage に保存され、
--   DB にはファイル名・サイズ・Blob のパス等のメタデータのみを保持します。
--
-- 【Rust モデルとの対応】
--   このテーブルは models/attachment.rs の以下の構造体に対応:
--     - Attachment: DB の行データ（sqlx::FromRow で自動マッピング）
--     - AiSummaryResponse: AI 要約結果のレスポンス（id + ai_summary のみ）
--   → 詳しくは models/attachment.rs のコメント参照
--
-- 【他テーブルとの関係】
--   attachment → ticket（N:1）:  チケットに直接添付
--   attachment → comment（N:1）: コメントに添付
--   ※ ticket_id と comment_id は排他的（CHECK 制約で最低1つは NOT NULL を保証）
--
-- 【Blob Storage との連携】
--   blob_path カラムに Blob Storage 上のパスを保存。
--   形式: "{ticket_id}/{uuid}__{file_name}"
--   → 詳しくは services/blob_storage.rs の upload() コメント参照
-- =============================================================================

-- ---------------------------------------------------------------------------
-- attachment テーブル
-- ---------------------------------------------------------------------------
-- 各カラムの解説:
--
--   id UUID PRIMARY KEY DEFAULT gen_random_uuid()
--     - 主キー。UUID v4 で自動生成。
--
--   ticket_id UUID REFERENCES helpdesk.ticket(id) ON DELETE CASCADE
--     - チケットに直接添付された場合に設定される。
--     - NOT NULL が付いていない = NULL 許可。
--       コメントに添付された場合は NULL になりうる
--       （ただし CHECK 制約で ticket_id と comment_id の少なくとも一方は NOT NULL）。
--     - ON DELETE CASCADE: チケットが削除されたら添付ファイルのレコードも削除。
--       ※ Blob Storage 上の実体は CASCADE では消えない。
--         handlers/tickets.rs の delete() で明示的に Blob を削除している。
--
--   comment_id UUID REFERENCES helpdesk.comment(id) ON DELETE CASCADE
--     - コメントに添付された場合に設定される。
--     - ON DELETE CASCADE: コメントが削除されたら添付ファイルのレコードも削除。
--       → comment は ticket の CASCADE で消えるので、
--         ticket 削除 → comment 削除 → attachment 削除 と連鎖する。
--
--   file_name VARCHAR(255) NOT NULL
--     - アップロードされたファイルの元の名前（例: "document.pdf"）。
--     - ダウンロード時の Content-Disposition ヘッダーで使用。
--     - → handlers/attachments.rs の download() 参照
--
--   file_size BIGINT NOT NULL
--     - ファイルサイズ（バイト単位）。
--     - BIGINT（8バイト整数）を使用する理由: INT（4バイト）の最大値は約2GBだが、
--       大きなファイルに対応するため BIGINT（最大約9.2EB）を使用。
--     - Rust では i64 にマッピングされる。
--
--   content_type VARCHAR(100) NOT NULL
--     - ファイルの MIME タイプ（例: "image/png", "application/pdf"）。
--     - ダウンロード時の Content-Type ヘッダーで使用。
--     - → handlers/attachments.rs の download() 参照
--
--   blob_path VARCHAR(500) NOT NULL
--     - Azure Blob Storage 上のファイルパス。
--     - 形式: "{ticket_id}/{uuid}__{file_name}"
--     - このパスを使って Blob Storage からファイルをダウンロード・削除する。
--     - → services/blob_storage.rs の upload() / download() / delete() 参照
--
--   ai_summary TEXT
--     - AI による要約テキスト。初期値は NULL（要約未実行）。
--     - POST /api/attachments/{id}/summarize で生成・保存される。
--     - → handlers/attachments.rs の summarize() 参照
--     - → services/ai_summarization.rs 参照
--
--   created_at TIMESTAMPTZ NOT NULL DEFAULT now()
--     - アップロード日時。
--
--   CONSTRAINT chk_attachment_parent CHECK (ticket_id IS NOT NULL OR comment_id IS NOT NULL)
--     - 【CHECK 制約の解説】
--       ticket_id と comment_id の少なくとも一方が NOT NULL であることを保証する。
--       つまり「どこにも紐づかない孤立した添付ファイル」の作成を防止する。
--       - ticket_id だけ設定 → チケットへの直接添付 ✅
--       - comment_id だけ設定 → コメントへの添付 ✅
--       - 両方設定 → チケット + コメント両方に紐づく ✅
--       - 両方 NULL → エラー ❌
CREATE TABLE IF NOT EXISTS helpdesk.attachment (
    id           UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    ticket_id    UUID         REFERENCES helpdesk.ticket(id) ON DELETE CASCADE,
    comment_id   UUID         REFERENCES helpdesk.comment(id) ON DELETE CASCADE,
    file_name    VARCHAR(255) NOT NULL,
    file_size    BIGINT       NOT NULL,
    content_type VARCHAR(100) NOT NULL,
    blob_path    VARCHAR(500) NOT NULL,
    ai_summary   TEXT,
    created_at   TIMESTAMPTZ  NOT NULL DEFAULT now(),
    CONSTRAINT chk_attachment_parent CHECK (ticket_id IS NOT NULL OR comment_id IS NOT NULL)
);

-- ---------------------------------------------------------------------------
-- インデックス
-- ---------------------------------------------------------------------------
-- ticket_id インデックス:
--   「特定のチケットの添付ファイル一覧」取得を高速化。
--   → handlers/tickets.rs の fetch_ticket_detail() や delete() で使用
--
-- comment_id インデックス:
--   「特定のコメントの添付ファイル一覧」取得を高速化。
--   → handlers/comments.rs の list() で使用
CREATE INDEX IF NOT EXISTS idx_attachment_ticket_id ON helpdesk.attachment (ticket_id);
CREATE INDEX IF NOT EXISTS idx_attachment_comment_id ON helpdesk.attachment (comment_id);
