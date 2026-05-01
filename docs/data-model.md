# データモデル

## スキーマ設計

全テーブルは `helpdesk` スキーマに配置しています（PostgreSQL のデフォルト `public` スキーマではない）。これにより、同一データベースに他のアプリケーションが共存する場合でも名前空間が衝突しません。

SQL では `helpdesk.ticket` のように完全修飾名でテーブルを参照します。

## ER 図

4 つのテーブルとそのリレーションを以下に示します。`category` と `ticket` は 1:N、`ticket` と `comment`/`attachment` も 1:N の関係です。

```mermaid
erDiagram
    category ||--o{ ticket : "has"
    ticket ||--o{ comment : "has"
    ticket ||--o{ attachment : "has"
    comment ||--o{ attachment : "has"

    category {
        UUID id PK
        VARCHAR name UK
        TEXT description
        TIMESTAMPTZ created_at
        TIMESTAMPTZ updated_at
    }
    ticket {
        UUID id PK
        VARCHAR title
        TEXT description
        ticket_status status
        ticket_priority priority
        UUID category_id FK
        TIMESTAMPTZ created_at
        TIMESTAMPTZ updated_at
    }
    comment {
        UUID id PK
        UUID ticket_id FK
        TEXT body
        TIMESTAMPTZ created_at
    }
    attachment {
        UUID id PK
        UUID ticket_id FK
        UUID comment_id FK
        VARCHAR file_name
        BIGINT file_size
        VARCHAR content_type
        VARCHAR blob_path
        TEXT ai_summary
        TIMESTAMPTZ created_at
    }
```

## Enum 型

PostgreSQL のカスタム Enum 型で、ステータスと優先度の値を DB レベルで制約しています。

### `helpdesk.ticket_status`

| 値 | 意味 |
|---|---|
| `open` | 未対応 |
| `in_progress` | 対応中 |
| `resolved` | 解決済み |
| `closed` | クローズ |

### `helpdesk.ticket_priority`

| 値 | 意味 |
|---|---|
| `low` | 低 |
| `medium` | 中（デフォルト） |
| `high` | 高 |
| `critical` | 緊急 |

> Rust 側では Enum をそのまま扱わず、SQL で `status::text` のように `text` にキャストして `String` として受け取っています。詳しくは [モデルとデータベース](./backend/models-and-database.md) を参照してください。

## テーブル定義

### category

| カラム | 型 | 制約 | 説明 |
|---|---|---|---|
| id | UUID | PK, DEFAULT gen_random_uuid() | |
| name | VARCHAR(100) | NOT NULL, UNIQUE | カテゴリ名 |
| description | TEXT | | 説明 |
| created_at | TIMESTAMPTZ | DEFAULT now() | |
| updated_at | TIMESTAMPTZ | DEFAULT now() | トリガーで自動更新 |

### ticket

| カラム | 型 | 制約 | 説明 |
|---|---|---|---|
| id | UUID | PK, DEFAULT gen_random_uuid() | |
| title | VARCHAR(200) | NOT NULL | チケットタイトル |
| description | TEXT | | 詳細説明 |
| status | ticket_status | DEFAULT 'open' | |
| priority | ticket_priority | DEFAULT 'medium' | |
| category_id | UUID | FK → category(id) ON DELETE SET NULL | |
| created_at | TIMESTAMPTZ | DEFAULT now() | |
| updated_at | TIMESTAMPTZ | DEFAULT now() | トリガーで自動更新 |

インデックス: `status`, `priority`, `category_id`

### comment

| カラム | 型 | 制約 | 説明 |
|---|---|---|---|
| id | UUID | PK, DEFAULT gen_random_uuid() | |
| ticket_id | UUID | NOT NULL, FK → ticket(id) ON DELETE CASCADE | |
| body | TEXT | NOT NULL | コメント本文 |
| created_at | TIMESTAMPTZ | DEFAULT now() | |

インデックス: `ticket_id`

### attachment

| カラム | 型 | 制約 | 説明 |
|---|---|---|---|
| id | UUID | PK, DEFAULT gen_random_uuid() | |
| ticket_id | UUID | FK → ticket(id) ON DELETE CASCADE | |
| comment_id | UUID | FK → comment(id) ON DELETE CASCADE | |
| file_name | VARCHAR(255) | NOT NULL | 元のファイル名 |
| file_size | BIGINT | NOT NULL | バイト数 |
| content_type | VARCHAR(100) | NOT NULL | MIME タイプ |
| blob_path | VARCHAR(500) | NOT NULL | Blob Storage 上のパス |
| ai_summary | TEXT | | AI 要約結果 |
| created_at | TIMESTAMPTZ | DEFAULT now() | |

CHECK 制約: `ticket_id` と `comment_id` のどちらか一方は必ず NOT NULL（添付先が必ず存在する）

インデックス: `ticket_id`, `comment_id`

## リレーションと削除の挙動

テーブル間の FK 制約により、親レコード削除時の挙動が以下のように定義されています。

```mermaid
graph TD
    subgraph チケット削除
        T[ticket 削除]
    end
    T -->|"CASCADE"| C[comment 削除]
    T -->|"CASCADE"| A1[ticket の attachment 削除]
    C -->|"CASCADE"| A2[comment の attachment 削除]

    subgraph カテゴリ削除
        CAT[category 削除]
    end
    CAT -->|"SET NULL"| T2[ticket.category_id = NULL]
```

- **CASCADE**: チケットを削除すると、紐づくコメント・添付ファイルもすべて削除される
- **SET NULL**: カテゴリを削除すると、紐づくチケットの `category_id` が NULL になる（チケット自体は残る）

> 添付ファイルの DB レコードが CASCADE で削除されても、Blob Storage 上の実ファイルは自動削除されません。バックエンドのハンドラがチケット削除前に Blob を明示的に削除しています。詳しくは [ルーティングとハンドラ](./backend/routing-and-handlers.md) を参照してください。

## updated_at トリガー

`category` と `ticket` テーブルには、UPDATE 時に `updated_at` を自動更新するトリガーが設定されています。

`helpdesk.set_updated_at()` 関数が `BEFORE UPDATE` トリガーとして登録されており、`NEW.updated_at = now()` を実行します。これにより、アプリケーション側で `updated_at` を明示的にセットする必要がありません。

## マイグレーション

`backend/migrations/` 配下に 6 つのマイグレーションファイルがあり、sqlx の `migrate!()` マクロで起動時に自動実行されます。

| ファイル | 内容 |
|---|---|
| `000001_create_schema.sql` | `helpdesk` スキーマ作成 |
| `000002_create_enums.sql` | Enum 型・`set_updated_at` 関数 |
| `000003_create_category.sql` | category テーブル・トリガー |
| `000004_create_ticket.sql` | ticket テーブル・トリガー・インデックス |
| `000005_create_comment.sql` | comment テーブル・インデックス |
| `000006_create_attachment.sql` | attachment テーブル・CHECK 制約・インデックス |

### 冪等マイグレーション

全マイグレーションは `IF NOT EXISTS` や `DO $$ ... $$` ガードにより冪等に設計されています。これにより、マイグレーションが途中で失敗した場合でも、再実行で安全にリカバリできます。マイグレーション失敗時のリカバリには `scripts/db-manage.sh` を使用します（詳しくは [インフラストラクチャ](./infrastructure.md) 参照）。

| DDL 文 | 冪等化の方法 |
|---|---|
| `CREATE SCHEMA` | `IF NOT EXISTS` |
| `CREATE TYPE (ENUM)` | `DO $$ IF NOT EXISTS (SELECT FROM pg_type ...) $$` |
| `CREATE TABLE` | `IF NOT EXISTS` |
| `CREATE INDEX` | `IF NOT EXISTS` |
| `CREATE TRIGGER` | `DO $$ IF NOT EXISTS (SELECT FROM pg_trigger ...) $$` |
| `CREATE FUNCTION` | `CREATE OR REPLACE FUNCTION` |

## 次に読むドキュメント

- [モデルとデータベース](./backend/models-and-database.md) — Rust 側のモデル構造体とこれらのテーブルの対応
- [バックエンド](./backend/README.md) — バックエンド全体のモジュール構成
