# ライブラリ逆引き — serde・sqlx・reqwest・chrono・UUID

**目的**: Axum API 開発で使う主要クレート（serde・sqlx・reqwest・chrono・uuid）のパターンを逆引きで参照する

---

> **Rust の基礎概念**（所有権、トレイト、Arc 等）は 第9章「所有権・借用を理解したい」 を参照してください。
> **Axum 固有のパターン**（State, Extractor, エラーハンドリング等）は 第4章「ハンドラーを実装したい」 を参照してください。

---

## 目次

1. [serde 属性チートシート](#1-serde-属性チートシート)
2. [sqlx クエリパターン集](#2-sqlx-クエリパターン集)
3. [HTTP レスポンス構築パターン](#3-http-レスポンス構築パターン)
4. [reqwest HTTP クライアントパターン](#4-reqwest-http-クライアントパターン)
5. [環境変数・設定・ログ](#5-環境変数設定ログ)
6. [chrono・UUID パターン](#6-chronouuid-パターン)
- [逆引き索引](#逆引き索引)

---

## 1. serde 属性チートシート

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

> 深い解説は 第4章 JSON デシリアライズ を参照。

---

## 2. sqlx クエリパターン集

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
// （このプロジェクトでは ENUM 型の derive を使わず ::text でキャストする方式を採用しています）
"SELECT t.status::text, t.priority::text FROM helpdesk.ticket t"
// → Rust 側: status: String（"open"）, priority: String（"high"）

// WHERE 側: Rust の String → ::enum_type でキャストして ENUM と比較
"WHERE t.status = $1::helpdesk.ticket_status"
// → $1 に bind した "open"（String）を helpdesk.ticket_status ENUM に変換して比較
```

---

## 3. HTTP レスポンス構築パターン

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

> 深い解説は 第4章 レスポンス型の使い分け を参照。

---

## 4. reqwest HTTP クライアントパターン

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

> **注意**: 以下のコード例は本プロジェクトの Azure API 呼び出しですが、`reqwest` のパターン自体は汎用的です。`.post()` / `.header()` / `.json()` / `.send().await` のチェーンは、どの REST API を呼び出す場合でも同じ構造になります。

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

## 5. 環境変数・設定・ログ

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

## 6. chrono・UUID パターン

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

## 逆引き索引

「こういうことがしたい」から探せる索引です。

### API 開発パターン

| やりたいこと                               | パターン                                            | 参照                                                 |
| ------------------------------------------ | --------------------------------------------------- | ---------------------------------------------------- |
| JSON フィールド名を camelCase にしたい     | `#[serde(rename_all = "camelCase")]`                | [1. serde](#1-serde-属性チートシート)                |
| None フィールドをレスポンスから省略したい  | `#[serde(skip_serializing_if = "Option::is_none")]` | [1. serde](#1-serde-属性チートシート)                |
| 部分更新で「未送信」と「null」を区別したい | `Option<Option<T>>`                                 | [1. serde](#1-serde-属性チートシート)                |
| DB から1行を構造体で取得したい             | `query_as::<_, T>().fetch_one()`                    | [2. sqlx](#2-sqlx-クエリパターン集)                  |
| DB の行数を数えたい                        | `query_scalar::<_, i64>("SELECT COUNT(*)")`         | [2. sqlx](#2-sqlx-クエリパターン集)                  |
| 条件付き WHERE 句を組み立てたい            | 動的 SQL + 条件付き bind                            | [2. sqlx](#2-sqlx-クエリパターン集)                  |
| ファイルダウンロードのレスポンスを返したい | `Response::builder()` + ヘッダー                    | [3. HTTP レスポンス](#3-http-レスポンス構築パターン) |
| 構造体なしで JSON を構築したい             | `serde_json::json!()`                               | [3. HTTP レスポンス](#3-http-レスポンス構築パターン) |
| 外部 API を呼び出したい                    | `reqwest::Client` + `.send().await`                 | [4. reqwest](#4-reqwest-http-クライアントパターン)   |
| 環境変数から設定を読み込みたい             | `env::var()` + expect / ok / parse                  | [5. 設定・ログ](#5-環境変数設定ログ)                 |
| HTTP リクエストを自動でログしたい          | `TraceLayer::new_for_http()`                        | [5. 設定・ログ](#5-環境変数設定ログ)                 |
| UTC タイムスタンプを JSON で返したい       | `DateTime<Utc>` + serde                             | [6. chrono・UUID](#6-chronouuid-パターン)            |
| ランダム UUID を生成したい                 | `Uuid::new_v4()`                                    | [6. chrono・UUID](#6-chronouuid-パターン)            |

---

## Evidence（参考公式ドキュメント）

> **serde** — "Serde is a framework for serializing and deserializing Rust data structures efficiently and generically."
> https://serde.rs/

> **serde フィールド属性** — "Attributes used on fields of a struct or enum variant."
> https://serde.rs/field-attrs.html

> **sqlx** — "SQLx is an async, pure Rust SQL crate featuring compile-time checked queries without a DSL."
> https://github.com/launchbadge/sqlx

> **reqwest** — "An ergonomic, batteries-included HTTP Client for Rust."
> https://docs.rs/reqwest/latest/reqwest/

> **chrono** — "Date and time library for Rust."
> https://docs.rs/chrono/latest/chrono/

> **uuid** — "Generate and parse UUIDs."
> https://docs.rs/uuid/latest/uuid/
