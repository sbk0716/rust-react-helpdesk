# 変換パターン逆引き — Iterator・Option・String・型変換

**目的**: Axum API 開発で頻出する Iterator・Option/Result・文字列・型変換のパターンを逆引きで参照する

---

> **Rust の基礎概念**（所有権、トレイト、Arc 等）は 第9章「所有権・借用を理解したい」 を参照してください。
> **Axum 固有のパターン**（State, Extractor, エラーハンドリング等）は 第4章「ハンドラーを実装したい」 を参照してください。

---

## 目次

1. [Iterator パターン — なぜ Vec に .map() がないのか](#1-iterator-パターン)
2. [iter() vs into_iter()](#2-iter-vs-into_iter)
3. [Option 変換チートシート](#3-option-変換チートシート)
4. [Result 変換チートシート](#4-result-変換チートシート)
5. [文字列変換チートシート](#5-文字列変換チートシート)
6. [型変換チートシート](#6-型変換チートシート)
- [知っておくと便利な小技](#知っておくと便利な小技)
- [逆引き索引](#逆引き索引)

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

### 処理の重さの違い

```rust
// iter() + cloned() — 各要素をクローン（String のヒープデータを毎回コピーするため重い）
let result: Vec<String> = items.iter().cloned().collect();
// items: まだ使える / result: items の中身をディープコピーした新しい Vec

// into_iter() — 所有権を移動するだけ（メモリコピーなし、負荷なし）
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

> 基礎の詳細は 第10章 Option\<T> を参照。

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

> 基礎の詳細は 第10章 Result\<T, E> と ? 演算子 を参照。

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

> 基礎の詳細は 第9章 String と &str を参照。

---

## 6. 型変換チートシート

Rust の型変換は**トレイト**（変換ルール）で統一されています。大きく 3 つのカテゴリに分かれます:

1. **絶対成功する変換** — `From` / `Into`（例: `i32` → `i64`）
2. **失敗する可能性がある変換** — `TryFrom` / `TryInto` / `FromStr`（例: `i64` → `i32`）
3. **参照の軽量変換** — `AsRef` / `Deref`（コピーなし、参照だけ変換）

まず全体像を把握し、個別パターンを見ていきましょう。

### 変換トレイト全体像

```
変換は必ず成功する？
├── YES → From / Into（絶対失敗しない変換）
│         例: i32 → i64, String → Vec<u8>
└── NO  → TryFrom / TryInto（失敗するかもしれない変換。Result を返す）
          例: i64 → i32（オーバーフローの可能性）

文字列からパースしたい？
└── FromStr トレイト → .parse() メソッドで使う
    例: "42".parse::<i32>()

数値型同士をサッと変換したい？
├── 安全に → .try_into()（Result を返す）
└── 手軽に → as キャスト（オーバーフロー時に値が壊れる可能性あり）
```

| トレイト                    | 失敗する？ | 主な用途                                   | 代表例                          |
| --------------------------- | ---------- | ------------------------------------------ | ------------------------------- |
| `From<T>` / `Into<T>`       | しない     | 型 A → 型 B の確実な変換                   | `String::from("hi")`, `.into()` |
| `TryFrom<T>` / `TryInto<T>` | する       | 失敗する可能性がある変換（Result を返す）  | `u8::try_from(256_i32)` → Err   |
| `FromStr`                   | する       | 文字列 → 任意の型へのパース                | `"42".parse::<i32>()`           |
| `AsRef<T>`                  | しない     | 参照の軽量変換（コピーなし）               | `fn f(s: impl AsRef<str>)`      |
| `Display`                   | しない     | 任意の型 → 文字列（`.to_string()` の裏側） | `format!("{}", value)`          |

> **ルール**: `From<A> for B` を実装すれば `Into<B> for A` は**自動で付く**。`TryFrom` も同様。
> つまり `From` だけ実装すれば OK。

### 文字列 → 数値: `parse()`

`parse()` は `FromStr` トレイトを利用して文字列を任意の型に変換します。Rust で文字列から数値に変換する**標準的な（ほぼ唯一の）方法**です。

```rust
// 基本パターン — Turbofish で変換先の型を指定
let n = "42".parse::<i32>().unwrap();     // → 42_i32
let f = "3.14".parse::<f64>().unwrap();   // → 3.14_f64
let b = "true".parse::<bool>().unwrap();  // → true

// 型注釈でも同じ（Turbofish の代わり）
let n: i32 = "42".parse().unwrap();       // → 42_i32
```

#### エラーハンドリング

`parse()` は `Result<T, T::Err>` を返すので、失敗を安全に扱えます。

```rust
// unwrap() — 失敗時に panic（テストや確実に成功する場面向け）
let n = "42".parse::<i32>().unwrap();

// ? 演算子 — 失敗時にエラーを呼び出し元に伝播
let n: i32 = user_input.parse()
    .map_err(|_| AppError::BadRequest("数値を入力してください".to_string()))?;

// unwrap_or() — 失敗時にデフォルト値
let n = "abc".parse::<i32>().unwrap_or(0);  // → 0（パース失敗）
```

#### parse() できる主な型

| 型       | 入力例     | 結果           | 備考                               |
| -------- | ---------- | -------------- | ---------------------------------- |
| `i32`    | `"42"`     | `Ok(42)`       | 整数                               |
| `i64`    | `"-100"`   | `Ok(-100)`     | 長整数                             |
| `f64`    | `"3.14"`   | `Ok(3.14)`     | 浮動小数点                         |
| `bool`   | `"true"`   | `Ok(true)`     | `"true"` / `"false"` のみ          |
| `Uuid`   | `"550e.."` | `Ok(Uuid(..))` | `uuid` クレートが `FromStr` を実装 |
| `IpAddr` | `"::1"`    | `Ok(::1)`      | 標準ライブラリ                     |

### 数値 → 文字列: `to_string()` / `format!()`

```rust
// to_string() — Display トレイトの実装を利用
let s = 42.to_string();          // → "42"
let s = 3.14_f64.to_string();   // → "3.14"
let s = true.to_string();       // → "true"

// format!() — 表示フォーマットを制御したい場合
let s = format!("{:.2}", 3.14159);  // → "3.14"（小数点以下2桁）
let s = format!("{:05}", 42);       // → "00042"（ゼロ埋め5桁）
let s = format!("{:#X}", 255);      // → "0xFF"（16進数表記）
```

> `to_string()` は内部で `Display` トレイトの `fmt()` を呼んでいます。自分の構造体に `to_string()` を使いたい場合は `Display` を実装します。

### 数値型同士の変換: `as` vs `try_into()`

#### `as` キャスト — 手軽だが注意が必要

```rust
// handlers/attachments.rs — usize → i64
let file_size = data.len() as i64;
// data.len(): usize（メモリ上のバイト数。例: 1048576）
// as i64: usize → i64 にキャスト。DB カラムが BIGINT（i64）のため変換が必要
// → file_size: i64（例: 1048576）

// ⚠️ as はオーバーフローしても panic しない（値が静かに切り詰められる）
let x: i32 = 256;
let y: u8 = x as u8;  // → 0（256 は u8 の範囲外 → サイレントに壊れる！）
```

#### `try_into()` — 安全な変換

```rust
use std::convert::TryInto;  // 注: Rust 2021 edition 以降では prelude に含まれるため、この use 文は省略可能です

// 安全に変換したい場合:
let file_size: i64 = data.len()  // usize
    .try_into()                   // → Result<i64, TryFromIntError>（変換できなければ Err）
    .expect("ファイルサイズが大きすぎます"); // → i64（Err なら panic で明示的にクラッシュ）
```

#### 使い分けガイド

| 場面                                     | 方法                  | 理由                                             |
| ---------------------------------------- | --------------------- | ------------------------------------------------ |
| 小さい型 → 大きい型（`i32` → `i64`）     | `.into()`             | 絶対に失敗しない（`From` が実装済み）            |
| 大きい型 → 小さい型（`i64` → `i32`）     | `.try_into()`         | オーバーフローの可能性がある                     |
| DB カラム型に合わせる（`usize` → `i64`） | `as` or `.try_into()` | 値の範囲が確実なら `as`、不確実なら `try_into()` |
| `f64` → `i32`（小数点切り捨て）          | `as`                  | 意図的な切り捨て（`try_into()` は未対応）        |

```rust
// From/Into — 安全な拡大変換（i32 → i64 は絶対成功）
let big: i64 = 42_i32.into();       // ✅ From<i32> for i64 が標準実装済み

// TryInto — 安全な縮小変換（i64 → i32 は失敗するかも）
let small: i32 = 100_i64.try_into().unwrap();  // ✅ 100 は i32 に収まる
let fail: Result<i32, _> = (i64::MAX).try_into(); // Err（i32 に収まらない）
```

### From / Into — カスタム型の変換

`From` トレイトは自分で定義した型同士の変換にも使えます。このプロジェクトでは DB 行 → API レスポンスの変換で多用しています。

```rust
// models/ticket.rs — DB 行 → API レスポンス構造体への変換
impl From<TicketWithCategoryRow> for TicketWithCategory {
    fn from(row: TicketWithCategoryRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            category_name: row.category_name,
            // ...
        }
    }
}

// 使う側 — .into() で変換（From を実装すると自動で使える）
let ticket: TicketWithCategory = row.into();

// イテレータで一括変換
let tickets: Vec<TicketWithCategory> = rows
    .into_iter()
    .map(Into::into)  // |row| row.into() の省略形
    .collect();
```

> **詳細**: 第9章 From トレイトと型変換、第7章 モデルとデータベース を参照。

### TryFrom / TryInto — 失敗する可能性がある変換

`From` の「失敗するかもしれない」版です。`Result` を返すのでエラーハンドリングが必須になります。

```rust
use std::convert::TryFrom;  // 注: Rust 2021 edition 以降では prelude に含まれるため、この use 文は省略可能です

// 例: 正の数だけを受け付ける型
struct PositiveNumber(i32);

impl TryFrom<i32> for PositiveNumber {
    type Error = String;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        if value > 0 {
            Ok(PositiveNumber(value))
        } else {
            Err(format!("{} は正の数ではありません", value))
        }
    }
}

// 使う側
let pos = PositiveNumber::try_from(42);    // → Ok(PositiveNumber(42))
let neg = PositiveNumber::try_from(-1);    // → Err("-1 は正の数ではありません")

// try_into() でも同じ（TryFrom を実装すると自動で使える）
let pos: Result<PositiveNumber, _> = 42.try_into();
```

### AsRef — 参照の軽量変換

`AsRef<T>` は「この型を `&T` として**借りられる**」ことを示します。データのコピーは発生しません。関数の引数を柔軟にしたいときに使います。

```rust
// AsRef<str> を使うと、&str でも String でも受け取れる
fn print_message(msg: impl AsRef<str>) {
    println!("{}", msg.as_ref());
}

print_message("hello");                    // &str → OK
print_message(String::from("hello"));      // String → OK
print_message(&String::from("hello"));     // &String → OK
```

### Deref 強制 — Rust が自動でやってくれる変換

Rust は一部の型変換を**暗黙的に**行います。これを **Deref 強制**（deref coercion）と呼びます。

```rust
fn greet(name: &str) {
    println!("Hello, {name}!");
}

let s = String::from("Rust");
greet(&s);  // &String → &str に自動変換（Deref 強制）
// greet(s.as_str()) と書く必要はない
```

| 変換元    | 変換先 | 備考                                                      |
| --------- | ------ | --------------------------------------------------------- |
| `&String` | `&str` | 最も頻出。関数に `&str` を要求されたら `&my_string` で OK |
| `&Vec<T>` | `&[T]` | スライスとして渡せる                                      |
| `&Box<T>` | `&T`   | Box の中身への参照                                        |
| `&Arc<T>` | `&T`   | Arc の中身への参照                                        |

### バイト列の変換

Web API やファイル操作で頻出するバイト列（`Vec<u8>`）と文字列の相互変換です。

```rust
// String → Vec<u8>（UTF-8 バイト列）
let bytes: Vec<u8> = "hello".to_string().into_bytes();  // → [104, 101, 108, 108, 111]

// Vec<u8> → String（UTF-8 として解釈。不正なバイト列なら Err）
let text = String::from_utf8(bytes).unwrap();  // → "hello"

// Vec<u8> → String（不正な部分を � に置換。絶対に失敗しない）
let text = String::from_utf8_lossy(&bytes);    // → Cow<str>

// Bytes（axum/hyper） → Vec<u8>
let data: Vec<u8> = field.bytes().await?.to_vec();
```

---

## 知っておくと便利な小技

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
| 文字列を数値に変換したい               | `.parse::<i32>()`                                | [6. 型変換](#6-型変換チートシート)        |
| 数値を文字列に変換したい               | `.to_string()` / `format!()`                     | [6. 型変換](#6-型変換チートシート)        |
| 数値型を安全に変換したい               | `.try_into()`                                    | [6. 型変換](#6-型変換チートシート)        |
| 自作の型同士を変換したい               | `From<A> for B` → `.into()`                      | [6. 型変換](#6-型変換チートシート)        |
| &str でも String でも受け取りたい      | `impl AsRef<str>`                                | [6. 型変換](#6-型変換チートシート)        |
| バイト列と文字列を変換したい           | `String::from_utf8()` / `.into_bytes()`          | [6. 型変換](#6-型変換チートシート)        |

### 小技

| やりたいこと                         | パターン                    | 参照                            |
| ------------------------------------ | --------------------------- | ------------------------------- |
| エラーを意図的に無視したい           | `let _ = ...`               | [小技](#知っておくと便利な小技) |
| クロージャを省略したい               | `Into::into` / `.map(Json)` | [小技](#知っておくと便利な小技) |
| 所有権を渡さずにパターンマッチしたい | `if let Some(ref v)`        | [小技](#知っておくと便利な小技) |

---

## Evidence（参考公式ドキュメント）

> **std::iter::Iterator** — "An interface for dealing with iterators."
> https://doc.rust-lang.org/std/iter/trait.Iterator.html

> **std::option::Option** — "Type Option represents an optional value."
> https://doc.rust-lang.org/std/option/enum.Option.html

> **std::convert::From** — "Used to do value-to-value conversions while consuming the input value."
> https://doc.rust-lang.org/std/convert/trait.From.html

> **std::convert::TryFrom** — "Simple and safe type conversions that may fail in a controlled way."
> https://doc.rust-lang.org/std/convert/trait.TryFrom.html

> **std::str::FromStr** — "Parse a value from a string."
> https://doc.rust-lang.org/std/str/trait.FromStr.html

> **std::convert::AsRef** — "Used to do a cheap reference-to-reference conversion."
> https://doc.rust-lang.org/std/convert/trait.AsRef.html
