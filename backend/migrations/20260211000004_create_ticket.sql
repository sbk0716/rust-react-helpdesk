-- =============================================================================
-- マイグレーション 004: ticket テーブルの作成
-- =============================================================================
--
-- 【このテーブルの目的】
--   ヘルプデスクシステムの中心となる「チケット」を管理します。
--   ユーザーからの問い合わせ・リクエストを1件1件チケットとして記録します。
--
-- 【Rust モデルとの対応】
--   このテーブルは models/ticket.rs の以下の構造体に対応:
--     - TicketWithCategoryRow: DB の生データ（sqlx::FromRow で自動マッピング）
--     - TicketWithCategory: API レスポンス用（From<Row> で変換）
--     - TicketDetail: コメント・添付ファイルを含む詳細レスポンス
--   → 詳しくは models/ticket.rs のコメント参照
--
-- 【他テーブルとの関係】
--   ticket ← comment（1:N）: 1つのチケットに複数のコメント
--   ticket ← attachment（1:N）: 1つのチケットに複数の添付ファイル
--   ticket → category（N:1）: 各チケットは1つのカテゴリに分類（任意）
-- =============================================================================

-- ---------------------------------------------------------------------------
-- ticket テーブル
-- ---------------------------------------------------------------------------
-- 各カラムの解説:
--
--   id UUID PRIMARY KEY DEFAULT gen_random_uuid()
--     - 主キー。UUID v4 で自動生成。
--
--   title VARCHAR(200) NOT NULL
--     - チケットのタイトル。必須。最大200文字。
--
--   description TEXT
--     - チケットの詳細説明。任意（NULL 許可）。
--     - Rust では Option<String> にマッピング。
--
--   status helpdesk.ticket_status NOT NULL DEFAULT 'open'
--     - ENUM 型（マイグレーション 002 で定義）。
--     - 新規作成時は自動的に 'open' に設定される。
--     - Rust コード内では ::text キャストで文字列として扱う。
--       例: SELECT status::text FROM helpdesk.ticket
--       → handlers/tickets.rs の list() / get() 参照
--
--   priority helpdesk.ticket_priority NOT NULL DEFAULT 'medium'
--     - 優先度 ENUM。デフォルトは 'medium'。
--     - status と同様に ::text キャストで扱う。
--
--   category_id UUID REFERENCES helpdesk.category(id) ON DELETE SET NULL
--     - 【外部キー制約の解説】
--       REFERENCES: category テーブルの id カラムを参照する外部キー。
--       category テーブルに存在しない UUID を設定しようとするとエラーになる。
--
--     - 【ON DELETE SET NULL の解説】
--       参照先の category レコードが削除された場合の動作を定義:
--         ON DELETE SET NULL:  category_id を NULL にする（チケットは残る）
--         ON DELETE CASCADE:   チケットも一緒に削除される（ここでは不採用）
--         ON DELETE RESTRICT:  category の削除を禁止する（ここでは不採用）
--       → 「カテゴリを消してもチケットは消えない」という業務要件を反映。
--
--     - NOT NULL が付いていない = カテゴリ未分類のチケットも許可。
--     - Rust では Option<Uuid> にマッピング。
--
--   created_at / updated_at
--     - category テーブルと同じパターン。
--     - updated_at はトリガーで自動更新される。
CREATE TABLE IF NOT EXISTS helpdesk.ticket (
    id          UUID                    PRIMARY KEY DEFAULT gen_random_uuid(),
    title       VARCHAR(200)            NOT NULL,
    description TEXT,
    status      helpdesk.ticket_status   NOT NULL DEFAULT 'open',
    priority    helpdesk.ticket_priority NOT NULL DEFAULT 'medium',
    category_id UUID                    REFERENCES helpdesk.category(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ             NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ             NOT NULL DEFAULT now()
);

-- ---------------------------------------------------------------------------
-- インデックス
-- ---------------------------------------------------------------------------
-- 【インデックスの目的】
--   SELECT クエリの WHERE 句や ORDER BY で頻繁に使われるカラムにインデックスを作成。
--   インデックスなしでは全行スキャン（Sequential Scan）が必要だが、
--   インデックスがあれば B-Tree 検索で高速にアクセスできる。
--
--   idx_ticket_status:      WHERE status = 'open' 等のフィルタリングを高速化
--   idx_ticket_priority:    WHERE priority = 'high' 等のフィルタリングを高速化
--   idx_ticket_category_id: WHERE category_id = '...' や JOIN の結合を高速化
--
-- → handlers/tickets.rs の list() で status / priority / category_id のフィルタが使用される
CREATE INDEX IF NOT EXISTS idx_ticket_status ON helpdesk.ticket (status);
CREATE INDEX IF NOT EXISTS idx_ticket_priority ON helpdesk.ticket (priority);
CREATE INDEX IF NOT EXISTS idx_ticket_category_id ON helpdesk.ticket (category_id);

-- ---------------------------------------------------------------------------
-- updated_at 自動更新トリガー
-- ---------------------------------------------------------------------------
-- category テーブルと同じパターン。
-- UPDATE 時に updated_at を自動的に現在時刻に更新する。
-- → マイグレーション 003 のトリガーコメント参照
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'trigger_ticket_updated_at') THEN
        CREATE TRIGGER trigger_ticket_updated_at
            BEFORE UPDATE ON helpdesk.ticket
            FOR EACH ROW
            EXECUTE FUNCTION helpdesk.set_updated_at();
    END IF;
END $$;
