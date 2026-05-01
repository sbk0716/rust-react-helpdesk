# 状態を共有したい — State・DI パターン

**目的**: Axum の State パターンによる依存性注入（DI）を理解し、AppState の設計と Arc/Mutex の使い分けを身につける

> 第 3〜4 章でルーティングとハンドラーの実装を学びました。本章では、全ハンドラーが共有する `AppState` の設計パターンを解説します。

---

## 所有権と借用 — Axum 開発での実践ルール

### 基本ルール（3行で覚える）

```
1. 関数がデータを「消費」する（= 使い切って元の変数が使えなくなる）→ 所有権を渡す（T）
2. 関数がデータを「読むだけ」 → 参照を渡す（&T）
3. 関数がデータを「書き換える」→ 可変参照を渡す（&mut T）
```

> **実務での原則**: まず `&T`（参照）で渡すことを考える。所有権を渡すのは「渡した先でデータを消費する必要がある」場合だけ。

### 判断フローチャート

関数に引数を渡すとき、参照・可変参照・所有権移動のどれを選ぶかの判断フローです。

```mermaid
flowchart TD
    Q1{データを消費するか？} -->|YES| Own["所有権を渡す T"]
    Q1 -->|NO| Q2{データを変更するか？}
    Q2 -->|YES| Mut["可変参照 &mut T"]
    Q2 -->|NO| Ref["不変参照 &T"]
```

**詳細と具体例:**

```
データを消費する？
├── YES → 所有権を渡す（T）— 呼び出し元はその後使えない
│   例: blob_service.upload(data: Vec<u8>) → data は HTTP ボディとして消費
└── NO → データを変更する必要があるか？
    ├── YES → 可変参照を渡す（&mut T）— 同時に1つだけ
    │   例: Multipart の next_field(&mut self) → 内部状態を変更
    └── NO → 不変参照を渡す（&T）— 同時に複数OK
        例: blob_service.download(blob_path: &str) → パスを読むだけ
```

### このプロジェクトの具体例

本プロジェクトのハンドラー・サービスで実際に使われている引数の型と、その選択理由です。

| 関数（ファイル）            | 引数        | 型                      | なぜその型？                                                              |
| --------------------------- | ----------- | ----------------------- | ------------------------------------------------------------------------- |
| `blob_service.upload()`     | `data`      | `Vec<u8>`（所有権）     | Azure SDK の `put_block_blob()` にHTTPボディとして渡す = データを消費する |
| `blob_service.upload()`     | `file_name` | `&str`（参照）          | ファイル名は読むだけ。呼び出し元もその後DBに保存する                      |
| `blob_service.download()`   | `blob_path` | `&str`（参照）          | パス文字列を読むだけ                                                      |
| `ai_service.extract_text()` | `file_data` | `&[u8]`（スライス参照） | バイト列を読み取ってHTTPに渡すだけ（`.to_vec()` でコピーして使う）        |
| `fetch_ticket_detail()`     | `state`     | `&AppState`（参照）     | 共有リソース。所有権を渡すと他のハンドラーが使えなくなる                  |
| `sqlx::query().fetch_one()` | `&state.db` | `&PgPool`（参照）       | プールから接続を「借りる」だけ                                            |

### 「参照」と「所有権移動」の違いを図で理解する

参照渡し（`&T`）と所有権移動（`T`）で、呼び出し後の変数の使用可否がどう変わるかを示す図です。

```mermaid
sequenceDiagram
    participant Handler as ハンドラー
    participant BlobSvc as BlobStorageService

    Note over Handler: 【参照で渡すケース】
    Handler->>BlobSvc: download(&blob_path)
    Note over Handler: blob_path はまだ使える ✓
    Handler->>Handler: DBに blob_path を保存

    Note over Handler: 【所有権を渡すケース】
    Handler->>BlobSvc: upload(data: Vec<u8>)
    Note over Handler: data はもう使えない ✗
    Note over BlobSvc: data を HTTPボディとして送信（消費）
```

> **基礎概念**: Clone と Copy の違い（いつ `.clone()` が必要か）は「第9章 — 所有権・借用を理解したい」を参照してください。

### よくある「所有権エラー」と対処法

```rust
// ❌ コンパイルエラー: data の所有権は upload() に移動済み
let data = field.bytes().await?.to_vec();
blob_service.upload(ticket_id, &file_name, data, &content_type).await?;
let file_size = data.len(); // ← エラー！data はもう使えない

// ✅ 正しい方法: 所有権を渡す前に必要な情報を取得しておく
let data = field.bytes().await?.to_vec();
let file_size = data.len(); // ← 所有権移動の前に取得
blob_service.upload(ticket_id, &file_name, data, &content_type).await?;
```

---

## Arc 判断フローチャート — Axum での使い分け

### なぜ Arc が必要なのか？

Axum は Tokio のスレッドプール上で動作し、各リクエストを **非同期タスク** として処理します。タスクは `.await` の前後で別のスレッドに移動する可能性があるため、複数のタスクから同じデータにアクセスするには、Rust の所有権ルール上、以下のいずれかが必要です:

- データをタスクごとにコピー → メモリの無駄（DB接続プールをコピー？無理）
- **Arc でラップして参照カウント方式で共有** → これが正解

### 判断フローチャート

Axum アプリでデータを共有する際に、Arc が必要かどうかを判断するフローです。

```mermaid
flowchart TD
    Q1{複数ハンドラーで共有？} -->|NO| A1[Arc 不要]
    Q1 -->|YES| Q2{内部に Arc あり？}
    Q2 -->|"YES（clone は参照カウント+1だけ）"| A2[追加の Arc 不要]
    Q2 -->|NO| Q0{共有方法を選ぶ}
    Q0 -->|"A: Arc&lt;AppState&gt; で全体ラップ"| A0A["本プロジェクトの方式"]
    Q0 -->|"B: フィールドごと Arc +<br/>#[derive(Clone)]"| A0B["Axum 公式パターン"]
    A0A --> Q3{書き込みが必要？}
    A0B --> Q3
    Q3 -->|NO| A3["Arc のみで十分 ★"]
    Q3 -->|YES| Q4{ロック内で .await？}
    Q4 -->|NO| A4[std::sync::Mutex]
    Q4 -->|YES| A5[tokio::sync::Mutex]
```

**詳細と具体例:**

```
複数ハンドラーで共有する？
├── NO → Arc 不要（ローカル変数でOK）
└── YES → その型は内部で Arc を持っている？（PgPool, reqwest::Client 等）
    ├── YES → 追加の Arc 不要。そのまま AppState に入れる
    └── NO → 共有方法を選ぶ
        ├── 方法 A: AppState 全体を Arc<AppState> でラップ ← 本プロジェクト
        └── 方法 B: フィールドごとに Arc + #[derive(Clone)] ← Axum 公式パターン
            └── そのフィールドに書き込みが必要？
                ├── NO → Arc（または Arc<AppState>）で十分
                └── YES → フィールド単位でロック機構を追加
                    └── ロック内で .await する？
                        ├── NO → std::sync::Mutex（高速）
                        └── YES → tokio::sync::Mutex（.await 可能）
```

### このプロジェクトの AppState 設計

Axum の `State` は内部でリクエストごとに **clone** するため、State の型には `Clone` の実装が必要です。共有の実現方法には 2 つのパターンがあります。

#### パターン A: `Arc<AppState>` で全体をラップ（本プロジェクトの方式）

```rust
// ★ 現在のプロジェクト — 全フィールド読み取り専用
pub struct AppState {
    pub db: PgPool,
    //  ↑ PgPool は内部で Arc<SharedPool> を保持している。
    //    clone() しても接続はコピーされない（参照カウントが +1 されるだけ）。
    //    なので Arc<PgPool> と書く必要はない（二重 Arc になるだけで無駄）。

    pub blob_service: BlobStorageService,
    //  ↑ ContainerClient を保持。読み取り専用で使う。

    pub ai_service: AiSummarizationService,
    //  ↑ reqwest::Client + AppConfig を保持。読み取り専用。

    pub config: AppConfig,
    //  ↑ 起動時に読み込んだ設定値。実行中は変更しない。
}

// AppState 全体を Arc でラップして SharedState 型として扱う
pub type SharedState = Arc<AppState>;
```

`Arc<T>` は `Clone` を実装しているため、clone しても参照カウントが増えるだけで安価です。

#### パターン B: フィールドごとに `Arc` + `#[derive(Clone)]`（Axum 公式ドキュメントのパターン）

```rust
// Axum 0.8 公式ドキュメントの State セクションに記載されているパターン
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,                           // 内部 Arc あり → そのまま
    pub blob_service: Arc<BlobStorageService>, // Arc で包む
    pub ai_service: Arc<AiSummarizationService>,
    pub config: Arc<AppConfig>,
}
// → Arc::new() で全体を包む必要がない。AppState 自体が Clone。
```

`AppState` が `Clone` を実装するため、外側の `Arc` は不要です。さらに Axum が提供する `FromRef` トレイトを組み合わせれば、ハンドラーが `State<PgPool>` のように必要なフィールドだけを受け取る「サブステート」パターンも使えます。

#### どちらを選ぶか

| 観点 | パターン A (`Arc<AppState>`) | パターン B (フィールドごと `Arc`) |
|---|---|---|
| シンプルさ | `Arc::new()` 1行で済む | フィールドごとに `Arc::new` が必要 |
| 部分注入（サブステート） | 不可 | `FromRef` で可能 |
| Axum 公式ドキュメント | 明示的な記載なし | コード例として掲載 |

本プロジェクトではパターン A を採用しています。State のフィールド数が少なく、全ハンドラーが `AppState` 全体を使うため、シンプルさを優先しました。フィールドが増えて関心の分離が必要になった場合は、パターン B + `FromRef` への移行を検討してください。

### もし書き込みが必要な場合の設計パターン（発展）

> **注意**: 本プロジェクトの `AppState` は全フィールドが読み取り専用のため、以下のパターンは使用していません。初回は読み飛ばしても問題ありません。将来、書き込みが必要なフィールドを追加する場合の設計指針として参考にしてください。

```rust
use std::sync::Mutex;                  // ★ std::sync がデフォルト（後述）
use std::sync::RwLock;                 // ★ 読み取りが多い場合はこちら
use std::sync::atomic::AtomicU64;

pub struct AppState {
    // ── 読み取り専用フィールド（ロック不要） ──
    pub db: PgPool,
    pub blob_service: BlobStorageService,
    pub config: AppConfig,

    // ── 書き込みが必要なフィールド（個別にロック） ──

    // パターン1: Mutex（読み書き両方ロック。シンプルで高速）
    // → ほとんどのケースはこれで十分。
    pub session_data: Arc<Mutex<HashMap<String, Session>>>,

    // パターン2: RwLock（読み取りが多い場合に最適）
    // → 複数タスクが同時に読める。書き込み時だけ排他ロック。
    pub cache: Arc<RwLock<HashMap<String, String>>>,

    // パターン3: アトミック操作（単純なカウンター等）
    // → ロック不要。CPU命令レベルで安全に加算・読み取り。
    pub request_count: Arc<AtomicU64>,
}

// ⚠️ やってはいけないパターン:
// pub type SharedState = Arc<Mutex<AppState>>;  // ← AppState 全体をロック
// → 1つのリクエストが state を使っている間、他の全リクエストが待たされる！
// → フィールド単位でロックすることで、必要な部分だけロックする。
```

**ハンドラーでの使い方 — スコープでロックを限定する:**

```rust
async fn get_cached_data(
    State(state): State<Arc<AppState>>,
    Path(key): Path<String>,
) -> Result<Json<String>, StatusCode> {
    // ── std::sync::RwLock を使う場合 ──
    // スコープ {} でロックを囲み、.await の前に必ず解放する
    let cached = {
        let cache = state.cache.read().unwrap();
        //         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        //         read() → 複数ハンドラーが同時に読める（共有ロック）
        cache.get(&key).cloned()
    }; // ← ここでロックが自動解放される

    match cached {
        Some(value) => Ok(Json(value)),
        None => {
            // キャッシュミス → DB から取得（.await が必要）
            let value = sqlx::query_scalar("SELECT value FROM kv WHERE key = $1")
                .bind(&key)
                .fetch_one(&state.db)
                .await  // ← ロック解放後なので .await しても安全！
                .map_err(|_| StatusCode::NOT_FOUND)?;

            // 書き込みロックでキャッシュに保存
            {
                let mut cache = state.cache.write().unwrap();
                //              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
                //              write() → 排他ロック（他のリーダーも待たされる）
                cache.insert(key, value.clone());
            } // ← ここで書き込みロックが自動解放

            Ok(Json(value))
        }
    }
}
```

> **ポイント**: `std::sync` の Mutex/RwLock は `.await` をまたいでロックを保持すると
> コンパイルエラー（`MutexGuard is not Send`）になります。
> スコープ `{}` でロックを囲む癖をつければ、このエラーは起きません。

### Arc を使う場面・使わない場面 — 早見表

このプロジェクトの各フィールドで Arc が必要かどうかの判断結果です。

| 場面                                 | Arc を使うか？              | 理由                                       |
| ------------------------------------ | --------------------------- | ------------------------------------------ |
| AppState を複数ハンドラーで共有      | **パターン A**: `Arc<AppState>` でラップ、または **パターン B**: フィールドごとに `Arc` + `#[derive(Clone)]` | 各ハンドラーは別タスクで実行されるため |
| PgPool を AppState に入れる          | **使わない**                | PgPool 自体が内部で Arc 的に動作するため   |
| reqwest::Client を AppState に入れる | **使わない**                | Client 自体が内部で Arc 的に動作するため   |
| ハンドラー内のローカル変数           | **使わない**                | 単一タスク内で完結するため                 |
| 書き込み可能なキャッシュ             | **使う** (`Arc<RwLock<T>>`) | 複数タスクから安全に読み書きするため       |
| リクエストカウンター                 | **使う** (`Arc<AtomicU64>`) | 複数タスクから安全にインクリメントするため |

### std::sync::Mutex vs tokio::sync::Mutex — いつどちらを使う？

`.await` をまたぐかどうかで使い分けます。以下のフローチャートで判断できます。

```mermaid
flowchart TD
    Q1{ロック内で .await する？} -->|NO| A1[std::sync::Mutex]
    Q1 -->|YES| A2[tokio::sync::Mutex]
```

**詳細と具体例:**

```
ロックを保持したまま .await するか？
├── NO → std::sync::Mutex を使う（高速・オーバーヘッド小）
│   例: cache.lock().unwrap().insert(k, v);  // 同期操作 → 即完了
└── YES → tokio::sync::Mutex を使う（.await 可能）
    例: let mut guard = cache.lock().await;
        let data = db.fetch(&guard.key).await;  // ロック内で .await
```

> **実務のコツ**: ほとんどの場合 `std::sync::Mutex` で十分。ロック内で `.await` が必要になるケースは稀。
> 迷ったら `std::sync::Mutex` を選び、コンパイルエラーが出たら `tokio::sync::Mutex` に切り替える。
>
> **出典**: [Tokio 公式 — Shared state](https://tokio.rs/tokio/tutorial/shared-state) より:
> 「非同期コード内で無条件に `tokio::sync::Mutex` を使うのはよくある間違い（common error）」
> — `std::sync::Mutex` をデフォルトとし、`.await` をまたぐ場合のみ `tokio::sync` に切り替える。

---

## Axum の State パターン — DI として理解する

### 他言語の DI との比較

Axum の State パターンは、Spring (Java) や NestJS (TypeScript) の **依存性注入 (DI)** と同じ目的を果たします。

| 概念       | Spring (Java)            | NestJS (TypeScript)          | Axum (Rust)                                    |
| ---------- | ------------------------ | ---------------------------- | ---------------------------------------------- |
| 依存の定義 | `@Bean` / `@Component`   | `@Injectable()`              | `AppState` 構造体に全依存をまとめる            |
| 依存の登録 | DI コンテナに自動登録    | Module の `providers` に登録 | `Router::new().with_state(state)`              |
| 依存の注入 | `@Autowired` フィールド  | コンストラクタ引数           | ハンドラー引数に `State(state)`                |
| スコープ   | Singleton / Request      | Singleton / Request          | Singleton（`Arc` で全タスク共有）              |
| 型安全性   | 実行時（リフレクション） | 実行時                       | **コンパイル時**（型が合わないとビルドエラー） |

### Axum State のライフサイクル

`Arc<AppState>` がどのように作成され、各リクエストに渡されるかの流れです。

```mermaid
sequenceDiagram
    participant Main as main()
    participant Router as Router
    participant Req1 as リクエスト1
    participant Req2 as リクエスト2
    participant Handler1 as ハンドラー1
    participant Handler2 as ハンドラー2

    Main->>Main: AppState を作成<br/>(db, blob_service, ai_service, config)
    Main->>Main: Arc::new(state) でラップ<br/>参照カウント = 1
    Main->>Router: .with_state(state) で登録

    Note over Router: サーバー起動、リクエスト待ち

    par 同時に2つのリクエスト
        Req1->>Router: GET /api/tickets
        Router->>Router: Arc::clone() → 参照カウント = 2
        Router->>Handler1: State(state) として注入
        Handler1->>Handler1: state.db で DB 問い合わせ
        Handler1-->>Req1: レスポンス返却
        Note over Handler1: drop → 参照カウント = 1

    and
        Req2->>Router: POST /api/tickets
        Router->>Router: Arc::clone() → 参照カウント = 2
        Router->>Handler2: State(state) として注入
        Handler2->>Handler2: state.db で DB 問い合わせ
        Handler2-->>Req2: レスポンス返却
        Note over Handler2: drop → 参照カウント = 1
    end

    Note over Router: 参照カウント = 1（Router が保持）<br/>サーバー終了時に 0 → メモリ解放
```

### State の流れ — コード対応

```rust
// ===== Step 1: main.rs — 依存の定義と登録 =====

// AppState 構造体に全ての依存をまとめる（= DI コンテナの定義）
let state = Arc::new(AppState {
    db: pool,           // DBコネクションプール
    blob_service,       // Azure Blob Storage クライアント
    ai_service,         // AI要約サービス
    config: config.clone(),
});

// Router に登録（= DI コンテナに登録）
let app = Router::new()
    .route("/api/health", get(health_check))
    .nest("/api/tickets", routes::tickets::router())
    .with_state(state);  // ← ここで全ルートに state を共有

// ===== Step 2: handlers/tickets.rs — 依存の注入 =====

// ハンドラーの引数に書くだけで自動的に注入される（= @Autowired）
pub async fn list(
    State(state): State<SharedState>,  // ← Arc<AppState> が注入される
    Query(params): Query<ListTicketsParams>,
) -> Result<Json<PaginatedResponse<TicketWithCategory>>, AppError> {
    // state.db, state.blob_service 等にアクセスできる
    let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) ...")
        .fetch_one(&state.db)  // ← &state.db は &PgPool（参照渡し）
        .await?;
    // ...
}
```

### なぜ `State(state): State<SharedState>` という書き方なのか？

これは Rust の **パターンマッチによる分割代入** です。

```rust
// State<SharedState> は以下のような構造体
pub struct State<S>(pub S);  // 中身を1つ持つタプル構造体

// State(state) と書くと、中身の S を state という変数に取り出せる
// つまり、以下と同じ意味:
//   let state_wrapper: State<SharedState> = /* Axum が注入 */;
//   let state: SharedState = state_wrapper.0;  // 中身を取り出し
```

---

## PgPool はなぜそのまま AppState に入れられるのか？

### PgPool の内部構造

PgPool が内部で Arc を持っているため、追加の Arc ラップが不要であることを示す図です。

```mermaid
graph LR
    subgraph "AppState（Arc でラップ）"
        PgPool["PgPool"]
    end

    subgraph "PgPool の内部"
        ArcPool["Arc&lt;SharedPool&gt;"]
    end

    subgraph "SharedPool の内部"
        Conn1["接続1"]
        Conn2["接続2"]
        Conn3["接続3"]
        ConnN["...接続N"]
    end

    PgPool -->|"内部で保持"| ArcPool
    ArcPool -->|"管理"| Conn1
    ArcPool -->|"管理"| Conn2
    ArcPool -->|"管理"| Conn3
    ArcPool -->|"管理"| ConnN
```

### ポイント

1. **PgPool 自体が内部で `Arc<SharedPool>` を保持している**
   - `pool.clone()` は参照カウントを +1 するだけ（接続のコピーではない）
   - だから `Arc<PgPool>` と書くのは **二重 Arc** で無駄

2. **`&state.db` で渡す = プールから接続を「借りる」**
   - `fetch_one(&state.db)` は、プール内の空き接続を一時的に借りて使う
   - クエリ終了後、接続は自動的にプールに返却される

3. **reqwest::Client も同じ仕組み**
   - 内部で接続プールと Arc を持っている
   - `client.clone()` は参照カウント +1 だけ（データのコピーは発生しない）

```rust
// ✅ 正しい書き方
pub struct AppState {
    pub db: PgPool,           // そのまま入れる
}

// ❌ やりがちな間違い
pub struct AppState {
    pub db: Arc<PgPool>,      // 二重 Arc！不要！
}
```

### 「内部 Arc」を持つ型の見分け方

主要な型が内部で Arc を持っているかどうかの一覧です。`clone()` の重さで判断できます。

| 型                        | 内部 Arc あり？ | clone() の処理の重さ | Arc でラップすべきか？                     |
| ------------------------- | --------------- | ------------------- | ------------------------------------------ |
| `PgPool` (sqlx)           | あり            | O(1)                | 不要                                       |
| `reqwest::Client`         | あり            | O(1)                | 不要                                       |
| `ContainerClient` (Azure) | あり            | O(1)                | 不要（内部で Arc を保持） |
| `String`                  | なし            | O(n) 文字列全コピー | 頻繁にcloneするなら `Arc<str>` を検討      |
| `Vec<T>`                  | なし            | O(n) 全要素コピー   | 共有するなら Arc でラップ                  |
| `AppConfig`（自作構造体） | なし            | フィールド数に依存  | AppState 全体の Arc に含まれるので個別不要 |

> **判断の基本**: ライブラリの型は「内部で Arc を持っているか（clone() が参照カウント +1 だけか）」をドキュメントで確認する。
> 自作構造体は AppState に入れて共有する（全体を `Arc<AppState>` でラップするか、フィールドごとに `Arc` で包んで `#[derive(Clone)]` するか）。

---

## Arc の使い方 — クイックリファレンス

判断に迷ったら、本章冒頭の「Arc 判断フローチャート」を参照してください。

> **原則**: まずはシンプルに始める（本プロジェクトのように `Arc<AppState>` でラップ、または Axum 公式パターンのフィールドごと `Arc` + `#[derive(Clone)]`）。書き込みが必要になったら、そのフィールドだけ `Mutex` / `RwLock` を追加。

---

## Evidence（参考公式ドキュメント）

> **axum::extract::State** — "State is global and used in every request a router with state receives." Shared mutable state セクションに `#[derive(Clone)]` + `Arc<Mutex<_>>` パターンのコード例、Substates セクションに `FromRef` による部分注入パターンが記載。Axum 0.8 系では `Arc<AppState>` 全体ラップの明示的な記載はなく、フィールドごとに `Arc` で包むパターンが公式コード例として掲載されている。
> https://docs.rs/axum/latest/axum/extract/struct.State.html

> **Axum Extractor の順序** — "Extractors that implement FromRequestParts can be combined arbitrarily, and extractors that implement FromRequest must be the last extractor."
> https://docs.rs/axum/latest/axum/extract/index.html#the-order-of-extractors

> **sqlx::Pool** — "A pool of database connections."
> https://docs.rs/sqlx/latest/sqlx/struct.Pool.html

> **std::sync::Arc** — "A thread-safe reference-counting pointer."
> https://doc.rust-lang.org/std/sync/struct.Arc.html

> **std::sync::Mutex** — "A mutual exclusion primitive useful for protecting shared data."
> https://doc.rust-lang.org/std/sync/struct.Mutex.html

> **tokio::sync::Mutex** — "An asynchronous Mutex-like type."
> https://docs.rs/tokio/latest/tokio/sync/struct.Mutex.html

> **Tokio 公式 Shared state** — "A common error is to unconditionally use tokio::sync::Mutex ... The rule of thumb is to use the ordinary Mutex from the standard library."
> https://tokio.rs/tokio/tutorial/shared-state
