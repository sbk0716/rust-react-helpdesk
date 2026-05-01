# DB とモデルを設計したい — sqlx・型変換

**目的**: sqlx の FromRow・query_as マクロと、DB モデル ↔ API レスポンスの変換パターンを理解する

---

> 第 6 章でエラーレスポンスの変換を学びました。本章では、DB の行データと API レスポンスの間の型変換パターンを解説します。`backend/src/models/` 配下の構造体と、sqlx を使った DB アクセスが対象です。

## DB 行から JSON レスポンスへの変換

DB の行と API レスポンスでは構造が異なるため、複数の構造体を経由してデータを変換しています。以下の図はチケットの場合の変換フローです。

```mermaid
graph LR
    DB[(PostgreSQL の行)] -->|"sqlx::FromRow"| ROW[TicketWithCategoryRow]
    ROW -->|"From トレイト"| API[TicketWithCategory]
    API -->|"Serialize"| JSON[JSON レスポンス]
```

### なぜ 2 つの構造体が必要か

DB のクエリ結果と API レスポンスの形が異なるためです。

- **TicketWithCategoryRow**: DB の結果行をそのまま受ける。カテゴリ名は `category_name: Option<String>` というフラットなフィールド
- **TicketWithCategory**: API レスポンス用。カテゴリは `category: Option<CategoryRef>` というネストされたオブジェクト

`From<TicketWithCategoryRow> for TicketWithCategory` を実装し、`.into()` で変換しています。

```rust
// From トレイトを実装すると、.into() で型変換ができるようになる。
// 例: let ticket: TicketWithCategory = row.into();
impl From<TicketWithCategoryRow> for TicketWithCategory {
    fn from(row: TicketWithCategoryRow) -> Self {
        // (Option<Uuid>, Option<String>) のタプルでパターンマッチ。
        // 両方 Some の場合のみ CategoryRef を組み立て、それ以外は None。
        let category = match (row.category_id, row.category_name) {
            (Some(id), Some(name)) => Some(CategoryRef { id, name }),
            // _ は「それ以外のすべて」を意味するワイルドカードパターン
            _ => None,
        };
        // Self は impl の対象型（TicketWithCategory）の省略形
        Self {
            id: row.id,
            title: row.title,
            description: row.description,
            status: row.status,
            priority: row.priority,
            category_id: row.category_id,
            // フィールド名と変数名が同じなので `category: category` を省略
            category,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}
```

## PostgreSQL Enum の扱い

DB 上の `helpdesk.ticket_status` 等の Enum 型は、SQL で `::text` にキャストして `String` として受け取っています。

```sql
SELECT t.status::text, t.priority::text FROM helpdesk.ticket t
```

Rust 側の構造体では `String` 型のフィールドとして定義し、sqlx の Enum マッピングは使用していません。これにより DB の Enum 値追加時にバックエンドの再コンパイルが不要になります。

書き込み側（INSERT / UPDATE）では、逆に文字列を PostgreSQL の Enum 型にキャストして渡します。

```sql
-- INSERT: $3 に Rust から渡された文字列を Enum 型にキャスト
-- status は INSERT 時にはカラムリストに含めず、DB のデフォルト値（'open'）を使用
INSERT INTO helpdesk.ticket (title, description, priority, category_id)
VALUES ($1, $2, $3::helpdesk.ticket_priority, $4)

-- UPDATE: 各フィールドを対応する Enum 型にキャスト。
-- COALESCE は「第1引数が NULL でなければそれを使い、NULL なら第2引数（既存値）を維持」。
-- これにより、リクエストで送信されたフィールドだけが更新される。
UPDATE helpdesk.ticket SET
    status   = COALESCE($4::helpdesk.ticket_status, status),
    priority = COALESCE($5::helpdesk.ticket_priority, priority)
WHERE id = $1
```

つまり **読み取り側は `::text` で Enum → 文字列**、**書き込み側は `::helpdesk.ticket_*` で文字列 → Enum** という双方向変換を SQL 側で行っています。

## 主要な構造体パターン

### リクエスト構造体（Deserialize）

クライアントから受け取る JSON を表します。`Option<T>` のフィールドは JSON で省略可能です。

- `CreateTicketRequest` — `title` は必須、他はオプション
- `UpdateTicketRequest` — 全フィールドがオプション（部分更新）
- `ListTicketsParams` — クエリパラメータ（フィルタ・ページネーション）

### レスポンス構造体（Serialize）

API が返す JSON を表します。

- `TicketWithCategory` — チケット + ネストされたカテゴリ参照
- `TicketDetail` — チケット + コメント一覧 + 添付ファイル一覧
- `CommentWithAttachments` — コメント + 添付ファイル一覧

```rust
// API レスポンス用の構造体。Serialize を derive して JSON に変換可能にする。
// sqlx::FromRow は derive していない — DB の行とは構造が異なるため。
#[derive(Debug, Serialize)]
pub struct TicketWithCategory {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub priority: String,
    pub category_id: Option<Uuid>,
    // DB のフラットな category_name ではなく、
    // ネストされた CategoryRef オブジェクトとして返す。
    // JSON では { "category": { "id": "...", "name": "..." } } の形になる。
    pub category: Option<CategoryRef>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
```

### DB 行構造体（FromRow）

sqlx の `query_as` で DB の結果行を受ける構造体です。`#[derive(sqlx::FromRow)]` によりカラム名とフィールド名が自動マッピングされます。

```rust
// LEFT JOIN で ticket + category を結合したクエリ結果を受ける構造体。
// DB の行はフラット（ネストなし）なので、category_name を直接フィールドとして持つ。
#[derive(Debug, sqlx::FromRow)]
pub struct TicketWithCategoryRow {
    pub id: Uuid,
    pub title: String,
    // Option<String>: DB の NULL 許容カラムは Option で表現する。
    // NULL → None, 値あり → Some("テキスト")
    pub description: Option<String>,
    // DB では ENUM 型だが、SQL で ::text キャストして String で受け取る。
    pub status: String,
    pub priority: String,
    pub category_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // LEFT JOIN で取得したカテゴリ名。
    // SQL 側で `c.name AS category_name` とエイリアスを付け、
    // このフィールド名と一致させることで自動マッピングされる。
    pub category_name: Option<String>,
}
```

## PaginatedResponse\<T>

ページネーション付きのレスポンスを表すジェネリック構造体です（`backend/src/models/mod.rs`）。

`T: Serialize` というトレイト境界により、`Serialize` を実装した任意の型をデータとして持てます。チケット一覧で使用しています。

```rust
// ジェネリクス <T: Serialize> により、TicketWithCategory や Category など
// Serialize を実装した任意の型をデータとして持てる汎用構造体。
#[derive(Debug, Serialize)]
pub struct PaginatedResponse<T: Serialize> {
    // 現在のページに含まれるデータの配列。
    // Vec<T> は可変長配列（動的配列）。
    pub data: Vec<T>,
    // 全件数。PostgreSQL の COUNT() が bigint（= i64）を返すため i64。
    pub total: i64,
    // 現在のページ番号（1 始まり）
    pub page: i64,
    // 1ページあたりの件数
    pub per_page: i64,
    // 総ページ数（total / per_page の切り上げ）
    pub total_pages: i64,
}
```

## Option\<Option\<Uuid>> パターン

PATCH リクエストで「未送信」と「null を明示送信」を区別するための二重 Option パターンです。`UpdateTicketRequest` の `category_id` フィールドで使われています。

> 詳細な実装（`deserialize_optional_field` カスタムデシリアライザ）は第 4 章「JSON デシリアライズのエラー処理」を参照してください。

JSON のフィールド状態と Rust の値の対応は以下の通りです。

| JSON | Rust | 意味 |
|---|---|---|
| フィールドなし | `None` | 変更しない |
| `"category_id": null` | `Some(None)` | NULL にセット |
| `"category_id": "uuid..."` | `Some(Some(uuid))` | 新しい値にセット |

ハンドラーでは `.is_some()` と `.flatten()` を組み合わせて SQL に渡しています。

```sql
-- $6: category_id が送信されたか（bool）
-- $7: 新しい category_id（null 可）
category_id = CASE WHEN $6 THEN $7 ELSE category_id END
```

## sqlx の主要パターン

### query_as — 型付きクエリ

```rust
sqlx::query_as::<_, TicketWithCategoryRow>("SELECT ...")
    .bind(id)
    .fetch_optional(&state.db)  // Option<TicketWithCategoryRow>
    .await?;
```

`fetch` 系メソッドの使い分けは以下の通りです。

| メソッド | 戻り値 | 用途 |
|---|---|---|
| `.fetch_one()` | `T` | 1 行取得（0 行ならエラー） |
| `.fetch_optional()` | `Option<T>` | 0〜1 行取得 |
| `.fetch_all()` | `Vec<T>` | 全行取得 |
| `.execute()` | `QueryResult` | INSERT/UPDATE/DELETE |

### query_scalar — 単一値

```rust
sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM ...")
    .fetch_one(&state.db)
    .await?;
```

COUNT や EXISTS のような単一値を取得する場合に使います。

### bind — パラメータバインド

`.bind()` を SQL 内の `$1`, `$2`, ... に順番に対応させます。バインド順は `.bind()` の呼び出し順です。

---

## Evidence（参考公式ドキュメント）

> **sqlx::FromRow** — "A trait for types that can be constructed from a database row."
> https://docs.rs/sqlx/latest/sqlx/trait.FromRow.html

> **sqlx::query_as** — "Execute a single SQL query, mapping each row to a Rust type using FromRow."
> https://docs.rs/sqlx/latest/sqlx/fn.query_as.html

> **serde::Serialize / Deserialize** — "Derive macros for serializing and deserializing Rust data structures."
> https://serde.rs/derive.html
