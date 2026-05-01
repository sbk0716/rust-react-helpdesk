# データモデル（PostgreSQL）

## スキーマ

`public` スキーマは使用しない。専用の `helpdesk` スキーマを作成する。

## Enum 型

```sql
CREATE TYPE helpdesk.ticket_status AS ENUM (
    'open',          -- 未対応
    'in_progress',   -- 対応中
    'resolved',      -- 解決済み
    'closed'         -- クローズ
);

CREATE TYPE helpdesk.ticket_priority AS ENUM (
    'low',       -- 低
    'medium',    -- 中
    'high',      -- 高
    'critical'   -- 緊急
);
```

## テーブル定義

### category（カテゴリ）

| カラム | 型 | 制約 |
|--------|-----|------|
| id | UUID | PK, DEFAULT gen_random_uuid() |
| name | VARCHAR(100) | NOT NULL, UNIQUE |
| description | TEXT | NULLABLE |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() |

### ticket（チケット）

| カラム | 型 | 制約 |
|--------|-----|------|
| id | UUID | PK, DEFAULT gen_random_uuid() |
| title | VARCHAR(200) | NOT NULL |
| description | TEXT | NULLABLE |
| status | ticket_status | NOT NULL, DEFAULT 'open' |
| priority | ticket_priority | NOT NULL, DEFAULT 'medium' |
| category_id | UUID | NULLABLE, FK → category(id) ON DELETE SET NULL |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() |

### comment（コメント）

| カラム | 型 | 制約 |
|--------|-----|------|
| id | UUID | PK, DEFAULT gen_random_uuid() |
| ticket_id | UUID | NOT NULL, FK → ticket(id) ON DELETE CASCADE |
| body | TEXT | NOT NULL |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() |

### attachment（添付ファイル）

| カラム | 型 | 制約 |
|--------|-----|------|
| id | UUID | PK, DEFAULT gen_random_uuid() |
| ticket_id | UUID | NULLABLE, FK → ticket(id) ON DELETE CASCADE |
| comment_id | UUID | NULLABLE, FK → comment(id) ON DELETE CASCADE |
| file_name | VARCHAR(255) | NOT NULL |
| file_size | BIGINT | NOT NULL |
| content_type | VARCHAR(100) | NOT NULL |
| blob_path | VARCHAR(500) | NOT NULL |
| ai_summary | TEXT | NULLABLE |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() |

CHECK 制約: `ticket_id` と `comment_id` の少なくとも一方は NOT NULL であること。

```sql
CHECK (ticket_id IS NOT NULL OR comment_id IS NOT NULL)
```

## インデックス

```sql
-- ticket
CREATE INDEX idx_ticket_status ON helpdesk.ticket (status);
CREATE INDEX idx_ticket_priority ON helpdesk.ticket (priority);
CREATE INDEX idx_ticket_category_id ON helpdesk.ticket (category_id);

-- comment
CREATE INDEX idx_comment_ticket_id ON helpdesk.comment (ticket_id);

-- attachment
CREATE INDEX idx_attachment_ticket_id ON helpdesk.attachment (ticket_id);
CREATE INDEX idx_attachment_comment_id ON helpdesk.attachment (comment_id);
```

## updated_at トリガー

`category` と `ticket` テーブルに対して、UPDATE 時に `updated_at` を自動更新するトリガーを設定する。

```sql
CREATE OR REPLACE FUNCTION helpdesk.set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trigger_category_updated_at
    BEFORE UPDATE ON helpdesk.category
    FOR EACH ROW
    EXECUTE FUNCTION helpdesk.set_updated_at();

CREATE TRIGGER trigger_ticket_updated_at
    BEFORE UPDATE ON helpdesk.ticket
    FOR EACH ROW
    EXECUTE FUNCTION helpdesk.set_updated_at();
```

## マイグレーションファイル

sqlx のマイグレーション機能を使用する。`backend/migrations/` ディレクトリに以下の順序で配置する。

| ファイル名 | 内容 |
|-----------|------|
| `20260211000001_create_schema.sql` | スキーマ作成、search_path 設定 |
| `20260211000002_create_enums.sql` | ticket_status, ticket_priority の Enum 型作成 |
| `20260211000003_create_category.sql` | category テーブル + updated_at トリガー |
| `20260211000004_create_ticket.sql` | ticket テーブル + インデックス + updated_at トリガー |
| `20260211000005_create_comment.sql` | comment テーブル + インデックス |
| `20260211000006_create_attachment.sql` | attachment テーブル + CHECK 制約 + インデックス |

### マイグレーション 1: スキーマ作成

```sql
-- 20260211000001_create_schema.sql
CREATE SCHEMA IF NOT EXISTS helpdesk;
```

### マイグレーション 2: Enum 型

```sql
-- 20260211000002_create_enums.sql
CREATE TYPE helpdesk.ticket_status AS ENUM ('open', 'in_progress', 'resolved', 'closed');
CREATE TYPE helpdesk.ticket_priority AS ENUM ('low', 'medium', 'high', 'critical');

-- updated_at トリガー関数
CREATE OR REPLACE FUNCTION helpdesk.set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;
```

### マイグレーション 3: category テーブル

```sql
-- 20260211000003_create_category.sql
CREATE TABLE helpdesk.category (
    id          UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(100) NOT NULL UNIQUE,
    description TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TRIGGER trigger_category_updated_at
    BEFORE UPDATE ON helpdesk.category
    FOR EACH ROW
    EXECUTE FUNCTION helpdesk.set_updated_at();
```

### マイグレーション 4: ticket テーブル

```sql
-- 20260211000004_create_ticket.sql
CREATE TABLE helpdesk.ticket (
    id          UUID                    PRIMARY KEY DEFAULT gen_random_uuid(),
    title       VARCHAR(200)            NOT NULL,
    description TEXT,
    status      helpdesk.ticket_status   NOT NULL DEFAULT 'open',
    priority    helpdesk.ticket_priority NOT NULL DEFAULT 'medium',
    category_id UUID                    REFERENCES helpdesk.category(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ             NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ             NOT NULL DEFAULT now()
);

CREATE INDEX idx_ticket_status ON helpdesk.ticket (status);
CREATE INDEX idx_ticket_priority ON helpdesk.ticket (priority);
CREATE INDEX idx_ticket_category_id ON helpdesk.ticket (category_id);

CREATE TRIGGER trigger_ticket_updated_at
    BEFORE UPDATE ON helpdesk.ticket
    FOR EACH ROW
    EXECUTE FUNCTION helpdesk.set_updated_at();
```

### マイグレーション 5: comment テーブル

```sql
-- 20260211000005_create_comment.sql
CREATE TABLE helpdesk.comment (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    ticket_id  UUID        NOT NULL REFERENCES helpdesk.ticket(id) ON DELETE CASCADE,
    body       TEXT        NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_comment_ticket_id ON helpdesk.comment (ticket_id);
```

### マイグレーション 6: attachment テーブル

```sql
-- 20260211000006_create_attachment.sql
CREATE TABLE helpdesk.attachment (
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

CREATE INDEX idx_attachment_ticket_id ON helpdesk.attachment (ticket_id);
CREATE INDEX idx_attachment_comment_id ON helpdesk.attachment (comment_id);
```

## ER 図（テキスト表現）

```
category 1 ──<opt>── * ticket
ticket   1 ────────── * comment
ticket   1 ────────── * attachment
comment  1 ────────── * attachment
```

- category と ticket: 1対多（ticket.category_id は NULLABLE、削除時 SET NULL）
- ticket と comment: 1対多（CASCADE 削除）
- ticket と attachment: 1対多（CASCADE 削除）
- comment と attachment: 1対多（CASCADE 削除）
