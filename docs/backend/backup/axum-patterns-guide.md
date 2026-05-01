# Axum 実践パターンガイド — Rust 初心者がつまづくポイント総まとめ

> このドキュメントは **Axum 0.8** に特化した実践ガイドです。「Axum でこのエラーが出たらどうする？」「なぜこう書く必要がある？」を解説します。
> Rust の基本文法（Result, Option, derive 等）については [Rust パターン集（初心者向け）](./rust-patterns-for-beginners.md) を参照してください。

---

## 目次

1. [所有権と借用 — Axum 開発での実践ルール](#所有権と借用--axum-開発での実践ルール)
2. [Arc 判断フローチャート — Axum での使い分け](#arc-判断フローチャート--axum-での使い分け)
3. [Axum の State パターン — DI として理解する](#axum-の-state-パターン--di-として理解する)
4. [PgPool はなぜそのまま AppState に入れられるのか？](#pgpool-はなぜそのまま-appstate-に入れられるのか)
5. [Axum ハンドラーの引数と戻り値の仕組み](#axum-ハンドラーの引数と戻り値の仕組み)
6. [ライフタイム — Axum ではほぼ不要な理由](#ライフタイム--axum-ではほぼ不要な理由)
7. [Send / Sync — 非同期ハンドラーの落とし穴](#send--sync--非同期ハンドラーの落とし穴)
8. [async/await — Axum ハンドラーでの注意点](#asyncawait--axum-ハンドラーでの注意点)
9. [tokio::spawn と Arc::clone → move パターン](#tokiospawn-と-arcclone--move-パターン)
10. [エラーハンドリング — IntoResponse 実装](#エラーハンドリング--intoresponse-実装)
11. [ハンドラーが Handler トレイトを満たさないエラー](#ハンドラーが-handler-トレイトを満たさないエラー)
12. [JSON デシリアライズのエラー処理](#json-デシリアライズのエラー処理)
13. [Multipart ファイルアップロードの注意点](#multipart-ファイルアップロードの注意点)
14. [レスポンス型の使い分け](#レスポンス型の使い分け)
15. [まとめ — 判断チートシート](#まとめ--判断チートシート)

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

```mermaid
flowchart TD
    Start["関数に引数を渡したい"] -->|"まず確認"| Q1{"その関数は引数のデータを<br/>消費する（使い切る）か？"}

    Q1 -->|"YES<br/>例: HTTPボディとして送信<br/>例: ファイルに書き込む"| Own["所有権を渡す（T）<br/>呼び出し元はその後使えない"]

    Q1 -->|"NO<br/>データを読むだけ"| Q2{"データを変更する<br/>必要があるか？"}

    Q2 -->|"YES"| MutRef["可変参照を渡す（&mut T）<br/>同時に1つだけ"]

    Q2 -->|"NO<br/>読み取りのみ"| Ref["不変参照を渡す（&T）<br/>同時に複数OK"]

    Own -->|"具体例"| Note1["例: blob_service.upload(data: Vec&lt;u8&gt;)<br/>→ data はHTTPボディとして送信され消費される"]
    Ref -->|"具体例"| Note2["例: blob_service.download(blob_path: &str)<br/>→ パスを読むだけ。呼び出し元も後で使う"]
    MutRef -->|"具体例"| Note3["例: Multipart の next_field(&mut self)<br/>→ 内部状態を変更しながらフィールドを読み出す"]

```

### このプロジェクトの具体例

| 関数（ファイル）            | 引数        | 型                      | なぜその型？                                                              |
| --------------------------- | ----------- | ----------------------- | ------------------------------------------------------------------------- |
| `blob_service.upload()`     | `data`      | `Vec<u8>`（所有権）     | Azure SDK の `put_block_blob()` にHTTPボディとして渡す = データを消費する |
| `blob_service.upload()`     | `file_name` | `&str`（参照）          | ファイル名は読むだけ。呼び出し元もその後DBに保存する                      |
| `blob_service.download()`   | `blob_path` | `&str`（参照）          | パス文字列を読むだけ                                                      |
| `ai_service.extract_text()` | `file_data` | `&[u8]`（スライス参照） | バイト列を読み取ってHTTPに渡すだけ（`.to_vec()` でコピーして使う）        |
| `fetch_ticket_detail()`     | `state`     | `&AppState`（参照）     | 共有リソース。所有権を渡すと他のハンドラーが使えなくなる                  |
| `sqlx::query().fetch_one()` | `&state.db` | `&PgPool`（参照）       | プールから接続を「借りる」だけ                                            |

### 「参照」と「所有権移動」の違いを図で理解する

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

> **基礎概念**: Clone と Copy の違い（いつ `.clone()` が必要か）は [Rust パターン集 — Clone vs Copy](./rust-patterns-for-beginners.md#clone-vs-copy--いつ-clone-が必要か) を参照してください。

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

```mermaid
flowchart TD
    Start["Axum アプリで<br/>データを共有したい"] -->|"まず確認"| Q1{"複数のハンドラー<br/>（≒複数スレッド）<br/>からアクセスするか？"}

    Q1 -->|"NO<br/>ハンドラー内の<br/>ローカル変数"| NoArc["Arc 不要<br/>普通の変数でOK"]

    Q1 -->|"YES<br/>AppState に入れて<br/>全ハンドラーで使う"| Q2{"その型は clone が<br/>既に安いか？<br/>（内部で参照カウント済み）"}

    Q2 -->|"YES<br/>例: PgPool<br/>例: reqwest::Client"| CheapClone["追加の Arc 不要<br/>そのまま AppState に入れる<br/>clone() は O(1)"]

    Q2 -->|"NO<br/>例: 自作構造体<br/>例: AppConfig"| ArcWrap["AppState 全体を<br/>Arc&lt;AppState&gt; でラップ"]

    ArcWrap -->|"次の判断"| Q3{"そのフィールドに<br/>書き込みが必要か？"}

    Q3 -->|"NO<br/>読み取り専用"| ReadOnly["Arc&lt;AppState&gt; で十分<br/>★ このプロジェクトのパターン"]

    Q3 -->|"YES<br/>実行時に値を変更する"| Writable["フィールド単位で<br/>ロック機構を追加"]

    Writable -->|"次の判断"| LockChoice{"ロック内で<br/>.await するか？"}

    LockChoice -->|"NO"| StdMutex["Arc&lt;std::sync::Mutex&lt;T&gt;&gt;<br/>高速だが .await 禁止"]
    LockChoice -->|"YES"| TokioMutex["Arc&lt;tokio::sync::Mutex&lt;T&gt;&gt;<br/>.await をまたいで安全"]

```

### このプロジェクトの AppState 設計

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

### もし書き込みが必要な場合の設計パターン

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

**ハンドラでの使い方 — スコープでロックを限定する:**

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
        //         read() → 複数ハンドラが同時に読める（共有ロック）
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

| 場面                                 | Arc を使うか？              | 理由                                       |
| ------------------------------------ | --------------------------- | ------------------------------------------ |
| AppState を複数ハンドラーで共有      | **使う** (`Arc<AppState>`)  | 各ハンドラーは別タスクで実行されるため     |
| PgPool を AppState に入れる          | **使わない**                | PgPool 自体が内部で Arc 的に動作するため   |
| reqwest::Client を AppState に入れる | **使わない**                | Client 自体が内部で Arc 的に動作するため   |
| ハンドラー内のローカル変数           | **使わない**                | 単一タスク内で完結するため                 |
| 書き込み可能なキャッシュ             | **使う** (`Arc<RwLock<T>>`) | 複数タスクから安全に読み書きするため       |
| リクエストカウンター                 | **使う** (`Arc<AtomicU64>`) | 複数タスクから安全にインクリメントするため |

### std::sync::Mutex vs tokio::sync::Mutex — いつどちらを使う？

```mermaid
flowchart TD
    Start["共有データに<br/>書き込みが必要"] -->|"まず確認"| Q1{"ロックを保持したまま<br/>.await するか？"}

    Q1 -->|"NO<br/>ロック → 即座に操作 → 解放"| StdMutex["std::sync::Mutex を使う<br/>（高速・オーバーヘッド小）"]

    Q1 -->|"YES<br/>ロック中に DB 問い合わせ等"| TokioMutex["tokio::sync::Mutex を使う<br/>（.await 可能）"]

    StdMutex -->|"具体例"| Example1["例: cache.lock().unwrap().insert(k, v);<br/>// insert は同期操作 → 即完了"]

    TokioMutex -->|"具体例"| Example2["例: let mut guard = cache.lock().await;<br/>let data = db.fetch(&guard.key).await;<br/>// DB問い合わせ（.await）をロック内で実行"]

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
   - `client.clone()` は安い操作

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

| 型                        | 内部 Arc あり？ | clone() のコスト    | Arc でラップすべきか？                     |
| ------------------------- | --------------- | ------------------- | ------------------------------------------ |
| `PgPool` (sqlx)           | あり            | O(1)                | 不要                                       |
| `reqwest::Client`         | あり            | O(1)                | 不要                                       |
| `ContainerClient` (Azure) | あり            | O(1)                | 不要                                       |
| `String`                  | なし            | O(n) 文字列全コピー | 頻繁にcloneするなら `Arc<str>` を検討      |
| `Vec<T>`                  | なし            | O(n) 全要素コピー   | 共有するなら Arc でラップ                  |
| `AppConfig`（自作構造体） | なし            | フィールド数に依存  | AppState 全体の Arc に含まれるので個別不要 |

> **判断の基本**: ライブラリの型は「clone() が安いか」をドキュメントで確認する。
> 自作構造体は基本的に AppState に入れて `Arc<AppState>` で一括共有する。

---

## Axum ハンドラーの引数と戻り値の仕組み

### Extractor（引数）のルール

Axum はハンドラーの **引数の型** を見て、リクエストから自動的にデータを取り出します。これを **Extractor（抽出器）** と呼びます。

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

// ❌ コンパイルは通るが意図しない動作になる可能性
pub async fn create(
    Json(body): Json<CreateTicketRequest>,   // ← ボディを先に消費してしまう
    State(state): State<SharedState>,
    multipart: Multipart,                    // ← ボディはもうない！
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

## ライフタイム — Axum ではほぼ不要な理由

> **基礎概念**: ライフタイムとは何か（`'a` の意味、`'static` の意味）は [Rust パターン集 — ライフタイム基本概念](./rust-patterns-for-beginners.md#ライフタイム-a--基本概念) を参照してください。

### Axum ハンドラーでライフタイムが不要な理由

Axum のハンドラーは **owned 型**（所有権を持つ型）を引数で受け取り、owned 型を返します。参照を返さないため、ライフタイムの指定が不要です。

```rust
// ✅ このプロジェクトの実際のハンドラー（handlers/tickets.rs）
// → 全ての引数と戻り値が owned 型。ライフタイム注釈なし！
pub async fn create(
    State(state): State<SharedState>,       // SharedState = Arc<AppState> → owned
    Json(body): Json<CreateTicketRequest>,   // CreateTicketRequest → owned
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {  // 全て owned 型
    // ...
}

// ❌ 参照を返そうとするとライフタイムが必要になる（Axum ではやらない）
pub async fn bad_handler<'a>(data: &'a str) -> &'a str {
    data  // ← 参照を返す → ライフタイム注釈が必要 → Axum では非推奨
}
```

### 判断フローチャート

```mermaid
flowchart TD
    Start["Axum ハンドラーを書いている"] -->|"まず確認"| Q1{"ライフタイム注釈<br/>'a が必要？"}

    Q1 -->|"ハンドラーの引数/戻り値"| NoLifetime["不要 ✅<br/>Axum Extractor は<br/>全て owned 型を返す"]

    Q1 -->|"tokio::spawn のクロージャ"| Static["'static が必要<br/>Arc::clone → move<br/>パターンを使う"]

    Q1 -->|"ヘルパー関数が<br/>参照を受け取る"| Helper["必要になることがある<br/>ただし大半は省略可能<br/>（コンパイラが推論）"]

    Static -->|"具体例"| SpawnExample["let state = Arc::clone(&state);<br/>tokio::spawn(async move {<br/>  state.db ...<br/>});"]

    Helper -->|"具体例"| HelperExample["async fn fetch_ticket_detail(<br/>  state: &AppState, // ← &amp; だがライフタイム省略可<br/>  id: Uuid,<br/>) -> Result&lt;...&gt;"]

```

### このプロジェクトの `fetch_ticket_detail` — 参照を受け取るヘルパー関数

```rust
// handlers/tickets.rs — ヘルパー関数
async fn fetch_ticket_detail(
    state: &crate::AppState,  // ← 参照（借用）で受け取る
    id: Uuid,                 // ← 所有権で受け取る（Uuid は Copy なので実質コピー）
) -> Result<TicketDetail, AppError> {
    // state は読むだけなので &AppState で十分
    // ライフタイム注釈は不要（コンパイラが自動推論）
    let row = sqlx::query_as::<_, TicketWithCategoryRow>(...)
        .fetch_optional(&state.db)  // &state.db: &PgPool を渡す
        .await?;
    // ...
}
```

> **ポイント**: `fetch_ticket_detail` は Axum ハンドラーではなく内部ヘルパーなので、`&AppState` で参照を受け取れる。ライフタイム注釈はコンパイラが推論するため省略可能。

### `'static` が要求されるケース — `tokio::spawn`

```rust
// tokio::spawn に渡すクロージャは 'static でなければならない
// → クロージャ内で使う全てのデータが 'static（所有権を持つ）必要がある

// ❌ 参照を spawn に渡すとエラー
pub async fn bad_example(State(state): State<SharedState>) {
    let db = &state.db;  // ← 参照
    tokio::spawn(async {
        db.fetch_one(...).await  // ❌ db は参照 → 'static ではない
    });
}

// ✅ Arc::clone して move で渡す
pub async fn good_example(State(state): State<SharedState>) {
    let state = Arc::clone(&state);  // ← 所有権を持つ新しい Arc
    tokio::spawn(async move {
        state.db.fetch_one(...).await  // ✅ state は move された owned 型
    });
}
```

---

## Send / Sync — 非同期ハンドラーの落とし穴

### なぜ Send が必要なのか？

Axum は Tokio 上で動作し、各ハンドラーの `Future`（非同期処理の実体）が **異なるスレッドで実行される可能性** があります。そのため、ハンドラーが返す `Future` は `Send` トレイトを実装している必要があります。

```mermaid
flowchart LR
    subgraph "スレッド1"
        H1["ハンドラー開始"]
        A1[".await（DB問い合わせ）"]
    end

    subgraph "スレッド2"
        A2[".await 完了後の続き"]
        H2["レスポンス返却"]
    end

    H1 -->|"実行"| A1
    A1 -.->|"Tokio が別スレッドで<br/>再開する可能性あり"| A2
    A2 -->|"完了"| H2

```

### Send 違反の典型パターンと対処法

| パターン                                        | 問題                            | 対処法                               |
| ----------------------------------------------- | ------------------------------- | ------------------------------------ |
| `Rc<T>` を .await またぎで使用                  | `Rc` は `Send` ではない         | `Arc<T>` に置き換える                |
| `std::sync::MutexGuard` を .await またぎで保持  | `MutexGuard` は `Send` ではない | `.await` の前にドロップする          |
| `Cell<T>` / `RefCell<T>` を .await またぎで使用 | `Send` ではない                 | `tokio::sync::Mutex<T>` に置き換える |

```rust
// ❌ MutexGuard を .await 越しに保持 → コンパイルエラー
pub async fn bad_handler(State(state): State<SharedState>) -> ... {
    let guard = some_mutex.lock().unwrap();
    let value = guard.clone();
    sqlx::query("SELECT ...").fetch_one(&state.db).await?;
    //                                               ↑ .await をまたいで guard が生存
    // → Future が Send でなくなる → コンパイルエラー
    drop(guard);  // ここで drop しても遅い（.await の前に必要）
}

// ✅ .await の前に MutexGuard をドロップ
pub async fn good_handler(State(state): State<SharedState>) -> ... {
    let value = {
        let guard = some_mutex.lock().unwrap();
        guard.clone()  // ← ブロック終了時に guard がドロップされる
    };
    // ↑ guard はもう存在しない
    sqlx::query("SELECT ...").fetch_one(&state.db).await?;  // ✅ OK
}
```

### `#[debug_handler]` — Send エラーの解読を助けるマクロ

Axum の Send 関連のエラーメッセージは非常に読みにくいです。`axum-macros` の `#[debug_handler]` を使うと、エラーメッセージが劇的に改善されます。

```rust
// Cargo.toml に追加
// [dependencies]
// axum-macros = "0.5"

#[axum_macros::debug_handler]  // ← 開発時に追加すると Send エラーが分かりやすくなる
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // ...
}
```

> **このプロジェクトでは**: 全ハンドラーが `Arc<AppState>` と owned 型のみを使っているため Send 問題は発生しません。Send 問題が起きるのは、外部ライブラリの `!Send` な型を `.await` またぎで使う場合です。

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

Tokio の非同期ランタイムでは、スレッドをブロックする操作は **他の全リクエストの処理を止めてしまいます**。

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

### ブロッキング ❌ → 非同期 ✅ 対応表

| ブロッキング（❌ 使ってはいけない） | 非同期（✅ こちらを使う）                           |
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

> **基礎概念**: クロージャと move キーワードの基本は [Rust パターン集 — クロージャと move キーワード](./rust-patterns-for-beginners.md#クロージャと-move-キーワードの基礎) を参照してください。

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

## エラーハンドリング — IntoResponse 実装

> **基礎概念**: `Result<T, E>` と `?` 演算子の基本は [Rust パターン集 — Result<T, E>](./rust-patterns-for-beginners.md#resultte-と--演算子) を参照してください。

### Axum のエラーハンドリングの仕組み

Axum のハンドラーが `Result<T, E>` を返す場合、`T` と `E` の両方が `IntoResponse` を実装している必要があります。このプロジェクトでは `AppError` が `IntoResponse` を実装しています。

### エラーの変換チェーン — `?` 演算子の裏側

```mermaid
flowchart LR
    subgraph "ハンドラー内で ? を使うと..."
        SqlxErr["sqlx::Error"] -->|"From&lt;sqlx::Error&gt;<br/>(#[from] 属性)"| AppErr["AppError::Database"]
        AzureErr["azure_storage::Error"] -->|"From&lt;azure_storage::Error&gt;<br/>(手動実装)"| AppInt["AppError::Internal"]
        ReqwestErr["reqwest::Error"] -->|"From&lt;reqwest::Error&gt;<br/>(手動実装)"| AppInt2["AppError::Internal"]
    end

    subgraph "Axum がレスポンスに変換"
        AppErr -->|"IntoResponse"| Resp1["500 + JSON エラー"]
        AppInt -->|"IntoResponse"| Resp2["500 + JSON エラー"]
        AppInt2 -->|"IntoResponse"| Resp3["500 + JSON エラー"]
    end
```

### このプロジェクトの `AppError`（error.rs）— 完全解説

```rust
// ===== error.rs =====

// thiserror クレートが Display トレイトと Error トレイトを自動実装
#[derive(thiserror::Error, Debug)]
pub enum AppError {
    // #[error("...")] → Display トレイトの出力を定義
    // {0} → 1番目のフィールドの値を埋め込む
    #[error("リソースが見つかりません: {0}")]
    NotFound(String),                    // → 404 Not Found

    #[error("リクエストが不正です: {0}")]
    BadRequest(String),                  // → 400 Bad Request

    #[error("リソースが競合しています: {0}")]
    Conflict(String),                    // → 409 Conflict

    #[error("AI機能が設定されていません")]
    AiServiceUnavailable,                // → 503 Service Unavailable

    #[error("内部エラー: {0}")]
    Internal(String),                    // → 500 Internal Server Error

    // #[from] → From<sqlx::Error> for AppError を自動実装
    // これにより sqlx のエラーで ? を使うと自動的に AppError::Database に変換される
    #[error("データベースエラー: {0}")]
    Database(#[from] sqlx::Error),       // → 500 Internal Server Error
}

// Axum がエラーをHTTPレスポンスに変換するためのトレイト実装
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // パターンマッチでエラー種別 → (ステータスコード, エラーコード) に変換
        let (status, code) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
            AppError::AiServiceUnavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, "AI_SERVICE_UNAVAILABLE")
            }
            AppError::Internal(_) | AppError::Database(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_SERVER_ERROR")
            }
        };

        // JSON 形式のエラーレスポンスを構築
        let body = serde_json::json!({
            "error": {
                "code": code,
                "message": self.to_string()  // ← thiserror が生成した Display を利用
            }
        });

        // タプル (StatusCode, Json) も IntoResponse を実装している
        (status, Json(body)).into_response()
    }
}

// azure_storage::Error → AppError の手動変換
// (#[from] が使えるのは1つの型につき1つだけなので、2つ目以降は手動実装)
impl From<azure_storage::Error> for AppError {
    fn from(e: azure_storage::Error) -> Self {
        AppError::Internal(format!("Blob Storage エラー: {e}"))
    }
}

// reqwest::Error → AppError の手動変換
impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Internal(format!("HTTP リクエストエラー: {e}"))
    }
}
```

### `?` 演算子が行う変換の具体例

```rust
// handlers/attachments.rs の download ハンドラーより
pub async fn download(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    // ① sqlx::Error → AppError::Database（#[from] で自動変換）
    let attachment = sqlx::query_as::<_, Attachment>(...)
        .fetch_optional(&state.db)
        .await?;  // ← sqlx::Error が発生 → ? が From::from() を呼ぶ → AppError::Database

    // ② Option → AppError（ok_or_else で手動変換）
    let attachment = attachment
        .ok_or_else(|| AppError::NotFound("添付ファイル".to_string()))?;
    //  ↑ None なら AppError::NotFound を返す

    // ③ azure_storage::Error → AppError::Internal（From impl で変換）
    let data = state.blob_service.download(&attachment.blob_path).await?;
    //  ↑ azure_storage::Error が発生 → ? が From::from() を呼ぶ → AppError::Internal

    // ...
}
```

## ハンドラーが Handler トレイトを満たさないエラー

### このエラーに遭遇するとき

Axum のハンドラーは `Handler` トレイトを実装している必要があります。このトレイトは自動実装されますが、いくつかの条件を満たさないとコンパイルエラーになります。エラーメッセージが非常に読みにくいため、原因と対処法を知っておくことが重要です。

### 原因一覧と対処法

| #   | 原因                              | エラーの兆候                               | 対処法                                                                     |
| --- | --------------------------------- | ------------------------------------------ | -------------------------------------------------------------------------- |
| 1   | `async fn` でない                 | `Handler` trait not satisfied              | `async fn` に変更                                                          |
| 2   | ボディ消費 Extractor が最後でない | `Handler` trait not satisfied              | `Json` / `Multipart` を引数の最後に移動                                    |
| 3   | 戻り値が `IntoResponse` を未実装  | `IntoResponse` is not implemented          | `IntoResponse` を実装、または `Result<impl IntoResponse, AppError>` を使用 |
| 4   | 引数が 16 個を超えている          | `Handler` trait not satisfied              | Extractor をまとめる（カスタム構造体に複数フィールドを入れる）             |
| 5   | State の型が Router と不一致      | mismatched types / `Handler` not satisfied | `Router<SharedState>` と `State<SharedState>` を一致させる                 |

### 具体例 — このプロジェクトのコード

```rust
// ❌ 原因1: async が抜けている
pub fn list(
    State(state): State<SharedState>,
) -> Result<Json<Vec<Category>>, AppError> {  // ← 非同期でないとNG
    // ...
}

// ✅ 正しい書き方（handlers/categories.rs）
pub async fn list(
    State(state): State<SharedState>,
) -> Result<Json<Vec<Category>>, AppError> {
    // ...
}

// ❌ 原因2: Json が最後でない
pub async fn create(
    Json(body): Json<CreateTicketRequest>,  // ← ボディ消費が先
    State(state): State<SharedState>,       // ← State が後
) -> Result<(StatusCode, Json<TicketDetail>), AppError> { ... }

// ✅ 正しい書き方（handlers/tickets.rs）
pub async fn create(
    State(state): State<SharedState>,       // ← State が先
    Json(body): Json<CreateTicketRequest>,   // ← ボディ消費が最後
) -> Result<(StatusCode, Json<TicketDetail>), AppError> { ... }
```

### `#[debug_handler]` で原因を特定する

```rust
// 通常のエラーメッセージ（非常に読みにくい）:
// error[E0277]: the trait bound `fn(...) -> ...: Handler<_, _>` is not satisfied

// #[debug_handler] を付けると具体的な原因が表示される:
#[axum_macros::debug_handler]
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // ...
}
// → "argument #2 must implement `FromRequestParts`" のような分かりやすいエラーに
```

> **Tip**: 開発中は全ハンドラーに `#[debug_handler]` を付けておくと、エラーの原因が分かりやすくなります。パフォーマンスへの影響はありません（コンパイル時のみ）。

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

---

## Multipart ファイルアップロードの注意点

### 基本ルール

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

## まとめ — 判断チートシート

### 引数の渡し方

| 優先度          | 型       | 使う場面                       |
| --------------- | -------- | ------------------------------ |
| 1（デフォルト） | `&T`     | データを読むだけ               |
| 2               | `T`      | データを消費・移動する場合     |
| 3               | `&mut T` | データを変更する必要がある場合 |

> 迷ったら `&T` にする — コンパイラが必要に応じて教えてくれる。

### Arc の使い方

```mermaid
flowchart TD
    Q1{"複数ハンドラーで<br/>共有する？"} -->|NO| A1["Arc 不要<br/>ローカル変数でOK"]
    Q1 -->|YES| Q2{"その型が内部で<br/>Arc を持つ？<br/>（PgPool, reqwest::Client 等）"}
    Q2 -->|YES| A2["追加の Arc 不要<br/>そのまま AppState に入れる"]
    Q2 -->|NO| A3["Arc&lt;AppState&gt; でラップ"]
    A3 -->|"次の判断"| Q3{"書き込みが必要？"}
    Q3 -->|NO| A4["Arc&lt;AppState&gt; だけで十分"]
    Q3 -->|YES| A5["フィールド単位で<br/>Mutex / RwLock を追加"]
```

> 迷ったら `Arc<AppState>` だけで始める。書き込みが必要になったら、そのフィールドだけ `Mutex` / `RwLock` を追加。

### Extractor の順序

ハンドラーの引数は以下の順序で並べる:

1. `State(state)` — いつでもOK
2. `Path(id)` — いつでもOK
3. `Query(params)` — いつでもOK
4. **`Json(body)` / `Multipart`** — **必ず最後！**

> **理由**: `Json` / `Multipart` はリクエストボディを消費する。先に書くと後の Extractor がボディを読めなくなる。

### ライフタイムと Send

**ライフタイム注釈は必要？**
- ほぼ不要。引数・戻り値は全て owned 型を使う
- `tokio::spawn` 時のみ `'static` が必要 → `Arc::clone` + `move` パターンで解決

**Send エラーが出たら？**
- `.await` の前後で `!Send` な型（`Rc`, `MutexGuard`）を保持していないか確認
- `#[debug_handler]` を付けてエラーメッセージを改善

### async/await の注意点

- `.await` を忘れない（Future は遅延評価 — 呼んだだけでは実行されない）
- `std` のブロッキング操作を使わない:

| NG（ブロッキング）        | OK（非同期）                           |
| ------------------------- | -------------------------------------- |
| `std::thread::sleep`      | `tokio::time::sleep`                   |
| `std::fs::read`           | `tokio::fs::read`                      |
| CPU重い処理をそのまま実行 | `tokio::task::spawn_blocking` に逃がす |

### エラーハンドリング

**エラーの流れ:**

```mermaid
flowchart LR
    A["ライブラリエラー<br/>（sqlx::Error 等）"] -->|"From 変換<br/>（? 演算子が自動呼出）"| B["AppError"]
    B -->|"IntoResponse"| C["HTTP レスポンス<br/>（JSON）"]
```

- `?` 演算子は `From::from()` を呼ぶ
- `#[from]` は 1 型につき 1 つ、残りは手動 `From` impl

**Handler トレイトエラーが出たら？**
1. `async fn` か確認
2. 引数順序を確認（`Json` / `Multipart` は最後）
3. 戻り値が `IntoResponse` を実装しているか確認
4. `#[debug_handler]` を付けて原因を特定

### レスポンスの型選び

| 用途           | 戻り値型                                  |
| -------------- | ----------------------------------------- |
| JSON（200）    | `Result<Json<T>, AppError>`               |
| JSON + 201     | `Result<(StatusCode, Json<T>), AppError>` |
| ボディなし 204 | `Result<StatusCode, AppError>`            |
| ファイル等     | `Result<Response, AppError>`              |
| 分岐で型が違う | `.into_response()` で `Response` に統一   |

---

## 参考リンク

- [Axum 公式ドキュメント (State)](https://docs.rs/axum/0.8/axum/extract/struct.State.html)
- [Axum 公式ドキュメント (Extractor の順序)](https://docs.rs/axum/0.8/axum/extract/index.html#the-order-of-extractors)
- [sqlx PgPool のソースコード（内部 Arc の実装）](https://docs.rs/sqlx/0.8/sqlx/struct.Pool.html)
- [Tokio 公式 — Shared state](https://tokio.rs/tokio/tutorial/shared-state) — `std::sync::Mutex` vs `tokio::sync::Mutex` の判断基準
- [tokio-rs/tokio Discussion #7627](https://github.com/tokio-rs/tokio/discussions/7627) — なぜ `std::sync::Mutex` が通常好まれるか
- [このプロジェクトの Rust パターン集（基礎文法）](./rust-patterns-for-beginners.md)
