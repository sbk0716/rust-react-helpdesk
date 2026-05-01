-- =============================================================================
-- マイグレーション 003: category テーブルの作成
-- =============================================================================
--
-- 【このテーブルの目的】
--   チケットを分類するための「カテゴリ」を管理します。
--   例: 「ネットワーク」「ソフトウェア」「ハードウェア」など。
--
-- 【Rust モデルとの対応】
--   このテーブルは Rust の models/category.rs にある以下の構造体に対応:
--     - Category: 全カラムを含む（一覧・詳細レスポンス用）
--     - CategorySummary: id + name のみ（ダッシュボード用の軽量版）
--   sqlx::FromRow derive マクロにより、カラム名 = フィールド名で自動マッピングされる。
--
-- 【ticket テーブルとの関係】
--   ticket.category_id が category.id を外部キー参照する（マイグレーション 004 参照）。
--   ON DELETE SET NULL により、カテゴリを削除してもチケットは残る
--   （category_id が NULL になるだけ）。
-- =============================================================================

-- ---------------------------------------------------------------------------
-- category テーブル
-- ---------------------------------------------------------------------------
-- 各カラムの解説:
--
--   id UUID PRIMARY KEY DEFAULT gen_random_uuid()
--     - UUID: 128ビットの一意識別子。連番 ID と違い、分散環境でも衝突しにくい。
--     - gen_random_uuid(): PostgreSQL 組み込みの UUID v4 生成関数。
--     - Rust では uuid::Uuid 型に対応。Uuid::new_v4() で Rust 側でも生成可能。
--
--   name VARCHAR(100) NOT NULL UNIQUE
--     - VARCHAR(100): 最大100文字の可変長文字列。
--     - NOT NULL: NULL を許可しない（必須フィールド）。
--     - UNIQUE: 同じ名前のカテゴリは作成できない。
--       → handlers/categories.rs の create() で UNIQUE 制約違反をキャッチしている。
--
--   description TEXT
--     - TEXT: 長さ制限なしのテキスト型。
--     - NOT NULL が付いていない = NULL 許可（任意フィールド）。
--     - Rust では Option<String> にマッピングされる。
--
--   created_at TIMESTAMPTZ NOT NULL DEFAULT now()
--     - TIMESTAMPTZ: タイムゾーン付きタイムスタンプ。UTC で保存される。
--     - DEFAULT now(): INSERT 時に自動で現在時刻が設定される。
--     - Rust では chrono::DateTime<Utc> にマッピングされる。
--
--   updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
--     - INSERT 時は now() が設定され、UPDATE 時はトリガーで自動更新される。
CREATE TABLE IF NOT EXISTS helpdesk.category (
    id          UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(100) NOT NULL UNIQUE,
    description TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ---------------------------------------------------------------------------
-- インデックス
-- ---------------------------------------------------------------------------
-- name カラムにインデックスを作成。
-- UNIQUE 制約で暗黙的にインデックスが作られるが、明示的に作成することで
-- 検索パフォーマンスの意図を明確にしている。
-- IF NOT EXISTS で冪等性を確保。
CREATE INDEX IF NOT EXISTS idx_category_name ON helpdesk.category (name);

-- ---------------------------------------------------------------------------
-- updated_at 自動更新トリガー
-- ---------------------------------------------------------------------------
-- 【トリガーの仕組み】
--   BEFORE UPDATE: UPDATE 文が実行される「前」にトリガー関数が呼ばれる。
--   FOR EACH ROW: 更新される各行に対して関数を実行（行レベルトリガー）。
--   EXECUTE FUNCTION helpdesk.set_updated_at(): マイグレーション 002 で作成した関数を呼ぶ。
--
-- 【結果】
--   UPDATE helpdesk.category SET name = '新しい名前' WHERE id = '...'
--   を実行すると、updated_at も自動的に現在時刻に更新される。
--   アプリケーション側で updated_at を明示的にセットする必要がない。
--
-- 【冪等性の確保】
--   CREATE TRIGGER には IF NOT EXISTS がないため、
--   DO $$ ブロック内で pg_trigger テーブルを確認し、存在しない場合のみ作成する。
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'trigger_category_updated_at') THEN
        CREATE TRIGGER trigger_category_updated_at
            BEFORE UPDATE ON helpdesk.category
            FOR EACH ROW
            EXECUTE FUNCTION helpdesk.set_updated_at();
    END IF;
END $$;
