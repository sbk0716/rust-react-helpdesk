# Rust / Axum 実践チートシート

Rust / Axum で API を開発するときに「この書き方、何をしているの？」と思ったら引いてください。プロジェクトの実コードを使って解説しています。

> **Rust の基礎概念**（所有権、トレイト、Arc 等）は [Rust パターン集（初心者向け）](./rust-patterns-for-beginners.md) を参照してください。
> **Axum 固有のパターン**（State, Extractor, エラーハンドリング等）は [Axum 実践パターンガイド](./axum-patterns-guide.md) を参照してください。

---

## 目次

### Part I — Rust 言語の変換パターン

1. [Iterator パターン — なぜ Vec に .map() がないのか](#1-iterator-パターン)
2. [iter() vs into_iter()](#2-iter-vs-into_iter)
3. [Option 変換チートシート](#3-option-変換チートシート)
4. [Result 変換チートシート](#4-result-変換チートシート)
5. [文字列変換チートシート](#5-文字列変換チートシート)

### Part II — Axum API 開発パターン

6. [serde 属性チートシート](#6-serde-属性チートシート)
7. [sqlx クエリパターン集](#7-sqlx-クエリパターン集)
8. [HTTP レスポンス構築パターン](#8-http-レスポンス構築パターン)
9. [reqwest HTTP クライアントパターン](#9-reqwest-http-クライアントパターン)
10. [環境変数・設定・ログ](#10-環境変数設定ログ)
11. [chrono・UUID パターン](#11-chronouuid-パターン)

### その他

- [知っておくと便利な小技](#知っておくと便利な小技)
- [逆引き索引](#逆引き索引)

---

# Part I — Rust 言語の変換パターン

---

## 1. Iterator パターン

JavaScript や Python では配列に直接 `.map()` が使えますが、Rust の `Vec<T>` には `.map()` がありません。**Iterator** を経由して変換します。

```
Vec<T>  ──→  Iterator  ──→  変換チェーン  ──→  Vec<U>
        .into_iter()     .map().filter()     .collect()
```

### 他の言語との比較

```javascript
// JavaScript — 配列に直接 .map() がある
const result = comments.map(c => transform(c));
```

```rust
// Rust — Iterator 経由で変換する
// 例: comments = vec![
//   Comment { id: 1, body: "PCが起動しない".to_string() },
//   Comment { id: 2, body: "再起動で解決しました".to_string() },
// ]
let result: Vec<_> = comments // Vec<Comment> — 元のコレクション
    .into_iter()              // → Iterator<Item = Comment> — 所有権を渡してイテレータに変換
    .map(|c| transform(c))    // → Iterator<Item = TransformedComment> — 各要素を変換（まだ実行されない）
    .collect();               // → Vec<TransformedComment> — ここで全ステップが一気に実行される
// result = [TransformedComment { ... }, TransformedComment { ... }]
```

### 遅延評価（Lazy Evaluation）

`.map()` や `.filter()` を呼んだ時点では何も実行されず、`.collect()` で初めて処理が走ります。中間コレクションが作られないためメモリ効率が良い設計です。

```rust
// 例: items = vec![3, 7, 2, 10, 5]
let result: Vec<_> = items
    .iter()               // まだ何もしない（items の各要素への参照を準備するだけ）
    .filter(|x| **x > 5) // まだ何もしない（7, 10 だけ通す条件を登録するだけ）
    //         ^^^ iter() が &i32 を返し、filter がさらに参照を追加するので x: &&i32
    //             **x で二重参照を外して i32 同士で比較する
    .map(|x| x * 2)      // まだ何もしない（通った要素を 2 倍にする変換を登録するだけ）
    .collect();           // ← ここで全ステップが一気に実行
// result = [14, 20]（3,2,5 は filter で除外、7→14, 10→20 に変換）
```

### プロジェクト例

```rust
// handlers/tickets.rs — DB の行を API レスポンス型に一括変換
// 例: rows = [
//   TicketWithCategoryRow { id: Uuid("550e..."), title: "PC不具合", status: "open", category_name: Some("IT") },
//   TicketWithCategoryRow { id: Uuid("661f..."), title: "備品申請", status: "closed", category_name: None },
// ]
let tickets: Vec<TicketWithCategory> = rows // rows: Vec<TicketWithCategoryRow>（DB から取得した生データ）
    .into_iter()         // → Iterator<Item = TicketWithCategoryRow>（rows は以後使えなくなる）
    .map(Into::into)     // → Iterator<Item = TicketWithCategory>
                         //    Into::into は |row| row.into() の省略形。
                         //    From<TicketWithCategoryRow> for TicketWithCategory の実装を呼び出す
    .collect();          // → Vec<TicketWithCategory>（API レスポンス用の型に変換完了）
// tickets = [
//   TicketWithCategory { id: Uuid("550e..."), title: "PC不具合", status: "open", category_name: Some("IT") },
//   TicketWithCategory { id: Uuid("661f..."), title: "備品申請", status: "closed", category_name: None },
// ]

// handlers/dashboard.rs — DB の行をレスポンス構造体に変換
// 例: category_rows = [
//   CategoryCountRow { category_name: Some("IT"), count: 15 },
//   CategoryCountRow { category_name: None, count: 3 },
// ]
let categories: Vec<CategoryCount> = category_rows // category_rows: Vec<CategoryCountRow>
    .into_iter()         // → Iterator<Item = CategoryCountRow>
    .map(|r| {           // r: CategoryCountRow（各行の所有権を受け取る）
        CategoryCount {
            // r.category_name: Option<String> — DB で NULL なら None
            // unwrap_or_else: None の場合に "未分類" をデフォルト値として使う
            category_name: r.category_name.unwrap_or_else(|| "未分類".to_string()),
            count: r.count, // i64 は Copy なのでそのまま代入
        }
    })
    .collect();          // → Vec<CategoryCount>（レスポンス用の構造体の配列）
// categories = [
//   CategoryCount { category_name: "IT", count: 15 },
//   CategoryCount { category_name: "未分類", count: 3 },  ← None が "未分類" に変換された
// ]
```

---

## 2. iter() vs into_iter()

**元のコレクションを後で使うかどうか**で決まります。

```
元のコレクションをこの後も使う？
  ├── YES → .iter()     （参照を借りるだけ。元のデータはそのまま）
  └── NO  → .into_iter()（所有権を渡す。元の変数は使えなくなる）
```

### 比較表

| メソッド       | 要素の型             | 元のコレクション     | 使う場面             |
| -------------- | -------------------- | -------------------- | -------------------- |
| `.iter()`      | `&T`（参照）         | **残る**             | 後で再利用する       |
| `.into_iter()` | `T`（所有権）        | **消える**           | もう使わない         |
| `.iter_mut()`  | `&mut T`（可変参照） | **残る（変更可能）** | 要素を直接書き換える |

### プロジェクト例

```rust
// handlers/tickets.rs — iter() を使うケース
// all_attachments を後でコメントの添付ファイル振り分けにも使うため iter()
// 例: all_attachments = [
//   Attachment { id: Uuid("aaa..."), ticket_id: Some(Uuid("t1")), comment_id: None, file_name: "report.pdf" },
//   Attachment { id: Uuid("bbb..."), ticket_id: Some(Uuid("t1")), comment_id: Some(Uuid("c1")), file_name: "screenshot.png" },
//   Attachment { id: Uuid("ccc..."), ticket_id: Some(Uuid("t1")), comment_id: None, file_name: "log.txt" },
// ]
let ticket_attachments: Vec<Attachment> = all_attachments // all_attachments: Vec<Attachment>
    .iter()           // → Iterator<Item = &Attachment>（参照を借りるだけ。all_attachments は残る）
    .filter(|a| {     // a: &&Attachment（iter() の参照をさらに参照するため二重参照）
        a.ticket_id == Some(id)  // チケット直属の添付ファイルか？
        && a.comment_id.is_none() // コメントに紐づいていないか？
    })
    .cloned()         // → Iterator<Item = Attachment>（&Attachment → Attachment にディープコピー）
    .collect();       // → Vec<Attachment>
// ticket_attachments = [
//   Attachment { id: Uuid("aaa..."), file_name: "report.pdf" },   ← comment_id: None のもの
//   Attachment { id: Uuid("ccc..."), file_name: "log.txt" },      ← comment_id: None のもの
// ]

// ↓ iter() を使ったので all_attachments はまだ使える！
let comment_attachments: Vec<Attachment> = all_attachments
    .iter()           // 2回目でも使える（所有権は移動していない）
    .filter(|a| a.comment_id == Some(c.id)) // コメントに紐づく添付ファイルだけ抽出
    .cloned()         // 同様にクローンして所有権を持つ Attachment を作る
    .collect();       // → Vec<Attachment>
```

```rust
// handlers/comments.rs — into_iter() を使うケース
// comments はこの後使わないので into_iter() で所有権を渡して効率化
// 例: comments = [
//   Comment { id: Uuid("c1"), body: "再起動を試してください".to_string(), ... },
//   Comment { id: Uuid("c2"), body: "解決しました！".to_string(), ... },
// ]
let comments_with_attachments: Vec<CommentWithAttachments> = comments // comments: Vec<Comment>
    .into_iter()      // → Iterator<Item = Comment>（comments の所有権がイテレータに移動）
    .map(|c| {        // c: Comment（所有権を持っている）
        CommentWithAttachments {
            id: c.id,      // Uuid は Copy トレイト実装済みなのでコピー
            body: c.body,  // String の所有権をそのまま移動（clone 不要で効率的）
            // ...
        }
    })
    .collect();       // → Vec<CommentWithAttachments>
// ❌ comments はもう使えない（所有権が into_iter() で移動済み）
```

### コストの違い

```rust
// iter() + cloned() — 各要素をクローン（String のヒープデータを毎回コピーするため重い）
let result: Vec<String> = items.iter().cloned().collect();
// items: まだ使える / result: items の中身をディープコピーした新しい Vec

// into_iter() — 所有権を移動するだけ（メモリコピーなし、ゼロコスト）
let result: Vec<String> = items.into_iter().collect();
// items: もう使えない / result: items の中身がそのまま移動した Vec
```

> 後で使わないなら `into_iter()` の方が効率的。

---

## 3. Option 変換チートシート

### 基本変換

| やりたいこと                              | メソッド                     | 入力 → 出力                               |
| ----------------------------------------- | ---------------------------- | ----------------------------------------- |
| 値を取り出す（None なら panic）           | `.unwrap()`                  | `Some(v)` → `v` / `None` → **panic!**     |
| 値を取り出す（None ならデフォルト）       | `.unwrap_or(default)`        | `Some(v)` → `v` / `None` → `default`      |
| 値を取り出す（None ならクロージャ実行）   | `.unwrap_or_else(\|\| expr)` | `Some(v)` → `v` / `None` → `expr()`       |
| 値を取り出す（None なら型のデフォルト値） | `.unwrap_or_default()`       | `Some(v)` → `v` / `None` → `T::default()` |
| Option → Result                           | `.ok_or_else(\|\| err)`      | `Some(v)` → `Ok(v)` / `None` → `Err(err)` |
| Option → bool                             | `.is_some()` / `.is_none()`  | `Some(_)` → `true` / `None` → `false`     |

### 変換・マッピング

| やりたいこと                      | メソッド                | 入力 → 出力                                |
| --------------------------------- | ----------------------- | ------------------------------------------ |
| 中身を変換                        | `.map(\|v\| f(v))`      | `Some(v)` → `Some(f(v))` / `None` → `None` |
| Option を返す変換を繋げる         | `.and_then(\|v\| f(v))` | `Some(v)` → `f(v)` / `None` → `None`       |
| 二重 Option を平坦化              | `.flatten()`            | `Some(Some(v))` → `Some(v)` / 他 → `None`  |
| 参照に変換                        | `.as_ref()`             | `Option<T>` → `Option<&T>`                 |
| `Option<String>` → `Option<&str>` | `.as_deref()`           | `Some(String)` → `Some(&str)`              |

### プロジェクト例

**DB 検索 → 存在チェック → エラー変換**（最頻出パターン）

```rust
// handlers/categories.rs — 7回以上使用
// 例: id = Uuid("550e8400-e29b-41d4-a716-446655440000")
let category = sqlx::query_as::<_, Category>("SELECT ... WHERE id = $1")
    .bind(id)                    // id: Uuid — $1 にバインド
    .fetch_optional(&state.db)   // → Result<Option<Category>, sqlx::Error>
    .await?                      // → Option<Category>（Err なら AppError::Database に自動変換して return）
    .ok_or_else(|| {             // → Result<Category, AppError>
        // None（該当行なし）→ Err(AppError::NotFound(...)) に変換
        AppError::NotFound("カテゴリ".to_string())
    })?;                         // → Category（Err なら即 return）
// category: Category — 例: Category { id: Uuid("550e..."), name: "IT", description: None }
```

**Option\<String> を &str として使う**

```rust
// handlers/tickets.rs
let priority: &str = body.priority // body.priority: Option<String>（例: Some("high") または None）
    .as_deref()                    // → Option<&str>（Some(String) → Some(&str) に変換。所有権を奪わない）
    .unwrap_or("medium");          // → &str（None の場合は "medium" をデフォルト値として使う）
// priority: &str — 例: "high" または "medium"
```

**二重 Option — 部分更新での「未送信 vs null 送信」**

```rust
// handlers/tickets.rs
// body.category_id: Option<Option<Uuid>>
//   None              → フィールド未送信（更新しない）
//   Some(None)        → null が送信された（NULL にセット）
//   Some(Some(uuid))  → 値が送信された（例: Some(Some("550e8400-...")))
.bind(body.category_id.is_some())   // → bool: true なら SQL 側で category_id を更新する
.bind(body.category_id.flatten())   // → Option<Uuid>: Some(Some(uuid)) → Some(uuid),
                                    //                  Some(None) → None, None → None
// SQL 側: CASE WHEN $5 THEN $6 ELSE category_id END
//   $5 = true, $6 = Some(uuid) → カテゴリを変更
//   $5 = true, $6 = None       → カテゴリを NULL にクリア
//   $5 = false                 → カテゴリを変更しない
```

**Result → Option に変換**

```rust
// config.rs — 環境変数がなければ None
let endpoint: Option<String> = env::var("AZURE_OPENAI_ENDPOINT") // → Result<String, VarError>
    .ok();  // Result → Option に変換: Ok(v) → Some(v), Err(_) → None
// endpoint: Option<String>
//   環境変数が設定されていれば Some("https://my-endpoint.openai.azure.com")
//   未設定なら None（エラーにはならない）
```

> 基礎の詳細は [Option\<T>](./rust-patterns-for-beginners.md#optiont) 参照。

---

## 4. Result 変換チートシート

### 基本変換

| やりたいこと    | メソッド               | 入力 → 出力                                       |
| --------------- | ---------------------- | ------------------------------------------------- |
| 成功値を変換    | `.map(\|v\| f(v))`     | `Ok(v)` → `Ok(f(v))` / `Err(e)` → `Err(e)`        |
| エラー型を変換  | `.map_err(\|e\| f(e))` | `Ok(v)` → `Ok(v)` / `Err(e)` → `Err(f(e))`        |
| Result → Option | `.ok()`                | `Ok(v)` → `Some(v)` / `Err(_)` → `None`           |
| エラー伝播      | `?`                    | `Ok(v)` → `v` / `Err(e)` → `return Err(e.into())` |

### プロジェクト例

**? 演算子の内部動作**

```rust
// PgPool::connect() の戻り値: Result<PgPool, sqlx::Error>
// 例: config.database_url = "postgres://user:pass@localhost:5432/helpdesk"
let pool = PgPool::connect(&config.database_url).await?;
// pool: PgPool — 接続成功時の値（コネクションプール）。失敗時は ? が自動で return Err(...) する

// ↓ ? 演算子を展開するとこうなる
let pool = match PgPool::connect(&config.database_url).await {
    // → Result<PgPool, sqlx::Error>
    Ok(pool) => pool,           // 成功 → PgPool を取り出して pool に代入
    Err(e) => {                 // e: sqlx::Error
        return Err(AppError::from(e))  // From<sqlx::Error> for AppError（#[from] で自動実装）
        // → AppError::Database(sqlx::Error) に変換されて関数から即 return
    }
};
```

**map_err() でエラー型を変換**

```rust
// handlers/categories.rs — UNIQUE 制約違反を判定
// 例: body.name = "IT" （既に "IT" カテゴリが存在する場合）
let category = sqlx::query_as::<_, Category>("INSERT INTO ...")
    .bind(&body.name)          // &body.name: &String — $1 にバインド（例: "IT"）
    .fetch_one(&state.db)      // → Result<Category, sqlx::Error>
    .await                     // → Result<Category, sqlx::Error>（非同期処理の完了を待つ）
    .map_err(|e| {             // e: sqlx::Error — エラーの場合のみこのクロージャが実行される
        // if let で e が Database バリアントかチェック（ref で所有権を借りる）
        if let sqlx::Error::Database(ref db_err) = e {
            // db_err: &dyn DatabaseError — DB 固有のエラー情報
            // constraint(): Option<&str> — 違反した制約名があれば返す
            if db_err.constraint() == Some("category_name_key") {
                // UNIQUE 制約違反 → 409 Conflict として返す
                return AppError::Conflict("同名のカテゴリが既に存在します".to_string());
            }
        }
        // その他のエラー → 500 Internal Server Error
        AppError::Database(e)  // sqlx::Error をそのまま包む
    })?;                       // → Category（Err なら上で作った AppError で return）
```

**map() で成功値をラップ**

```rust
// handlers/tickets.rs
// 例: id = Uuid("550e8400-...")
fetch_ticket_detail(&state, id) // state: &AppState, id: Uuid
    .await          // → Result<TicketDetail, AppError>（非同期関数の結果を待つ）
    .map(Json)      // → Result<Json<TicketDetail>, AppError>
    //   ^^^ Ok(detail) → Ok(Json(detail)) に変換。Err はそのまま素通り
    //   Json はタプル構造体なので、関数として呼べる（.map(|d| Json(d)) と同じ）
    //   Axum はこの Json<T> を自動的に HTTP 200 + JSON レスポンスに変換する
```

> 基礎の詳細は [Result\<T, E> と ? 演算子](./rust-patterns-for-beginners.md#resultt-e-と--演算子) 参照。

---

## 5. 文字列変換チートシート

### &str ↔ String の変換

| 変換方向                          | 方法               | 例                       |
| --------------------------------- | ------------------ | ------------------------ |
| `&str` → `String`                 | `.to_string()`     | `"hello".to_string()`    |
| `&str` → `String`                 | `String::from()`   | `String::from("hello")`  |
| `&str` → `String`                 | `.to_owned()`      | `"hello".to_owned()`     |
| `String` → `&str`                 | `&s`（自動 Deref） | `let r: &str = &s;`      |
| `String` → `&str`                 | `.as_str()`        | `s.as_str()`             |
| `Option<String>` → `Option<&str>` | `.as_deref()`      | `some_string.as_deref()` |

> `&str` → `String` は `.to_string()` が最も一般的。3つとも結果は同じ。

### format!() — 動的な文字列構築

```rust
let msg = format!("エラー: {}", error_message);
// → String: "エラー: ファイルが見つかりません"（{} に error_message の値が埋め込まれる）

let msg = format!("ステータス: {status}");
// → String: "ステータス: open"（{変数名} で直接参照できる。Rust 2021 edition 以降の書き方）

let path = format!("{}/{}__{}", ticket_id, uuid, name);
// → String: "550e8400-.../a1b2c3d4-...__report.pdf"（複数の値を / と __ で結合）

// handlers/tickets.rs — 動的 SQL 構築
let where_clause = if conditions.is_empty() { // conditions: Vec<String>
    String::new()               // → ""（条件がなければ空文字列）
} else {
    format!("WHERE {}", conditions.join(" AND "))
    // conditions.join(" AND "): Vec の各要素を " AND " で結合して1つの String にする
    // → "WHERE t.status = $1::helpdesk.ticket_status AND t.priority = $2::helpdesk.ticket_priority"
};
```

### match で String を &str として使う

```rust
// handlers/dashboard.rs
// 例: status_str = "open"（DB から取得したステータス文字列）
// match は &str リテラル（"open" 等）と比較するため、String → &str への変換が必要
match status_str.as_str() {  // .as_str() で String → &str に変換
    "open" => stats.open += 1,           // stats.open: i64 — カウンタをインクリメント
    "in_progress" => stats.in_progress += 1,
    "resolved" => stats.resolved += 1,
    "closed" => stats.closed += 1,
    _ => {}  // 上記以外のステータスは何もしない（将来の拡張に対応）
}
```

### Vec\<String> を結合

```rust
// handlers/tickets.rs — WHERE 条件を AND で結合
let conditions: Vec<String> = vec![
    format!("t.status = $1::helpdesk.ticket_status"),
    format!("t.priority = $2::helpdesk.ticket_priority"),
];
let where_clause = conditions.join(" AND ");
// → "t.status = $1::helpdesk.ticket_status AND t.priority = $2::helpdesk.ticket_priority"
```

> 基礎の詳細は [String と &str](./rust-patterns-for-beginners.md#string-と-str) 参照。

---

# Part II — Axum API 開発パターン

---

## 6. serde 属性チートシート

API の JSON シリアライズ / デシリアライズで頻出する `#[serde(...)]` 属性の早見表です。

### コンテナ属性（構造体・enum 全体に付ける）

| 属性                        | 効果                                           | 例                           |
| --------------------------- | ---------------------------------------------- | ---------------------------- |
| `rename_all = "camelCase"`  | 全フィールド名を一括変換                       | `my_field` → `"myField"`     |
| `rename_all = "snake_case"` | 全フィールド名をスネークケースに               | PascalCase → `"pascal_case"` |
| `deny_unknown_fields`       | リクエストに未知フィールドがあればエラー       | 厳密なバリデーション         |
| `default`                   | 未送信フィールドに `Default::default()` を使用 | 部分更新リクエスト           |

### フィールド属性（個別フィールドに付ける）

| 属性                                      | 効果                                     | 使用場面                 |
| ----------------------------------------- | ---------------------------------------- | ------------------------ |
| `skip_serializing_if = "Option::is_none"` | None ならフィールドを JSON から省略      | レスポンスの簡潔化       |
| `skip`                                    | シリアライズ・デシリアライズ両方スキップ | 内部フィールドの非公開   |
| `rename = "type"`                         | フィールド名を個別に変更                 | Rust 予約語との衝突回避  |
| `default`                                 | 未送信時にフィールドのデフォルト値を使用 | オプショナルフィールド   |
| `flatten`                                 | ネスト構造を平坦化                       | 共通フィールドの埋め込み |

### 具体例

```rust
// フロントエンドが camelCase の場合
#[derive(Serialize)]                   // この構造体 → JSON に変換可能にする
#[serde(rename_all = "camelCase")]     // 全フィールド名を snake_case → camelCase に自動変換
pub struct UserResponse {
    pub user_name: String,             // JSON: "userName"（自動で camelCase に変換される）
    pub created_at: DateTime<Utc>,     // JSON: "createdAt"
}
// 出力例: {"userName": "田中太郎", "createdAt": "2026-02-12T10:30:00Z"}

// None のフィールドを省略
#[derive(Serialize)]
pub struct Ticket {
    pub id: Uuid,                      // 必ず JSON に含まれる
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,   // Some("内容") → JSON に含まれる / None → JSON から省略
}
// Some の場合: {"id": "550e...", "description": "PCが起動しない"}
// None の場合: {"id": "550e..."}（description フィールド自体が消える）
```

### Option\<Option\<T>> — 部分更新パターン

PATCH リクエストで「未送信」と「null を明示送信」を区別する重要なパターンです。

```rust
// models/ticket.rs — UpdateTicketRequest
#[derive(Deserialize)]
pub struct UpdateTicketRequest {
    pub title: Option<String>,           // 通常の Option
    pub category_id: Option<Option<Uuid>>, // 二重 Option
}

// リクエスト JSON との対応:
//   フィールドなし        → category_id = None           → 更新しない
//   "category_id": null   → category_id = Some(None)     → NULL にセット
//   "category_id": "uuid" → category_id = Some(Some(id)) → 値を変更
```

> 深い解説は [Axum 実践パターンガイド — JSON デシリアライズ](./axum-patterns-guide.md) 参照。

---

## 7. sqlx クエリパターン集

### クエリ関数の使い分け

| 関数                          | 用途                   | 戻り値     | 例                               |
| ----------------------------- | ---------------------- | ---------- | -------------------------------- |
| `query("SQL")`                | 結果行が不要な DML     | 影響行数等 | DELETE, UPDATE（RETURNING なし） |
| `query_as::<_, T>("SQL")`     | 行を構造体にマッピング | `T`        | SELECT, INSERT RETURNING         |
| `query_scalar::<_, T>("SQL")` | 1カラムのスカラー値    | `T`        | COUNT, EXISTS, 単一値            |

### fetch メソッドの使い分け

| メソッド            | 戻り値          | 使う場面                      |
| ------------------- | --------------- | ----------------------------- |
| `.fetch_one()`      | `T`             | 必ず1行返る（なければエラー） |
| `.fetch_optional()` | `Option<T>`     | 0 or 1行（ID 検索等）         |
| `.fetch_all()`      | `Vec<T>`        | 複数行（一覧取得）            |
| `.execute()`        | `PgQueryResult` | 行データ不要（DELETE 等）     |

### プロジェクト例

**query_as + fetch_one + RETURNING — INSERT 結果を即取得**

```rust
// handlers/attachments.rs — INSERT して結果を構造体で受け取る
// 例: ticket_id = Uuid("550e..."), file_name = "report.pdf", file_size = 1048576
let attachment = sqlx::query_as::<_, Attachment>(
    // query_as::<_, Attachment> — SQL の結果行を Attachment 構造体に自動マッピング
    // _ はデータベースの型（Postgres）を推論に任せる
    // r#"..."# は raw 文字列リテラル（エスケープ不要で複数行 SQL が書きやすい）
    r#"INSERT INTO helpdesk.attachment (ticket_id, file_name, file_size, content_type, blob_path)
       VALUES ($1, $2, $3, $4, $5)
       RETURNING id, ticket_id, comment_id, file_name, file_size, content_type,
                 blob_path, ai_summary, created_at"#,
)
.bind(ticket_id)        // $1: Uuid — チケットID（Copy トレイトなのでそのまま渡せる）
.bind(&file_name)       // $2: &String — ファイル名（参照渡し。所有権は移動しない）
.bind(file_size)        // $3: i64 — ファイルサイズ（Copy トレイトなのでそのまま渡せる）
.bind(&content_type)    // $4: &String — MIME タイプ（例: "application/pdf"）
.bind(&blob_path)       // $5: &String — Blob Storage 上のパス
.fetch_one(&state.db)   // → Result<Attachment, sqlx::Error>
                        //   RETURNING 句付き INSERT は必ず1行返すので fetch_one でOK
.await?;                // → Attachment（エラー時は AppError::Database に自動変換して return）
// attachment: Attachment — 例:
//   Attachment { id: Uuid("新生成"), ticket_id: Some(Uuid("550e...")),
//     comment_id: None, file_name: "report.pdf", file_size: 1048576,
//     content_type: "application/pdf", blob_path: "550e.../a1b2...__report.pdf",
//     ai_summary: None, created_at: "2026-02-12T10:30:00Z" }
```

**query_scalar — COUNT や存在チェック**

```rust
// handlers/attachments.rs — チケット存在チェック
let exists =
    sqlx::query_scalar::<_, Uuid>(  // query_scalar — 1カラムだけ取得（構造体不要）
        "SELECT id FROM helpdesk.ticket WHERE id = $1"
    )
    .bind(ticket_id)                // $1: Uuid — 検索するチケットID
    .fetch_optional(&state.db)      // → Result<Option<Uuid>, sqlx::Error>
                                    //   行が見つかれば Some(uuid)、なければ None
    .await?;                        // → Option<Uuid>
// exists: Option<Uuid> — Some("550e8400-...") または None

if exists.is_none() {               // None → チケットが存在しない
    return Err(AppError::NotFound("チケット".to_string())); // → HTTP 404
}
```

**動的 WHERE 句の構築**

```rust
// handlers/tickets.rs — 条件付きフィルタリング
// 例: GET /api/tickets?status=open&priority=high のリクエストを処理
let mut conditions = Vec::new();   // conditions: Vec<String> — WHERE 句の条件を動的に積み上げる
let mut bind_index = 0u32;         // bind_index: u32 — $1, $2, ... のプレースホルダー番号

// params.status: Option<String> — クエリパラメータ ?status=open → Some("open")
if params.status.is_some() {
    bind_index += 1;               // → 1
    conditions.push(format!("t.status = ${bind_index}::helpdesk.ticket_status"));
    // conditions: ["t.status = $1::helpdesk.ticket_status"]
    // ::helpdesk.ticket_status は PostgreSQL の ENUM 型へのキャスト
}
// params.priority: Option<String> — クエリパラメータ ?priority=high → Some("high")
if params.priority.is_some() {
    bind_index += 1;               // → 2（status もあった場合）
    conditions.push(format!("t.priority = ${bind_index}::helpdesk.ticket_priority"));
    // conditions: ["t.status = $1::...", "t.priority = $2::..."]
}

let where_clause = if conditions.is_empty() {
    String::new()                  // → ""（フィルタなし → 全件取得）
} else {
    format!("WHERE {}", conditions.join(" AND "))
    // → "WHERE t.status = $1::helpdesk.ticket_status AND t.priority = $2::helpdesk.ticket_priority"
};

let count_sql = format!("SELECT COUNT(*) FROM helpdesk.ticket t {where_clause}");
// → "SELECT COUNT(*) FROM helpdesk.ticket t WHERE t.status = $1::... AND t.priority = $2::..."
```

**bind のビルダーパターン**

```rust
// handlers/tickets.rs — 条件が存在する場合のみ bind
let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);
// count_query: QueryScalar<Postgres, i64> — まだ bind されていないクエリ

// bind() は self を消費（所有権を奪う）して新しい Query を返す
// → 同じ変数に再代入することでチェーンを継続する（ビルダーパターン）
if let Some(ref v) = params.status {   // ref v: &String — 例: &"open"
    count_query = count_query.bind(v); // $1 に "open" をバインド
}
if let Some(ref v) = params.priority { // ref v: &String — 例: &"high"
    count_query = count_query.bind(v); // $2 に "high" をバインド
}
// ⚠️ bind の順番は SQL の $1, $2 の順番と一致させる必要がある

let total = count_query.fetch_one(&state.db).await?;
// total: i64 — 条件に一致するチケットの総数（例: 42）
```

**PostgreSQL ENUM のキャスト**

```rust
// SELECT 側: PostgreSQL ENUM → ::text で String に変換して Rust で受け取る
// （sqlx は PostgreSQL の ENUM を直接 String にマッピングできないため ::text が必要）
"SELECT t.status::text, t.priority::text FROM helpdesk.ticket t"
// → Rust 側: status: String（"open"）, priority: String（"high"）

// WHERE 側: Rust の String → ::enum_type でキャストして ENUM と比較
"WHERE t.status = $1::helpdesk.ticket_status"
// → $1 に bind した "open"（String）を helpdesk.ticket_status ENUM に変換して比較
```

---

## 8. HTTP レスポンス構築パターン

### 4つの基本パターン

| パターン       | 戻り値の型              | 用途                   | 例                                      |
| -------------- | ----------------------- | ---------------------- | --------------------------------------- |
| JSON           | `Json<T>`               | 通常の 200 + JSON      | `Ok(Json(tickets))`                     |
| タプル         | `(StatusCode, Json<T>)` | ステータス指定 + JSON  | `Ok((StatusCode::CREATED, Json(item)))` |
| ステータスのみ | `StatusCode`            | ボディなし             | `Ok(StatusCode::NO_CONTENT)`            |
| カスタム       | `Response`              | ヘッダー等を細かく制御 | ファイルダウンロード                    |

### Response::builder() — ファイルダウンロード

```rust
// handlers/attachments.rs — バイナリファイルをダウンロード
// 例: attachment = Attachment { content_type: "application/pdf", file_name: "report.pdf", ... }
//     data = Vec<u8>（PDF のバイナリデータ、例: 1MB）
let response = Response::builder()  // → http::response::Builder（ビルダーパターン開始）
    .header(header::CONTENT_TYPE, &attachment.content_type)
    // ↑ Content-Type ヘッダーを設定（例: "application/pdf"）
    .header(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"{}\"", attachment.file_name),
        // ↑ ブラウザにダウンロードを指示（例: attachment; filename="report.pdf"）
    )
    .body(Body::from(data))  // data: Vec<u8>（ファイルのバイナリデータ）→ HTTP レスポンスボディに変換
    // → Result<Response<Body>, http::Error>
    .map_err(|e| AppError::Internal(format!("レスポンス構築エラー: {e}")))?;
    // → Response<Body>（エラーなら AppError::Internal で 500 を返す）

Ok(response)
// → HTTP レスポンス:
//   Status: 200 OK
//   Content-Type: application/pdf
//   Content-Disposition: attachment; filename="report.pdf"
//   Body: [PDF のバイナリデータ]
//   → ブラウザがファイルダウンロードを開始する
```

### serde_json::json! — 構造体なしで動的 JSON を構築

```rust
// error.rs — エラーレスポンスの JSON を構築
let body = serde_json::json!({  // json! マクロ — 構造体を定義せずに JSON を構築
    "error": {
        "code": code,              // code: &str — 例: "NOT_FOUND"
        "message": self.to_string() // Display トレイトの出力 — 例: "リソースが見つかりません: チケット"
    }
});
// body: serde_json::Value — Rust の JSON 表現型
// → {"error": {"code": "NOT_FOUND", "message": "リソースが見つかりません: チケット"}}

(status, Json(body)).into_response()
// status: StatusCode — 例: 404
// Json(body) — serde_json::Value を JSON レスポンスボディに変換
// (StatusCode, Json<T>) タプル → Axum が自動で HTTP レスポンスに変換
// .into_response() → Response 型に統一（他の戻り値型と統一するため必要）
```

### .into_response() — 分岐で戻り値型が異なる場合

```rust
// 条件分岐で返す型が異なる場合、.into_response() で Response 型に統一
if condition {
    // この分岐の型: (StatusCode, Json<T>) → .into_response() → Response
    (StatusCode::OK, Json(data)).into_response()
} else {
    // この分岐の型: StatusCode → .into_response() → Response
    StatusCode::NO_CONTENT.into_response()
}
// 両方の分岐が同じ Response 型を返すので、Rust のコンパイラが通る
// .into_response() を付けないと「型が違う」とコンパイルエラーになる
```

> 深い解説は [Axum 実践パターンガイド — レスポンス型の使い分け](./axum-patterns-guide.md) 参照。

---

## 9. reqwest HTTP クライアントパターン

外部 API を呼び出すときの実践パターンです。

### Client の再利用

```rust
// ❌ リクエストごとに Client を作る（毎回 TCP 接続を張り直すため非効率）
let client = reqwest::Client::new();  // 毎回新しいコネクションプールを作成
let response = client.get(&url).send().await?;

// ✅ AppState に保持して再利用（TCP コネクションを使い回す = コネクションプーリング）
pub struct AiSummarizationService {
    http_client: Client,  // アプリ起動時に一度だけ Client::new() して保持
    // Client は内部で Arc を使っているため Clone が軽量（参照カウントのコピーだけ）
}
```

> `reqwest::Client` は内部でコネクションプールを持つため、使い回すのが効率的。

### リクエスト構築チェーン

```rust
// services/ai_summarization.rs — Azure API を呼び出す（バイナリボディ）
// 例: url = "https://my-di.cognitiveservices.azure.com/formrecognizer/documentModels/..."
//     file_data = &[0x25, 0x50, 0x44, 0x46, ...]（PDF のバイナリデータ）
let response = self.http_client   // self.http_client: reqwest::Client
    .post(&url)                   // → RequestBuilder（HTTP POST メソッドを指定）
    .header("Ocp-Apim-Subscription-Key", key) // 認証用ヘッダーを追加（key: &str）
    .header("Content-Type", "application/octet-stream") // バイナリ送信を宣言
    .body(file_data.to_vec())     // file_data: &[u8] → Vec<u8> に変換してボディに設定
    .send()                       // → Future<Result<Response, reqwest::Error>>（リクエスト送信）
    .await?;                      // → reqwest::Response（? でエラー時は AppError::Internal に変換）

// JSON ボディの場合は .json() が便利（Content-Type: application/json も自動設定）
// 例: url = "https://my-openai.openai.azure.com/openai/deployments/gpt-4/chat/completions"
let response = self.http_client
    .post(&url)                   // → RequestBuilder
    .header("api-key", key)       // key: &str — 例: "sk-abc123..."
    .json(&body)                  // body: &serde_json::Value — 構造体やValueを自動で JSON 文字列に変換
                                  //   Content-Type: application/json も自動設定される
    .send()                       // → Future<Result<Response, reqwest::Error>>
    .await?;                      // → reqwest::Response
```

### レスポンス処理パターン

| やりたいこと       | メソッド                 | 戻り値                 |
| ------------------ | ------------------------ | ---------------------- |
| JSON にパース      | `.json::<T>().await?`    | `T`                    |
| テキストとして取得 | `.text().await?`         | `String`               |
| ヘッダーを読む     | `.headers().get("名前")` | `Option<&HeaderValue>` |
| ステータスを確認   | `.status()`              | `StatusCode`           |
| 成功か判定         | `.status().is_success()` | `bool`                 |

```rust
// services/ai_summarization.rs — レスポンスヘッダーから URL を取得
let operation_location = response
    .headers()                    // → &HeaderMap（全レスポンスヘッダー）
    .get("Operation-Location")    // → Option<&HeaderValue>（ヘッダーが存在しなければ None）
    .ok_or_else(|| {              // → Result<&HeaderValue, AppError>（None → Err に変換）
        AppError::Internal("ヘッダーが見つかりません".to_string())
    })?                           // → &HeaderValue（Err なら即 return）
    .to_str()                     // → Result<&str, ToStrError>（バイト列 → 文字列に変換）
    .map_err(|e| {                // → Result<&str, AppError>（エラー型を変換）
        AppError::Internal(format!("ヘッダー値が不正: {e}"))
    })?                           // → &str（例: "https://api.example.com/operations/abc123"）
    .to_string();                 // → String（&str → 所有権付き String にコピー）
// operation_location: String — ポーリング先の URL

// JSON レスポンスをパース
let result: serde_json::Value = response.json().await?;
// response.json::<T>() — レスポンスボディを JSON としてパースし T に変換
// serde_json::Value は任意の JSON 構造を表現できる汎用型
// result: serde_json::Value — 例: {"status": "succeeded", "result": {...}}
```

### ポーリングパターン

```rust
// services/ai_summarization.rs — 非同期ジョブの完了を待つ（ポーリングパターン）
for _ in 0..30 {  // 最大 30 回（= 約 60 秒）ポーリング
    tokio::time::sleep(Duration::from_secs(2)).await;
    // ↑ 非同期スリープ（スレッドをブロックせず 2 秒待つ。std::thread::sleep とは異なる）

    let poll_response = self.http_client
        .get(&operation_location)   // operation_location: &String — ポーリング先 URL
        .header("Ocp-Apim-Subscription-Key", key) // 認証ヘッダー
        .send()
        .await?;                    // → reqwest::Response

    let result: serde_json::Value = poll_response.json().await?;
    // result: serde_json::Value — 例: {"status": "running"} or {"status": "succeeded", ...}

    // result["status"] — JSON オブジェクトの "status" キーにアクセス（Index トレイト）
    //   キーが存在しなければ Value::Null が返る（panic しない）
    if let Some(status) = result["status"].as_str() {
        // as_str(): &Value → Option<&str>（文字列でなければ None）
        // status: &str — 例: "succeeded", "running", "failed"
        match status {
            "succeeded" => return Ok(/* 結果 */),  // 成功 → 結果を返して関数終了
            "failed" => return Err(AppError::Internal("処理失敗".to_string())),
            _ => continue, // "running" 等 → ループの先頭に戻って再ポーリング
        }
    }
}
// 30 回ポーリングしても完了しなかった場合
Err(AppError::Internal("タイムアウト".to_string()))
```

### タイムアウト設定

```rust
// Client 作成時にタイムアウトを設定（この Client から発行する全リクエストに適用）
let client = reqwest::Client::builder() // → ClientBuilder（ビルダーパターン）
    .timeout(Duration::from_secs(30))   // リクエスト全体のタイムアウト（接続+送受信で 30 秒）
    .connect_timeout(Duration::from_secs(10)) // TCP 接続確立のタイムアウト（10 秒）
    .build()?;                          // → Result<Client, reqwest::Error>
// client: reqwest::Client — タイムアウト設定済みの HTTP クライアント
```

---

## 10. 環境変数・設定・ログ

### 環境変数の読み込みパターン

| パターン           | 用途                     | コード例                                                       |
| ------------------ | ------------------------ | -------------------------------------------------------------- |
| `expect()`         | 必須（なければ起動停止） | `env::var("DATABASE_URL").expect("...")`                       |
| `unwrap_or_else()` | デフォルト値あり         | `env::var("HOST").unwrap_or_else(\|_\| "0.0.0.0".to_string())` |
| `.ok()`            | 完全にオプショナル       | `env::var("AI_ENDPOINT").ok()`                                 |
| `.parse::<T>()`    | 型変換が必要             | `env::var("PORT")...parse().expect("...")`                     |

### プロジェクト例

```rust
// config.rs — 環境変数パターンの実例
// env::var("KEY") の戻り値: Result<String, VarError>
//   環境変数が存在すれば Ok("値"), なければ Err(VarError::NotPresent)
pub fn from_env() -> Self {
    Self {
        // 【必須】expect() — Err なら panic してアプリ起動を停止
        database_url: env::var("DATABASE_URL")    // → Result<String, VarError>
            .expect("DATABASE_URL must be set"),   // → String（Err ならここで panic）
        // → "postgres://user:pass@localhost:5432/helpdesk"

        // 【デフォルト値あり】unwrap_or_else() — Err ならクロージャでデフォルト値を生成
        server_host: env::var("SERVER_HOST")       // → Result<String, VarError>
            .unwrap_or_else(|_| "0.0.0.0".to_string()), // → String
        // |_| はエラー値（VarError）を使わないことを示すパターン
        // → 環境変数があれば "192.168.1.1" 等、なければ "0.0.0.0"

        // 【型変換】parse() — String → 別の型に変換
        server_port: env::var("SERVER_PORT")       // → Result<String, VarError>
            .unwrap_or_else(|_| "8080".to_string()) // → String（例: "8080"）
            .parse()                                // → Result<u16, ParseIntError>
            .expect("SERVER_PORT must be a valid port number"), // → u16（例: 8080）

        // 【オプショナル】.ok() — Result → Option に変換（エラーを無視）
        azure_openai_endpoint: env::var("AZURE_OPENAI_ENDPOINT") // → Result<String, VarError>
            .ok(),  // → Option<String>（Ok → Some, Err → None）
        // → Some("https://my-endpoint.openai.azure.com") または None
    }
}
```

### .env ファイルの読み込み

```rust
// main.rs — .env ファイルから環境変数を読み込む
dotenvy::dotenv() // → Result<PathBuf, dotenvy::Error>（.env ファイルを探してロード）
    .ok();         // → Option<PathBuf>（.env がなくても Err → None に変換してエラーにしない）
// 開発環境: .env ファイルがあれば中身が環境変数として設定される
// 本番環境: .env ファイルがなくても .ok() で無視されるので問題なし
```

### tracing — 構造化ログ

```rust
use tracing::{info, warn, error};

// ログレベルの使い分け
info!("Starting server on {}:{}", host, port);  // 正常な情報
warn!("Retry {}/{} failed: {}", attempt, max, e); // 警告
error!("Migration failed: {}", e);                 // エラー
```

### ログ設定

```rust
// main.rs — ログフィルタの初期化
tracing_subscriber::fmt()             // → SubscriberBuilder（ログの出力フォーマットを設定）
    .with_env_filter(
        EnvFilter::try_from_default_env()  // RUST_LOG 環境変数からフィルタを読み取り
            // → Result<EnvFilter, ...>
            .unwrap_or_else(|_| "helpdesk_backend=info,tower_http=info".into()),
            // RUST_LOG 未設定時のデフォルト: 自クレートと tower_http は info 以上をログ出力
    )
    .init();  // グローバルなロガーとして登録（アプリ全体で有効になる）

// Axum Router にトレーシングミドルウェアを追加
let app = Router::new()
    .route("/api/health", get(health_check))
    // ...
    .layer(TraceLayer::new_for_http())  // 全 HTTP リクエスト/レスポンスを自動ログ出力
    // → "GET /api/tickets 200 OK 15ms" のようなログが自動で記録される
    .with_state(state);
```

```bash
# RUST_LOG 環境変数でフィルタリング
RUST_LOG=debug cargo run                    # 全て debug 以上
RUST_LOG=helpdesk_backend=debug cargo run   # 自クレートのみ debug
RUST_LOG=warn cargo run                     # warn 以上のみ
```

---

## 11. chrono・UUID パターン

### DateTime\<Utc> — UTC タイムスタンプ

```rust
use chrono::{DateTime, Utc};  // chrono クレート: 日付・時刻を扱う

#[derive(Serialize, sqlx::FromRow)]  // Serialize: → JSON, FromRow: DB行 → 構造体
pub struct Ticket {
    pub created_at: DateTime<Utc>,  // DB カラム: TIMESTAMPTZ（タイムゾーン付きタイムスタンプ）
    pub updated_at: DateTime<Utc>,  // sqlx が自動で TIMESTAMPTZ → DateTime<Utc> に変換
}
// serde が DateTime<Utc> を ISO 8601 形式の文字列に自動変換:
// JSON 出力例: "created_at": "2026-02-12T10:30:00Z"
// ※ この自動変換には Cargo.toml で chrono の features = ["serde"] が必要
```

**Cargo.toml の設定**（serde 連携に必要）:

```toml
[dependencies]
chrono = { version = "0.4", features = ["serde"] }  # serde feature が必須
```

> **ベストプラクティス**: 常に UTC で保存し、表示時のみローカルタイムに変換する。

### Uuid — ユニバーサル一意識別子

```rust
use uuid::Uuid;  // uuid クレート: UUID（一意識別子）の生成・操作

// ランダム UUID v4 を生成（暗号学的に安全な乱数ベース）
let id = Uuid::new_v4();
// id: Uuid — 内部的には 128 ビットの値
// Display 表示: "550e8400-e29b-41d4-a716-446655440000"（ハイフン区切りの 16 進数）

// services/blob_storage.rs — ファイルパスの一意性確保
let blob_path = format!("{}/{}__{}", ticket_id, Uuid::new_v4(), file_name);
// ticket_id: Uuid, Uuid::new_v4(): 新しいランダム UUID, file_name: &str
// → "550e8400-.../a1b2c3d4-e5f6-...__report.pdf"
// UUID を挟むことで同名ファイルでもパスが衝突しない
```

**Uuid は Copy トレイトを実装** → 所有権を気にしなくてよい:

```rust
pub async fn upload_to_ticket(
    Path(ticket_id): Path<Uuid>,  // URL パス "/:id" から Uuid を自動パース
    // Axum が "/api/tickets/550e8400-.../attachments" → Uuid に変換してくれる
    // ...
) {
    // Uuid は Copy トレイトを実装 → 値を渡すたびに自動コピーされる
    // （String と違い、所有権の移動を気にしなくてよい）
    let exists = query.bind(ticket_id).fetch_optional(&db).await?; // ticket_id をコピーして渡す
    let blob = upload(ticket_id, &file_name, data).await?;         // 同じ ticket_id をまたコピー
    let row = query.bind(ticket_id).fetch_one(&db).await?;         // 何回でも使える
    // もし String だったら 1 回目の bind で所有権が移動し、2 回目以降はコンパイルエラー
}
```

**Cargo.toml の設定**:

```toml
[dependencies]
uuid = { version = "1", features = ["v4", "serde"] }
```

---

# 知っておくと便利な小技

### `let _ = ...` — Result を意図的に無視する

```rust
// handlers/tickets.rs — Blob 削除の失敗は無視（ベストエフォート）
// 例: blob_paths = ["550e.../a1b2...__report.pdf", "550e.../c3d4...__log.txt"]
for blob_path in &blob_paths {  // blob_paths: &Vec<String>
    let _ = state.blob_service.delete(blob_path).await;
    // state.blob_service.delete() の戻り値: Result<(), AppError>
    // let _ = ... で Result を明示的に破棄（成功でも失敗でも無視する意図を示す）
    // ⚠️ let _ がないと "warning: unused Result" コンパイラ警告が出る
    // ここでは DB レコード削除が本命で、Blob の削除失敗は許容するためこのパターンを使う
}
```

### `Into::into` — クロージャの省略

```rust
// .map(|row| row.into()) の省略形
// 例: rows = [TicketWithCategoryRow { id: Uuid("550e..."), title: "PC不具合", ... }]
let tickets: Vec<TicketWithCategory> = rows
    .into_iter()
    .map(Into::into)  // Into::into はトレイトメソッド。|row| row.into() と同じ意味
    .collect();       // コンパイラが Vec<TicketWithCategory> から Into の変換先を推論する
// tickets = [TicketWithCategory { id: Uuid("550e..."), title: "PC不具合", ... }]

// 同様に .map(|d| Json(d)) → .map(Json) と書ける
fetch_ticket_detail(&state, id).await  // → Result<TicketDetail, AppError>
    .map(Json)  // → Result<Json<TicketDetail>, AppError>
// Json はタプル構造体 = Json(value) で呼べる = 関数と同じシグネチャ
// つまり Json は fn(TicketDetail) -> Json<TicketDetail> として渡せる
```

### `if let Some(ref v)` — 所有権を奪わずにバインド

```rust
// handlers/tickets.rs — params を後でも使うため ref で借りる
// 例: params = TicketQuery { status: Some("open".to_string()), priority: Some("high".to_string()) }
if let Some(ref v) = params.status {
    //       ^^^ v は &String（所有権を奪わない）— 例: v = &"open"
    count_query = count_query.bind(v);
}
// ✅ params.status はまだ使える

// ref なしだと...
if let Some(v) = params.status {
    // v は String（所有権が移動）
}
// ❌ params.status はもう使えない
```

### `while let Some(field) = ...` — ストリーム的な読み取り

```rust
// handlers/attachments.rs — Multipart フィールドを順番に処理
// 例: multipart = フロントエンドから送信された FormData（file: report.pdf）
while let Some(field) = multipart.next_field().await
    // multipart.next_field(): 次のフォームフィールドを取得
    // → Result<Option<Field>, MultipartError>
    .map_err(|e| AppError::BadRequest(format!("Multipart エラー: {e}")))?
    // → Option<Field>（None ならフィールドがもうない → while ループ終了）
{
    // field: Field — 1つのフォームフィールド（例: name="file", filename="report.pdf"）
    if field.name() == Some("file") {  // フィールド名が "file" かチェック
        let file_name = field.file_name()  // → Option<&str>（例: Some("report.pdf")）
            .unwrap_or("unknown")          // → &str（例: "report.pdf"。None なら "unknown"）
            .to_string();                  // → String（例: "report.pdf"。所有権付きの文字列にコピー）
        let data = field.bytes().await?    // → Bytes（例: PDF の中身 1MB 分のバイト列）
            .to_vec();                     // → Vec<u8>（Bytes → Vec<u8> に変換）
        // file_name = "report.pdf", data = [0x25, 0x50, 0x44, 0x46, ...]（PDF バイナリ）
        return Ok((file_name, content_type, data)); // タプルで返す
    }
}
```

### `as` キャスト — プリミティブ型の変換

```rust
// handlers/attachments.rs — usize → i64
let file_size = data.len() as i64;
// data.len(): usize（メモリ上のバイト数。例: 1048576）
// as i64: usize → i64 にキャスト。DB カラムが BIGINT（i64）のため変換が必要
// → file_size: i64（例: 1048576）

// ⚠️ as はオーバーフローしても panic しない（値が静かに切り詰められる）
// 例: 2^63 以上の usize → as i64 → 負の値になる（サイレントバグ）
// 安全に変換したい場合:
let file_size: i64 = data.len()  // usize
    .try_into()                   // → Result<i64, TryFromIntError>（変換できなければ Err）
    .expect("ファイルサイズが大きすぎます"); // → i64（Err なら panic で明示的にクラッシュ）
```

### `expect()` が許容される場面

```rust
// main.rs — サーバー起動時は expect() で OK
// 理由: DATABASE_URL 等の必須設定が欠けていたら、サーバーは正常に動作できない
//       → 起動を即座に停止して「設定を確認してください」と開発者に伝えるのが正しい
let config = AppConfig::from_env();  // 内部で expect() を使用（失敗 → panic → プロセス終了）

// handlers/ — リクエスト処理では expect() は ❌ NG
// 理由: expect() → panic → tokio のワーカースレッドがクラッシュ
//       → 1ユーザーの不正リクエストでサーバー全体が停止してしまう
// → 代わりに ? 演算子と AppError を使い、エラーを HTTP レスポンスとして返す
```

---

## 逆引き索引

「こういうことがしたい」から探せる索引です。

### Rust 言語パターン

| やりたいこと                           | パターン                                         | 参照                                      |
| -------------------------------------- | ------------------------------------------------ | ----------------------------------------- |
| Vec の各要素を変換したい               | `.into_iter().map(\|x\| ...).collect()`          | [1. Iterator](#1-iterator-パターン)       |
| Vec から条件に合う要素だけ抽出         | `.iter().filter(\|x\| ...).cloned().collect()`   | [2. iter/into_iter](#2-iter-vs-into_iter) |
| DB の検索結果が空なら 404 を返したい   | `.fetch_optional().await?.ok_or_else(\|\| ...)?` | [3. Option](#3-option-変換チートシート)   |
| Option の中身を別の型に変換したい      | `.map(\|v\| ...)`                                | [3. Option](#3-option-変換チートシート)   |
| Option\<String> を &str として使いたい | `.as_deref()`                                    | [3. Option](#3-option-変換チートシート)   |
| DB エラーの種類で分岐したい            | `.map_err(\|e\| { if let ... })`                 | [4. Result](#4-result-変換チートシート)   |
| 成功値を Json で包みたい               | `.map(Json)`                                     | [4. Result](#4-result-変換チートシート)   |
| 文字列を動的に組み立てたい             | `format!()`                                      | [5. 文字列](#5-文字列変換チートシート)    |
| String を match で比較したい           | `.as_str()`                                      | [5. 文字列](#5-文字列変換チートシート)    |

### API 開発パターン

| やりたいこと                               | パターン                                            | 参照                                                 |
| ------------------------------------------ | --------------------------------------------------- | ---------------------------------------------------- |
| JSON フィールド名を camelCase にしたい     | `#[serde(rename_all = "camelCase")]`                | [6. serde](#6-serde-属性チートシート)                |
| None フィールドをレスポンスから省略したい  | `#[serde(skip_serializing_if = "Option::is_none")]` | [6. serde](#6-serde-属性チートシート)                |
| 部分更新で「未送信」と「null」を区別したい | `Option<Option<T>>`                                 | [6. serde](#6-serde-属性チートシート)                |
| DB から1行を構造体で取得したい             | `query_as::<_, T>().fetch_one()`                    | [7. sqlx](#7-sqlx-クエリパターン集)                  |
| DB の行数を数えたい                        | `query_scalar::<_, i64>("SELECT COUNT(*)")`         | [7. sqlx](#7-sqlx-クエリパターン集)                  |
| 条件付き WHERE 句を組み立てたい            | 動的 SQL + 条件付き bind                            | [7. sqlx](#7-sqlx-クエリパターン集)                  |
| ファイルダウンロードのレスポンスを返したい | `Response::builder()` + ヘッダー                    | [8. HTTP レスポンス](#8-http-レスポンス構築パターン) |
| 構造体なしで JSON を構築したい             | `serde_json::json!()`                               | [8. HTTP レスポンス](#8-http-レスポンス構築パターン) |
| 外部 API を呼び出したい                    | `reqwest::Client` + `.send().await`                 | [9. reqwest](#9-reqwest-http-クライアントパターン)   |
| 環境変数から設定を読み込みたい             | `env::var()` + expect / ok / parse                  | [10. 設定・ログ](#10-環境変数設定ログ)               |
| HTTP リクエストを自動でログしたい          | `TraceLayer::new_for_http()`                        | [10. 設定・ログ](#10-環境変数設定ログ)               |
| UTC タイムスタンプを JSON で返したい       | `DateTime<Utc>` + serde                             | [11. chrono・UUID](#11-chronouuid-パターン)          |
| ランダム UUID を生成したい                 | `Uuid::new_v4()`                                    | [11. chrono・UUID](#11-chronouuid-パターン)          |

### 小技

| やりたいこと                         | パターン                    | 参照                            |
| ------------------------------------ | --------------------------- | ------------------------------- |
| エラーを意図的に無視したい           | `let _ = ...`               | [小技](#知っておくと便利な小技) |
| クロージャを省略したい               | `Into::into` / `.map(Json)` | [小技](#知っておくと便利な小技) |
| 所有権を渡さずにパターンマッチしたい | `if let Some(ref v)`        | [小技](#知っておくと便利な小技) |
