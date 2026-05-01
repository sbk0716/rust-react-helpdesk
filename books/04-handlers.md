# ハンドラーを実装したい — Extractor・JSON・Multipart

**目的**: Axum ハンドラーの引数（Extractor）・戻り値（IntoResponse）・非同期処理・ファイルアップロードの実装パターンを身につける

> 第 3 章でルーティングの全体像を定義しました。本章では、各ルートに紐づくハンドラーの実装パターンを解説します。

---

## Axum ハンドラーの引数と戻り値の仕組み

### Extractor（引数）のルール

Axum はハンドラーの **引数の型** を見て、リクエストから自動的にデータを取り出します。これを **Extractor（エクストラクタ）** と呼びます。

```mermaid
flowchart LR
    subgraph "HTTPリクエスト"
        URL["URL: /api/tickets/abc-123?page=2"]
        Headers["Headers"]
        Body["Body: {title: ...}"]
    end

    subgraph "Axum Extractors"
        State_["State(state)"]
        Path_["Path(id)"]
        Query_["Query(params)"]
        Json_["Json(body)"]
    end

    subgraph "ハンドラーが受け取る値"
        AppState_["Arc&lt;AppState&gt;"]
        Uuid_["Uuid: abc-123"]
        Params_["ListTicketsParams { page: 2 }"]
        Req_["CreateTicketRequest { title: ... }"]
    end

    URL -->|"パス部分"| Path_
    URL -->|"?以降"| Query_
    Body -->|"JSON本文"| Json_
    Headers -->|"内部State"| State_

    State_ -->|"変換"| AppState_
    Path_ -->|"変換"| Uuid_
    Query_ -->|"変換"| Params_
    Json_ -->|"変換"| Req_
```

### Extractor の引数順序に注意

```rust
// ✅ 正しい順序: リクエストボディを消費する Extractor は最後
pub async fn create(
    State(state): State<SharedState>,       // ← ボディを消費しない
    Path(ticket_id): Path<Uuid>,            // ← ボディを消費しない
    Json(body): Json<CreateTicketRequest>,   // ← ボディを消費する → 最後！
) -> Result<(StatusCode, Json<TicketDetail>), AppError> { ... }

// ❌ 悪い例: ボディ消費 Extractor が最後でない
pub async fn create(
    Json(body): Json<CreateTicketRequest>,   // ← ボディを先に消費してしまう
    State(state): State<SharedState>,        // ← State は FromRequestParts なので問題ないが…
    Path(id): Path<Uuid>,                    // ← Path も問題ないが、Json が最後でない設計は混乱の元
) -> ... { ... }
```

> **ルール**: `Json`, `Multipart` など **リクエストボディ全体を消費する Extractor は引数の最後** に置く。
> `State`, `Path`, `Query`, `Headers` はどの順序でもOK。

### 戻り値の仕組み — IntoResponse トレイト

ハンドラーの戻り値は `IntoResponse` トレイトを実装していれば何でもOK:

```rust
// パターン1: 単純な JSON レスポンス（200 OK）
async fn list(...) -> Result<Json<Vec<Category>>, AppError> { ... }

// パターン2: ステータスコード付き（201 Created）
async fn create(...) -> Result<(StatusCode, Json<Category>), AppError> { ... }

// パターン3: ステータスコードのみ（204 No Content）
async fn delete(...) -> Result<StatusCode, AppError> { ... }

// パターン4: カスタムレスポンス（ヘッダー付き）
async fn download(...) -> Result<Response, AppError> { ... }
```

---

## async/await — Axum ハンドラーでの注意点

### `.await` 忘れ — 最も多い初心者ミス

```rust
// ❌ .await を忘れると Future が実行されない！
pub async fn bad_handler(State(state): State<SharedState>) -> ... {
    sqlx::query("DELETE FROM helpdesk.ticket WHERE id = $1")
        .bind(id)
        .execute(&state.db);  // ← .await がない！SQLは実行されない！
    // Rust の Future は「遅延評価」→ .await するまで何も起きない
    Ok(StatusCode::NO_CONTENT)
}

// ✅ 正しい書き方（このプロジェクトの handlers/tickets.rs）
pub async fn delete(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    // ...
    sqlx::query("DELETE FROM helpdesk.ticket WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;  // ← .await? で実行 + エラーハンドリング
    Ok(StatusCode::NO_CONTENT)
}
```

> **注意**: コンパイラは `#[warn(unused_must_use)]` で警告を出しますが、見逃しやすいです。

### ブロッキング操作の禁止

Tokio の非同期ランタイムでは、スレッドをブロックする操作は **同じワーカースレッド上の他タスクの処理を遅延させます**。ワーカースレッドは CPU コア数分しかないため、ブロッキングが続くとサーバー全体のスループットが低下します。

```rust
// ❌ やってはいけない — スレッドがブロックされる
pub async fn bad_handler() -> &'static str {
    std::thread::sleep(std::time::Duration::from_secs(5));
    //    ↑ スレッド全体が5秒間停止！他のリクエストも処理できない
    "done"
}

// ✅ 正しい書き方 — 非同期スリープ
pub async fn good_handler() -> &'static str {
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    //    ↑ このタスクだけが5秒待機。スレッドは他のリクエストを処理できる
    "done"
}
```

### ブロッキング → 非同期 対応表

Axum ハンドラー内で使うべき非同期版 API の対応表です。

| ブロッキング（使ってはいけない） | 非同期（こちらを使う）                           |
| ---------------------------------- | -------------------------------------------------- |
| `std::thread::sleep()`             | `tokio::time::sleep().await`                       |
| `std::fs::read()`                  | `tokio::fs::read().await`                          |
| `std::fs::write()`                 | `tokio::fs::write().await`                         |
| `std::net::TcpStream`              | `tokio::net::TcpStream`                            |
| `reqwest::blocking::get()`         | `reqwest::get().await`（このプロジェクトで使用中） |

### `spawn_blocking` — どうしてもブロッキング操作が必要な場合

```rust
// CPU負荷の高い処理やブロッキングAPIを使う必要がある場合
pub async fn heavy_computation(State(state): State<SharedState>) -> ... {
    let result = tokio::task::spawn_blocking(move || {
        // ここではブロッキング操作OK（別スレッドプールで実行される）
        expensive_cpu_bound_operation()
    }).await.map_err(|e| AppError::Internal(format!("タスクエラー: {e}")))?;
    Ok(Json(result))
}
```

---

## tokio::spawn と Arc::clone → move パターン

### なぜ `move` が必要なのか？

`tokio::spawn` で作成した非同期タスクは、元のハンドラーとは **独立して** 実行されます。ハンドラーが終了しても spawn されたタスクは動き続ける可能性があるため、参照ではなく **所有権を持つデータ** が必要です。

```mermaid
sequenceDiagram
    participant Handler as ハンドラー
    participant Spawn as spawn されたタスク

    Handler->>Handler: Arc::clone(&state)
    Handler->>Spawn: move で state を渡す
    Handler-->>Handler: ハンドラー終了（レスポンス返却）

    Note over Handler: ハンドラーは終了済み

    Spawn->>Spawn: state.db で DB 操作
    Spawn->>Spawn: タスク完了
    Note over Spawn: state がドロップされる<br/>（Arc の参照カウント -1）
```

### Arc::clone → move パターン

> **注意**: 以下は教育的な例です。本プロジェクトではバックグラウンドタスクは使用していませんが、実務では頻出するパターンです。

```rust
// このプロジェクトでの使用例（仮にバックグラウンドタスクが必要な場合）
pub async fn create_with_notification(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // チケット作成（同期的に実行）
    let detail = create_ticket(&state, body).await?;

    // バックグラウンドで通知を送信（レスポンスを待たない）
    let state_for_task = Arc::clone(&state);  // ① Arc の参照カウント +1
    let ticket_id = detail.id;
    tokio::spawn(async move {                 // ② move で所有権を移動
        // state_for_task は move された owned 型 → 'static を満たす
        if let Err(e) = send_notification(&state_for_task, ticket_id).await {
            tracing::error!("通知送信失敗: {e}");
        }
        // ③ タスク終了時に state_for_task がドロップ → 参照カウント -1
    });

    Ok((StatusCode::CREATED, Json(detail)))
}
```

### よくある間違い

```rust
// ❌ Arc::clone せずに参照を move しようとする
pub async fn bad_example(State(state): State<SharedState>) -> ... {
    tokio::spawn(async move {
        state.db.fetch_one(...).await  // ← state の所有権がここに移動
    });
    // ❌ state はもう使えない！
    state.db.fetch_one(...).await  // コンパイルエラー
}

// ✅ Arc::clone してから move
pub async fn good_example(State(state): State<SharedState>) -> ... {
    let state_clone = Arc::clone(&state);  // clone は O(1) — 参照カウント +1 だけ
    tokio::spawn(async move {
        state_clone.db.fetch_one(...).await  // ← clone した方を使う
    });
    // ✅ 元の state はまだ使える
    state.db.fetch_one(...).await
}
```

---

## ハンドラーが Handler トレイトを満たさないエラー

### このエラーに遭遇するとき

Axum のハンドラーは `Handler` トレイトを実装している必要があります。このトレイトは自動実装されますが、いくつかの条件を満たさないとコンパイルエラーになります。エラーメッセージが非常に読みにくいため、原因と対処法を知っておくことが重要です。

### 原因一覧と対処法

ハンドラーが `Handler` トレイトを満たさない主な原因と対処法の一覧です。

| #   | 原因                              | エラーの兆候                               | 対処法                                                                     |
| --- | --------------------------------- | ------------------------------------------ | -------------------------------------------------------------------------- |
| 1   | `async fn` でない                 | `Handler` trait not satisfied              | `async fn` に変更                                                          |
| 2   | ボディ消費 Extractor が最後でない | `Handler` trait not satisfied              | `Json` / `Multipart` を引数の最後に移動                                    |
| 3   | 戻り値が `IntoResponse` を未実装  | `IntoResponse` is not implemented          | `IntoResponse` を実装、または `Result<impl IntoResponse, AppError>` を使用 |
| 4   | 引数が 16 個を超えている          | `Handler` trait not satisfied              | Extractor をまとめる（カスタム構造体に複数フィールドを入れる）             |
| 5   | State の型が Router と不一致      | mismatched types / `Handler` not satisfied | `Router<SharedState>` と `State<SharedState>` を一致させる                 |

### `#[debug_handler]` で原因を特定する

```rust
// 通常のエラーメッセージ（非常に読みにくい）:
// error[E0277]: the trait bound `fn(...) -> ...: Handler<_, _>` is not satisfied

// #[debug_handler] を付けると具体的な原因が表示される:
// axum 0.8 では re-export されているため、axum-macros を別途追加せず使える
#[axum::debug_handler]
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // ...
}
// → "argument #2 must implement `FromRequestParts`" のような分かりやすいエラーに
```

> **Tip**: 開発中は全ハンドラーに `#[axum::debug_handler]` を付けておくと、エラーの原因が分かりやすくなります。パフォーマンスへの影響はありません（コンパイル時のみ）。

---

## JSON デシリアライズのエラー処理

### よくある問題

クライアントが JSON を送信するとき、以下の問題で Axum がデフォルトでは分かりにくいエラーを返します。

| 問題                      | クライアント側の原因                            | Axum のデフォルト動作      |
| ------------------------- | ----------------------------------------------- | -------------------------- |
| Content-Type ヘッダー不足 | `Content-Type: application/json` を付けていない | 415 Unsupported Media Type |
| JSON 構文エラー           | `{title: "..."}` （キーが文字列でない）         | 422 Unprocessable Entity   |
| 必須フィールド不足        | `{"description": "..."}` （title がない）       | 422 Unprocessable Entity   |
| 型不一致                  | `{"title": 123}` （文字列のはずが数値）         | 422 Unprocessable Entity   |

### このプロジェクトでの JSON 受信パターン

```rust
// handlers/tickets.rs — JSON ボディを受け取る
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,  // ← Axum が自動デシリアライズ
    //                ↑ serde の Deserialize を使って JSON → 構造体に変換
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // ここに到達した時点で body は有効な CreateTicketRequest
    // デシリアライズに失敗した場合はここに到達しない（422 が返される）
    if body.title.is_empty() {
        return Err(AppError::BadRequest("タイトルは必須です".to_string()));
    }
    // ...
}
```

```rust
// models/ticket.rs — リクエスト構造体の定義
#[derive(Deserialize)]
pub struct CreateTicketRequest {
    pub title: String,               // ← 必須フィールド（JSON に必ず含む）
    pub description: Option<String>,  // ← Option → JSON に含まなくてもOK
    pub priority: Option<String>,     // ← Option → デフォルト値は handlers 側で処理
    pub category_id: Option<Uuid>,    // ← Option → カテゴリなしも許可
}
```

### serde の便利な属性

```rust
#[derive(Deserialize)]
pub struct CreateTicketRequest {
    pub title: String,

    // #[serde(default)] → JSON に含まれない場合はデフォルト値（空文字列）
    #[serde(default)]
    pub description: String,

    // #[serde(rename = "categoryId")] → JSON では camelCase、Rust では snake_case
    #[serde(rename = "categoryId")]
    pub category_id: Option<Uuid>,

    // #[serde(deny_unknown_fields)] → 未知のフィールドがあるとエラー
    // ↑ 構造体レベルの属性として #[derive(Deserialize)] の下に付ける
}
```

### Option\<Option\<T\>\> パターン — 「未送信」と「null送信」の区別

```rust
// models/ticket.rs の UpdateTicketRequest
#[derive(Deserialize)]
pub struct UpdateTicketRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,

    // Option<Option<Uuid>> パターン:
    // JSON にフィールドなし      → None       → category_id を変更しない
    // "category_id": null         → Some(None)  → category_id を NULL にセット
    // "category_id": "uuid..."    → Some(Some(uuid)) → 新しい値にセット
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub category_id: Option<Option<Uuid>>,
}
```

> **`deserialize_optional_field` の実装**: この関数は `backend/src/models/ticket.rs` で定義されています。JSON フィールドが存在しない場合は `None`（変更なし）、`null` の場合は `Some(None)`（NULL にセット）、値がある場合は `Some(Some(value))` を返すカスタムデシリアライザです。
>
> ```rust
> fn deserialize_optional_field<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
> where
>     T: Deserialize<'de>,
>     D: serde::Deserializer<'de>,
> {
>     Ok(Some(Option::deserialize(deserializer)?))
> }
> ```

---

## Multipart ファイルアップロードの注意点

### 基本ルール

Multipart アップロードを実装する際に守るべき 3 つのルールです。

```mermaid
flowchart TD
    Start["Multipart アップロードを実装"] -->|"Step 1"| R1["ルール1: Multipart は<br/>引数の最後に置く"]
    R1 -->|"Step 2"| R2["ルール2: フィールドは<br/>while let Some で逐次読み取り"]
    R2 -->|"Step 3"| R3["ルール3: ファイルサイズ制限を<br/>DefaultBodyLimit で設定"]

    R1 -->|"具体例"| Example1["upload_to_ticket(<br/>  State(state),<br/>  Path(ticket_id),<br/>  multipart  ← 最後！<br/>)"]

    R2 -->|"具体例"| Example2["while let Some(field) =<br/>  multipart.next_field().await? {<br/>  if field.name() == Some(&quot;file&quot;) {<br/>    ...<br/>  }<br/>}"]

```

### このプロジェクトの実装（handlers/attachments.rs）

```rust
// ① ハンドラーの引数順序 — Multipart は必ず最後
pub async fn upload_to_ticket(
    State(state): State<SharedState>,   // ← ボディを消費しない
    Path(ticket_id): Path<Uuid>,        // ← ボディを消費しない
    multipart: Multipart,               // ← ボディ全体を消費 → 最後！
) -> Result<(StatusCode, Json<Attachment>), AppError> {
    // ...
}

// ② extract_file ヘルパー — フィールドの逐次読み取り
async fn extract_file(mut multipart: Multipart) -> Result<(String, String, Vec<u8>), AppError> {
    //                     ↑ mut が必要（next_field() が内部状態を変更するため）

    // Multipart のフィールドは「ストリーム」→ 一度読んだら戻れない
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart エラー: {e}")))?
    {
        // フィールド名で "file" を探す
        if field.name() == Some("file") {
            let file_name = field
                .file_name()
                .unwrap_or("unknown")  // ← ファイル名がない場合のデフォルト
                .to_string();          // ← &str → String（所有権を得る）
            let content_type = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            let data = field
                .bytes()
                .await                 // ← ファイルの全バイトを読み取り
                .map_err(|e| AppError::BadRequest(format!("ファイル読み取りエラー: {e}")))?
                .to_vec();             // ← Bytes → Vec<u8>（所有権を得る）

            return Ok((file_name, content_type, data));
        }
    }

    Err(AppError::BadRequest(
        "ファイルが見つかりません。'file' フィールドでアップロードしてください".to_string(),
    ))
}
```

### 注意点まとめ

Multipart 実装で特に注意すべきポイントの一覧です。

| ポイント                               | 説明                                                                                  |
| -------------------------------------- | ------------------------------------------------------------------------------------- |
| `mut multipart`                        | `next_field()` は `&mut self` を要求 — 内部状態（読み取り位置）が変わるため           |
| `field.bytes().await`                  | ファイルデータを **全てメモリに読み込む** — 大きいファイルに注意                      |
| `unwrap_or("unknown")`                 | ファイル名が取れない場合のフォールバック — `unwrap()` ではなく安全な代替を使う        |
| `.to_string()`                         | `&str`（借用）→ `String`（所有）への変換 — `field` はループ内でドロップされるため必要 |
| タプル `Path((ticket_id, comment_id))` | 複数のパスパラメータをタプルで受け取る（`upload_to_comment`）                         |

### ファイルサイズ制限

```rust
// routes/tickets.rs でサイズ制限を設定
use axum::extract::DefaultBodyLimit;

Router::new()
    .route("/", post(upload_to_ticket))
    .layer(DefaultBodyLimit::max(10 * 1024 * 1024))  // 10MB
```

---

## レスポンス型の使い分け

### このプロジェクトで使われている4つのパターン

ハンドラーの戻り値型とその使用場面の対応表です。

| パターン                                  | 使用場面                    | このプロジェクトの例               |
| ----------------------------------------- | --------------------------- | ---------------------------------- |
| `Result<Json<T>, AppError>`               | JSON レスポンス（200 OK）   | `list`, `get`                      |
| `Result<(StatusCode, Json<T>), AppError>` | JSON + ステータスコード指定 | `create`（201 Created）            |
| `Result<StatusCode, AppError>`            | ボディなしレスポンス        | `delete`（204 No Content）         |
| `Result<Response, AppError>`              | カスタムレスポンス          | `download`（ファイルダウンロード） |

### 具体例 — このプロジェクトのハンドラー

```rust
// パターン1: JSON レスポンス（ステータスコードは自動的に 200）
// handlers/tickets.rs
pub async fn list(...) -> Result<Json<PaginatedResponse<TicketWithCategory>>, AppError> {
    // ...
    Ok(Json(PaginatedResponse { data, total, page, per_page, total_pages }))
}

// パターン2: タプルでステータスコードを指定（201 Created）
// handlers/tickets.rs
pub async fn create(...) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // ...
    Ok((StatusCode::CREATED, Json(detail)))
    //  ↑ タプルの第1要素がステータスコード
}

// パターン3: ボディなし（204 No Content）
// handlers/tickets.rs
pub async fn delete(...) -> Result<StatusCode, AppError> {
    // ...
    Ok(StatusCode::NO_CONTENT)
    // ↑ StatusCode 単体も IntoResponse を実装している
}

// パターン4: カスタムレスポンス（ファイルダウンロード）
// handlers/attachments.rs
pub async fn download(...) -> Result<Response, AppError> {
    // ...
    let response = Response::builder()
        .header(header::CONTENT_TYPE, &attachment.content_type)
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", attachment.file_name))
        .body(Body::from(data))
        .map_err(|e| AppError::Internal(format!("レスポンス構築エラー: {e}")))?;
    Ok(response)
}
```

### 分岐で型が異なる場合 — `.into_response()` の活用

```rust
// ❌ if/else の各ブランチで戻り値の型が異なるとコンパイルエラー
pub async fn maybe_json(...) -> impl IntoResponse {
    if condition {
        Json(data)            // ← Json<T> 型
    } else {
        StatusCode::NOT_FOUND // ← StatusCode 型 — 型が違う！
    }
}

// ✅ .into_response() で統一する
pub async fn maybe_json(...) -> Response {
    if condition {
        Json(data).into_response()            // ← Response 型に変換
    } else {
        StatusCode::NOT_FOUND.into_response() // ← Response 型に変換
    }
}
```

### ヘッダーを追加する方法

```rust
// タプルでヘッダーを追加（IntoResponse の組み合わせ）
use axum::http::HeaderMap;

pub async fn with_custom_header(...) -> (HeaderMap, Json<T>) {
    let mut headers = HeaderMap::new();
    headers.insert("X-Custom-Header", "value".parse().unwrap());
    (headers, Json(data))
    // ↑ (HeaderMap, Json) タプルも IntoResponse を実装
}

// 3要素タプル: ステータスコード + ヘッダー + ボディ
pub async fn full_response(...) -> (StatusCode, HeaderMap, Json<T>) {
    (StatusCode::CREATED, headers, Json(data))
}
```

---

## クイックリファレンス

### Extractor の順序

ハンドラーの引数は以下の順序で並べる:

1. `State(state)` — いつでもOK
2. `Path(id)` — いつでもOK
3. `Query(params)` — いつでもOK
4. **`Json(body)` / `Multipart`** — **必ず最後！**

> **理由**: `Json` / `Multipart` はリクエストボディを消費する。先に書くと後の Extractor がボディを読めなくなる。

### async/await の注意点

- `.await` を忘れない（Future は遅延評価 — 呼んだだけでは実行されない）
- `std` のブロッキング操作を使わない:

| NG（ブロッキング）        | OK（非同期）                           |
| ------------------------- | -------------------------------------- |
| `std::thread::sleep`      | `tokio::time::sleep`                   |
| `std::fs::read`           | `tokio::fs::read`                      |
| CPU重い処理をそのまま実行 | `tokio::task::spawn_blocking` に逃がす |

### レスポンスの型選び

用途に応じた戻り値型の早見表です。

| 用途           | 戻り値型                                  |
| -------------- | ----------------------------------------- |
| JSON（200）    | `Result<Json<T>, AppError>`               |
| JSON + 201     | `Result<(StatusCode, Json<T>), AppError>` |
| ボディなし 204 | `Result<StatusCode, AppError>`            |
| ファイル等     | `Result<Response, AppError>`              |
| 分岐で型が違う | `.into_response()` で `Response` に統一   |

---

## Evidence（参考公式ドキュメント）

> **axum::extract** — "Types and traits for extracting data from requests."
> https://docs.rs/axum/latest/axum/extract/index.html

> **axum::extract::State** — "Extractor for state."
> https://docs.rs/axum/latest/axum/extract/struct.State.html

> **axum::extract::Json** — "JSON Extractor / Response."
> https://docs.rs/axum/latest/axum/struct.Json.html

> **axum::extract::Multipart** — "Extractor that parses multipart/form-data requests."
> https://docs.rs/axum/latest/axum/extract/struct.Multipart.html

> **axum::response::IntoResponse** — "Trait for generating responses."
> https://docs.rs/axum/latest/axum/response/trait.IntoResponse.html

> **axum_macros::debug_handler** — "Generates better error messages when applied to handler functions."
> https://docs.rs/axum-macros/latest/axum_macros/attr.debug_handler.html

> **tokio::task::spawn** — "Spawns a new asynchronous task, returning a JoinHandle for it."
> https://docs.rs/tokio/latest/tokio/task/fn.spawn.html

> **tokio::task::spawn_blocking** — "Runs the provided closure on a thread where blocking is acceptable."
> https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html
