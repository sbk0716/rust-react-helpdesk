-- =============================================================================
-- マイグレーション 002: ENUM 型とトリガー関数の作成
-- =============================================================================
--
-- 【このマイグレーションの目的】
--   1. ticket_status ENUM — チケットの状態を定義
--   2. ticket_priority ENUM — チケットの優先度を定義
--   3. set_updated_at() トリガー関数 — updated_at の自動更新
--
-- 【PostgreSQL の ENUM 型とは】
--   特定の値のみを許可する型。アプリケーション側のバリデーションに加えて、
--   DB レベルでもデータの整合性を保証します。
--   例: status カラムに 'invalid' のような不正な値を INSERT しようとするとエラーになる。
--
-- 【Rust コードとの関連】
--   ENUM 値は Rust では文字列（&str / String）として扱います。
--   SQLクエリで ::helpdesk.ticket_status のようにキャストして使用します。
--   → 参照: handlers/tickets.rs の create() / update() 内の SQL
--
-- 【冪等性（何度実行しても同じ結果になること）】
--   CREATE TYPE には IF NOT EXISTS がサポートされていないため、
--   DO $$ ... END $$ ブロックで存在チェックを行い、存在しない場合のみ CREATE します。
--   関数は CREATE OR REPLACE で冪等性を確保しています。
-- =============================================================================

-- ---------------------------------------------------------------------------
-- ticket_status ENUM — チケットの状態
-- ---------------------------------------------------------------------------
-- 4つの状態を定義:
--   'open'        — 新規（未対応）
--   'in_progress' — 対応中
--   'resolved'    — 解決済み
--   'closed'      — クローズ（完了）
--
-- 【DO $$ ... END $$ ブロックの解説】
--   PostgreSQL の無名ブロック（PL/pgSQL）。
--   IF NOT EXISTS で ENUM 型の存在をチェックし、存在しない場合のみ作成する。
--   pg_type テーブルと pg_namespace テーブルを JOIN して、
--   helpdesk スキーマ内の ticket_status 型を検索している。
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_type t JOIN pg_namespace n ON t.typnamespace = n.oid WHERE t.typname = 'ticket_status' AND n.nspname = 'helpdesk') THEN
        CREATE TYPE helpdesk.ticket_status AS ENUM ('open', 'in_progress', 'resolved', 'closed');
    END IF;
END $$;

-- ---------------------------------------------------------------------------
-- ticket_priority ENUM — チケットの優先度
-- ---------------------------------------------------------------------------
-- 4段階の優先度を定義:
--   'low'      — 低
--   'medium'   — 中（デフォルト値。ticket テーブルの DEFAULT で指定）
--   'high'     — 高
--   'critical' — 緊急
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_type t JOIN pg_namespace n ON t.typnamespace = n.oid WHERE t.typname = 'ticket_priority' AND n.nspname = 'helpdesk') THEN
        CREATE TYPE helpdesk.ticket_priority AS ENUM ('low', 'medium', 'high', 'critical');
    END IF;
END $$;

-- ---------------------------------------------------------------------------
-- set_updated_at() — updated_at 自動更新トリガー関数
-- ---------------------------------------------------------------------------
-- 【この関数の目的】
--   テーブルの行が UPDATE されるたびに、updated_at カラムを現在時刻に自動更新する。
--   アプリケーション側で毎回 SET updated_at = now() を書く必要がなくなる。
--
-- 【仕組み】
--   RETURNS TRIGGER: この関数がトリガーから呼ばれることを宣言。
--   NEW: UPDATE 後の行データを表す特殊変数。
--   NEW.updated_at = now(): 更新後の updated_at を現在時刻に上書き。
--   RETURN NEW: 変更後の行を返す（BEFORE トリガーでは必須）。
--
-- 【CREATE OR REPLACE の解説】
--   関数が存在しない場合は作成し、存在する場合は定義を上書きする。
--   これにより冪等性が確保される（何度実行してもエラーにならない）。
--
-- 【PL/pgSQL とは】
--   PostgreSQL の手続き型言語。関数やトリガー内で IF/LOOP 等のロジックを書ける。
--   $$ は関数本体の区切り文字（ドルクォート）。
--
-- → この関数は category テーブルと ticket テーブルのトリガーから使用される
--   （マイグレーション 003, 004 参照）
CREATE OR REPLACE FUNCTION helpdesk.set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;
