# Rust パターン集（初心者向け）

このプロジェクトで使われている Rust 固有の概念やパターンをまとめたリファレンスです。他のドキュメントで「これは何？」と思ったときに参照してください。

> **Axum 固有のパターン**（State, Arc の使い分け、所有権の実践ルール等）は [Axum 実践パターンガイド](./axum-patterns-guide.md) にまとめています。

## Arc（参照カウント付きスマートポインタ）

`Arc<T>` は複数のスレッドから安全にデータを共有するための型です。Arc は **A**tomically **R**eference **C**ounted の略で、参照の数を追跡し、最後の参照がなくなったときにデータを解放します。

このプロジェクトでは `AppState`（DB プール、サービス、設定を保持する構造体）を `Arc` で包み、全ハンドラから共有しています。

```rust
// lib.rs での型エイリアス定義
pub type SharedState = Arc<AppState>;
```

### Arc がなければどうなるか？

同じ `AppState` を複数のハンドラで共有したい — これを素朴に実装しようとすると、Rust の所有権ルールに阻まれます。

```rust
// ❌ コンパイルエラー — Arc を使わない場合
let state = AppState { /* ... */ };

let router = Router::new()
    .route("/todos", get(list_todos(state)))
    //                                ^^^^^
    //                  state の所有権が list_todos() へ移動
    .route("/todos", post(create_todo(state)));
    //                                ^^^^^
    //    ❌ エラー: state はもう list_todos() のものなので使えない
```

コンパイラが以下のエラーを出します:

```
error[E0382]: use of moved value: `state`
   |
   |     let state = AppState {
   |         ----- move occurs because `state` has type `AppState`,
   |               which does not implement the `Copy` trait
   |
   |     list_todos(state);
   |                ----- value moved here
   |
   |     create_todo(state);
   |                 ^^^^^ value used here after move
```

`state` を `list_todos()` に渡した時点で所有権が移動し、`main()` のものではなくなります。そのため次の行で `create_todo(state)` と書いてもコンパイルエラーになります。これは実行時エラーではなく、**コンパイル時に Rust が防いでくれます**。

```rust
// ✅ Arc を使った解決策
let state = Arc::new(AppState { /* ... */ });

let router = Router::new()
    .route("/todos", get(list_todos(Arc::clone(&state))))
    //                              ^^^^^^^^^^^^^^^^^^
    //               参照カウント +1 するだけ（データはコピーしない）
    .route("/todos", post(create_todo(Arc::clone(&state))));
    //                                ^^^^^^^^^^^^^^^^^^
    //               同じデータへの参照をもう1つ作る → OK！
```

### Axum のリクエスト処理モデル

Axum は Tokio ランタイム上で動作します。リクエストがどう処理されるかを理解すると、`Arc` や `Send` が必要な理由が分かります。

```
サーバー起動
└─ Tokio がスレッドプールを作成（デフォルト: CPU コア数分）
   ├─ ワーカースレッド 1
   ├─ ワーカースレッド 2
   ├─ ...
   └─ ワーカースレッド N

リクエスト到着
└─ リクエストごとに「非同期タスク」を作成（スレッドではない、軽量）
   └─ 空いているワーカースレッドに割り当てられる
   └─ .await で待機中はスレッドを解放し、別のタスクを処理できる
   └─ .await 完了後、別のスレッドで再開されることもある
```

#### プロセス・スレッド・タスクの違い

|  | プロセス | スレッド | 非同期タスク（Tokio） |
| --- | --- | --- | --- |
| 何か | OS が管理する実行単位 | プロセス内の実行単位 | Tokio が管理する軽量な実行単位 |
| メモリ | 独立（他プロセスと共有しない） | 同じプロセス内で共有 | 同じプロセス内で共有 |
| 作成コスト | 重い（MB 単位） | 中程度（数 KB〜MB） | 非常に軽い（数百バイト） |
| 切替コスト | 重い（OS コンテキストスイッチ） | 中程度（OS コンテキストスイッチ） | 軽い（ユーザー空間で切替） |
| 同時数の目安 | 数十〜数百 | 数百〜数千 | 数万〜数十万 |
| 管理者 | OS | OS | Tokio ランタイム |

Axum での対応関係:

```
1 プロセス（= Axum サーバー）
├─ N スレッド（= Tokio ワーカースレッドプール、CPU コア数分）
│   ├─ タスク A（リクエスト 1 の処理）
│   ├─ タスク B（リクエスト 2 の処理）
│   ├─ タスク C（リクエスト 3 の処理）
│   └─ ...数万タスクが少数のスレッド上で実行される
```

#### よくある誤解

| よくある誤解                             | 実際の動き                                        |
| ---------------------------------------- | ------------------------------------------------- |
| リクエストごとにスレッドを作成する       | 起動時にスレッドプールを作成（固定数）            |
| 1 リクエスト = 1 スレッド                | 1 リクエスト = 1 非同期タスク（軽量）             |
| タスクは同じスレッドで最後まで実行される | `.await` の前後で別スレッドに移動する可能性がある |

この仕組みから、以下の要件が導かれます:

- **`Arc`**: タスクが複数スレッドで実行されるため、スレッド安全な共有が必要
- **`Send`**: タスクがスレッド間を移動するため、データも移動可能でなければならない

Web サーバーは複数のリクエストを同時に処理するため、各ハンドラが同じ `AppState` にアクセスするには `Arc` による共有が必要です。

> **補足**: このプロジェクトでは `type SharedState = Arc<AppState>` と定義しているため、`Arc` でラップし忘れると `expected Arc<AppState>, found AppState` という型不一致エラーが出ます。

### Arc vs Rc

| 型       | 正式名称                     | スレッド安全        | 用途                                |
| -------- | ---------------------------- | ------------------- | ----------------------------------- |
| `Arc<T>` | Atomically Reference Counted | あり（Atomic 操作） | マルチスレッド環境（Axum はこちら） |
| `Rc<T>`  | Reference Counted            | なし                | シングルスレッド環境のみ            |

Axum は各リクエストを別々のスレッド（正確には非同期タスク）で処理するため、**必ず `Arc` を使う**。`Rc` を使うとコンパイルエラーになります。

> **なぜ `Arc` があるのに `Rc` が存在するのか？**
>
> `Arc` は Atomic 操作で参照カウントを管理するため、スレッドをまたがない場合には不要なオーバーヘッドが発生します。
> スレッドをまたがないなら `Rc` の方が速いため、用途に応じて使い分けます。
>
> - スレッドをまたぐ → **`Arc`**（必須。`Rc` はコンパイルエラー）
> - スレッドをまたがない → **`Rc`** で十分（CLI ツール、シングルスレッド GUI 等）
>
> このプロジェクト（Axum）はマルチスレッドなので、常に `Arc` を使います。

> **Atomic 操作とは？**
>
> 「途中で割り込まれない、不可分な操作」のこと。
> 複数スレッドが同時に参照カウンタを +1/-1 しても、CPU の専用命令（compare-and-swap 等）が
> 「読む → 計算 → 書く」を一瞬で完了させるため、データ競合が起きません。
>
> | 方式 | 安全性 | 速度への影響 |
> | --- | --- | --- |
> | 普通の整数操作（`Rc`） | スレッド間で壊れる | ほぼなし |
> | Atomic 操作（`Arc`） | スレッド間で安全 | わずか（ロックなし） |
> | `Mutex` ロック | スレッド間で安全 | 大きめ（ロック取得/解放） |
>
> `Arc` は Atomic 操作だけで参照カウントを管理するため、`Mutex` より軽量です。

### Arc::clone() のコスト

`Arc::clone()` は **データ全体をコピーしない**。内部の参照カウンタ（整数値）をアトミック操作で +1 するだけなので、O(1) で非常に軽い処理です。

```rust
let state = Arc::new(AppState { ... });
let state2 = Arc::clone(&state);  // データはコピーされない。カウント: 1 → 2
let state3 = state.clone();       // 同じ意味。カウント: 2 → 3
// state, state2, state3 は全て同じ AppState を指している
```

### 内部 Arc を持つ型 — 追加の Arc は不要

一部のライブラリ型は、内部で既に `Arc` 相当の参照カウントを持っています。これらを `Arc<T>` でさらにラップするのは **二重 Arc** で不要です。

| 型                 | 内部 Arc あり？ | `Arc<T>` でラップすべきか？ |
| ------------------ | --------------- | --------------------------- |
| `PgPool` (sqlx)    | あり            | 不要（そのまま使う）        |
| `reqwest::Client`  | あり            | 不要（そのまま使う）        |
| `String`, `Vec<T>` | なし            | 必要に応じて                |

> Arc の Axum での具体的な使い分けフローチャートは [Axum 実践パターンガイド](./axum-patterns-guide.md#arc-判断フローチャート--axum-での使い分け) を参照してください。

## State エクストラクタ

Axum では、ハンドラの引数に特定の型を書くと、リクエストから自動的に値を取り出してくれます（**Extractor** パターン）。`State` はその一つで、アプリケーション全体の共有状態を受け取ります。

```rust
pub async fn list(
    State(state): State<SharedState>,  // ← Arc<AppState> を受け取る
    Query(params): Query<ListTicketsParams>,  // ← クエリ文字列をパース
) -> Result<Json<...>, AppError> {
    // state.db でDBにアクセス
}
```

`State(state)` の部分は**パターンマッチによる分割代入**です。`State` 構造体の中身を `state` という変数に取り出しています。

その他の Extractor:

| Extractor       | 取り出す対象             | 例                          |
| --------------- | ------------------------ | --------------------------- |
| `State(state)`  | アプリケーション共有状態 | DB プール、サービス         |
| `Path(id)`      | URL パスパラメータ       | `/api/tickets/{id}` の `id` |
| `Query(params)` | クエリ文字列             | `?status=open&page=1`       |
| `Json(body)`    | JSON リクエストボディ    | `{"title": "..."}`          |
| `Multipart`     | マルチパートフォーム     | ファイルアップロード        |

### axum 内部の動作イメージ

`State<T>` エクストラクタは、`with_state()` で登録した State を自動的に `clone()` してハンドラに渡します。以下は axum 内部の動作イメージです。

```rust
// axum 内部の動作イメージ（実際のコードとは異なる擬似コード）
loop {
    // 1. クライアントからの HTTP リクエストを受け付ける（非同期で待機）
    let request = accept_request().await;

    // 2. Router が保持している state を clone() する
    //    → 各フィールドの Arc::clone() が呼ばれる（ref_count +1 のみ、超高速）
    //    → state_clone は元の state とは別の変数だが、同じ Heap データを指す
    let state_clone = state.clone();

    // 3. 新しい非同期タスクを生成してリクエストを処理
    //    → tokio::spawn() により、このリクエストは別タスクで並行処理される
    //    → async move により、state_clone の所有権がタスク内に移動する
    tokio::spawn(async move {
        // 4. State エクストラクタで state_clone をラップしてハンドラに渡す
        //    → ハンドラ関数が State(state) として受け取る
        let response = handler(State(state_clone), request).await;

        // 5. ハンドラの戻り値をクライアントに送信
        send_response(response).await;
    });
    // 6. タスク終了時、state_clone が drop される
    //    → 各フィールドの Arc の ref_count が -1 される
    //    → Router が持つ元の state は影響を受けない
}
```

各リクエストを処理する際、axum は内部で `state.clone()` を呼び出してハンドラに渡します。`AppState` のフィールドが `Arc` や内部 Arc を持つ型（`PgPool` 等）であれば、この clone は参照カウントの増加のみで済みます。詳しくは [Arc（参照カウント付きスマートポインタ）](#arc参照カウント付きスマートポインタ) を参照してください。

## async / await と Tokio

このプロジェクトの全ハンドラは `async fn` として定義されています。`async` は「この関数は途中で一時停止できる」ことを意味し、`.await` がその一時停止ポイントです。

DB クエリやネットワーク通信などの I/O 待ちの間、スレッドは他のリクエストの処理に使われます。これにより、少ないスレッドで多数のリクエストを効率的に処理できます。

`#[tokio::main]` はエントリポイント（`main` 関数）を非同期ランタイム上で実行するためのマクロです。Tokio がスレッドプールとイベントループを管理します。

## Result<T, E> と ? 演算子

Rust には例外（try/catch）がなく、代わりに `Result<T, E>` 型でエラーを表現します。

- `Ok(value)` — 成功
- `Err(error)` — 失敗

`?` 演算子は「エラーなら即 return、成功なら値を取り出す」ショートカットです。

```rust
// ? がなければ match で書く必要がある
let row = sqlx::query_as::<_, Ticket>("SELECT ...")
    .fetch_optional(&state.db)
    .await?;  // sqlx::Error が発生したら AppError に変換して return
```

`?` が機能するためには、返り値の `Err` 型に変換できる `From` トレイトが実装されている必要があります。このプロジェクトでは `AppError` に `From<sqlx::Error>` 等が実装されています。詳しくは [エラーハンドリング](./error-handling.md) を参照してください。

## Option<T>

値があるかないかを表す型です。`null` の代わりに使います。

- `Some(value)` — 値がある
- `None` — 値がない

よく使うメソッド:

| メソッド                    | 動作                                                    |
| --------------------------- | ------------------------------------------------------- |
| `.is_some()` / `.is_none()` | 値の有無を bool で返す                                  |
| `.unwrap()`                 | 値を取り出す（None ならパニック。テスト以外では避ける） |
| `.unwrap_or(default)`       | 値がなければデフォルト値                                |
| `.ok_or_else(\|\| error)`   | None を Err に変換（`?` と組み合わせて使う）            |

### Option<Option\<T>> パターン

チケット更新で `category_id` フィールドに使われている特殊なパターンです。

| JSON                       | Rust の値          | 意味                          |
| -------------------------- | ------------------ | ----------------------------- |
| フィールドなし             | `None`             | 変更しない                    |
| `"category_id": null`      | `Some(None)`       | NULL にセット（カテゴリ解除） |
| `"category_id": "uuid..."` | `Some(Some(uuid))` | 新しい値にセット              |

これにより「送信されなかった」と「明示的に null を送った」を区別できます。実装は `backend/src/models/ticket.rs` の `UpdateTicketRequest` を参照してください。

## derive マクロ

`#[derive(...)]` は構造体に自動的にトレイト（インターフェース）実装を生成するマクロです。

| derive             | 効果                                               |
| ------------------ | -------------------------------------------------- |
| `Debug`            | `{:?}` フォーマットでのデバッグ出力                |
| `Clone`            | `.clone()` でコピーを作成可能にする                |
| `Serialize`        | Rust 構造体 → JSON 変換（serde）                   |
| `Deserialize`      | JSON → Rust 構造体変換（serde）                    |
| `sqlx::FromRow`    | DB の行 → Rust 構造体の自動マッピング              |
| `thiserror::Error` | エラー型の `Display` と `Error` トレイトを自動実装 |

## From トレイトと型変換

`From<A> for B` を実装すると、`A` 型から `B` 型への変換が `.into()` で呼べるようになります。

このプロジェクトでは、DB から取得した行（`TicketWithCategoryRow`）を API レスポンス用の構造体（`TicketWithCategory`）に変換する際に使っています。

```rust
// 使う側は .into() を呼ぶだけ
let ticket: TicketWithCategory = row.into();
```

なぜ 2 つの構造体が必要かは [モデルとデータベース](./models-and-database.md) で解説しています。

## クロージャとイテレータ

コレクションの変換に頻出するパターンです。

```rust
// Vec<Comment> を Vec<CommentWithAttachments> に変換
let comments_with_attachments: Vec<_> = comments
    .into_iter()        // イテレータに変換
    .map(|c| { ... })   // 各要素を変換（|c| はクロージャの引数）
    .collect();          // Vec に戻す
```

| メソッド             | 動作                                    |
| -------------------- | --------------------------------------- |
| `.into_iter()`       | 所有権を移動するイテレータ              |
| `.iter()`            | 参照のイテレータ                        |
| `.map(\|x\| ...)`    | 各要素を変換                            |
| `.filter(\|x\| ...)` | 条件に合う要素だけ残す                  |
| `.collect()`         | イテレータを Vec 等のコレクションに戻す |

## モジュールシステム

Rust のモジュールシステムはファイルシステムと連動しています。

- `mod.rs` — ディレクトリをモジュールとして認識させる
- `pub mod xxx;` — サブモジュール `xxx` を公開
- `use crate::xxx` — クレートルートからの絶対パスでインポート

`lib.rs` が `pub mod handlers;` と宣言すると、`handlers/mod.rs` が読み込まれ、その中の `pub mod tickets;` が `handlers/tickets.rs` を読み込みます。

## String と &str

| 型       | 所有権                 | 用途                             |
| -------- | ---------------------- | -------------------------------- |
| `String` | あり（ヒープ上に確保） | 構造体のフィールド、関数の戻り値 |
| `&str`   | なし（借用）           | 関数の引数、リテラル             |

構造体のフィールドには `String` を使い、関数の引数には `&str` を受け取るのが一般的なパターンです。`&str` → `String` の変換は `.to_string()` で行います。

## 所有権と借用（基本ルール）

Rust の最大の特徴は **所有権（Ownership）** システムです。全ての値には「所有者」が1つだけ存在し、所有者がスコープを抜けると値は自動的に解放されます。

### 3つの渡し方

| 書き方            | 名前                 | 意味               | 渡した後の元の変数 |
| ----------------- | -------------------- | ------------------ | ------------------ |
| `T`（値そのもの） | ムーブ（所有権移動） | 所有権を関数に渡す | **使えなくなる**   |
| `&T`              | 不変参照（借用）     | 読み取り専用で貸す | 使える             |
| `&mut T`          | 可変参照（可変借用） | 読み書き可能で貸す | ロック中は使えない |

```rust
let name = String::from("Alice");

// ムーブ: name の所有権が関数に移動
takes_ownership(name);
// println!("{}", name);  // ❌ コンパイルエラー！name はもう使えない

let name2 = String::from("Bob");

// 借用: name2 を参照で貸すだけ
borrows_reference(&name2);
println!("{}", name2);  // ✅ OK！name2 はまだ使える
```

### 実務での原則

```
まず &T（参照）で渡すことを考える。
所有権を渡す（T）のは「渡した先でデータを消費する必要がある」場合だけ。
```

> **「消費する」とは？** データを使い切って、もう元の場所では使えなくなることです。
>
> | 操作 | 消費する？ | 理由 |
> |---|---|---|
> | ファイル名を読んでログに出す | しない | 文字列を見ただけ |
> | バイト列を HTTP ボディとして送信 | **する** | データがネットワークに送り出される |
> | 値を `Vec` に `push` する | **する** | 値の所有権が `Vec` に移る |

> **関連セクション**: 所有権の移動が自動的にコピーになる型（`Copy`）と `.clone()` が必要な型の違いは [Clone vs Copy](#clone-vs-copy--いつ-clone-が必要か) を参照してください。
>
> Axum 開発での具体的な判断方法（フローチャート付き）は [Axum 実践パターンガイド](./axum-patterns-guide.md#所有権と借用--axum-開発での実践ルール) を参照してください。

## トレイト（trait）

トレイトは他の言語の **インターフェース** に相当します。型が「何ができるか」を定義します。

```rust
// トレイトの定義（「表示できる」能力を定義）
trait Greet {
    fn hello(&self) -> String;
}

// 型にトレイトを実装
struct User { name: String }
impl Greet for User {
    fn hello(&self) -> String {
        format!("こんにちは、{}さん", self.name)
    }
}
```

### このプロジェクトで使われている主要トレイト

| トレイト       | 定義元         | 意味                                                     |
| -------------- | -------------- | -------------------------------------------------------- |
| `IntoResponse` | Axum           | この型を HTTP レスポンスに変換できる                     |
| `FromRequest`  | Axum           | HTTP リクエストからこの型を取り出せる（Extractor）       |
| `From<A>`      | 標準ライブラリ | A 型からこの型に変換できる（`?` 演算子の自動変換に使用） |
| `Serialize`    | serde          | Rust 構造体 → JSON に変換できる                          |
| `Deserialize`  | serde          | JSON → Rust 構造体に変換できる                           |
| `Clone`        | 標準ライブラリ | `.clone()` でコピーを作れる                              |
| `Debug`        | 標準ライブラリ | `{:?}` でデバッグ出力できる                              |

## Clone vs Copy — いつ .clone() が必要か

### Copy トレイトと Clone トレイトの違い

| トレイト | コピーの方式                  | コスト                    | 明示的な呼び出し              |
| -------- | ----------------------------- | ------------------------- | ----------------------------- |
| `Copy`   | ビット単位の自動コピー        | O(1)・非常に軽い          | 不要（代入時に自動）          |
| `Clone`  | `.clone()` による明示的コピー | 型による（O(n) の場合も） | **必要**（`.clone()` を呼ぶ） |

### Copy できる型・できない型

| Copy できる（自動コピー）                | Copy できない（.clone() が必要） |
| ---------------------------------------- | -------------------------------- |
| `i32`, `u64`, `f64`, `bool`, `char`      | `String`（ヒープ上のデータ）     |
| `Uuid`（このプロジェクトで多用）         | `Vec<T>`（ヒープ上の配列）       |
| `&T`（参照は常に Copy）                  | `HashMap<K, V>`                  |
| タプル `(i32, bool)` ※全要素がCopyの場合 | `Box<T>`                         |

```rust
// Copy な型: 代入しても元の変数が使える
let id: Uuid = Uuid::new_v4();
let id2 = id;        // ← Uuid は Copy → ビットコピーが自動で行われる
println!("{id}");     // ✅ OK! id はまだ使える

// Copy でない型: 代入すると所有権が移動する
let name = String::from("チケットA");
let name2 = name;    // ← String は Copy ではない → 所有権が移動
// println!("{name}"); // ❌ コンパイルエラー！name の所有権は name2 に移動済み

// Clone を使って明示的にコピー
let name = String::from("チケットA");
let name2 = name.clone();  // ← 文字列の全バイトをコピー
println!("{name}");         // ✅ OK! name はまだ使える
```

### `derive(Clone)` が生成するコード

`#[derive(Clone)]` を構造体に付けると、コンパイラが自動的に `Clone` トレイトの実装を生成します。生成されるコードは**各フィールドの `.clone()` を再帰的に呼ぶ**ものです。

```rust
// このプロジェクトの AppState（lib.rs）
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub blob_service: BlobStorageService,
    pub ai_service: AiSummarizationService,
    pub config: AppConfig,
}

// ↑ derive(Clone) が自動生成するコードのイメージ:
impl Clone for AppState {
    fn clone(&self) -> Self {
        AppState {
            db: self.db.clone(),           // PgPool::clone() → 内部 Arc の ref_count +1
            blob_service: self.blob_service.clone(),
            ai_service: self.ai_service.clone(),
            config: self.config.clone(),
        }
    }
}
```

つまり `.clone()` のコストは**フィールドの型によって決まります**。

| 型                    | `.clone()` の動作              | コスト                          |
| --------------------- | ------------------------------ | ------------------------------- |
| `String`              | ヒープ上のバイト列を丸ごと複製 | **重い**（メモリ確保 + コピー） |
| `Vec<T>`              | 全要素を複製                   | **重い**                        |
| `Arc<T>`              | ref_count を +1 するだけ       | **極めて軽い**                  |
| `PgPool`              | 内部 Arc の ref_count +1       | **極めて軽い**                  |
| `reqwest::Client`     | 内部 Arc の ref_count +1       | **極めて軽い**                  |
| `i32`, `bool`, `Uuid` | ビットコピー（Copy）           | **極めて軽い**                  |

このプロジェクトの `AppState` は全フィールドが Arc や内部 Arc を持つ型なので、`state.clone()` は実質的に参照カウントの増加だけで済みます。これが [axum 内部の動作イメージ](#axum-内部の動作イメージ) で毎リクエスト `state.clone()` しても問題ない理由です。

### このプロジェクトで .clone() が使われる場面

```rust
// models/ticket.rs — Attachment に #[derive(Clone)] が付いている理由
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Attachment { ... }

// handlers/tickets.rs の fetch_ticket_detail 内
let ticket_attachments: Vec<Attachment> = all_attachments
    .iter()           // ← 参照のイテレータ（&Attachment）
    .filter(|a| a.ticket_id == Some(id) && a.comment_id.is_none())
    .cloned()         // ← &Attachment → Attachment にクローン
    .collect();
// ↑ all_attachments を後でまた使うため、所有権を奪う into_iter() ではなく
//   iter() + .cloned() で「参照からコピーを作る」パターンを使っている
```

### 変数シャドウイング — `.clone()` の代わりに使えるケース

```rust
// シャドウイング: 同じ名前で新しい変数を宣言（元の変数を「覆い隠す」）
let priority = body.priority.as_deref().unwrap_or("medium");
// ↑ priority は &str 型

let priority = priority.to_string();
// ↑ 同じ名前で String 型の新しい変数を宣言（シャドウイング）
// 元の &str の priority はもうアクセスできないが、メモリリークはしない
```

> **Copy/Clone の Axum での実践的な影響** については [Axum 実践パターンガイド — 所有権と借用](./axum-patterns-guide.md#所有権と借用--axum-開発での実践ルール) を参照してください。

## ライフタイム ('a) — 基本概念

### ライフタイムとは何か

ライフタイムは「参照が有効な期間」を表す注釈です。Rust のコンパイラ（借用チェッカー）は、参照が「既に解放されたデータ」を指していないことを保証します。

```rust
// ❌ ダングリング参照（解放済みデータへの参照）— Rust では発生しない
fn bad_function() -> &str {
    let s = String::from("hello");
    &s  // ← s はこの関数の終了時に解放される → &s は無効な参照になる
    // コンパイルエラー: `s` does not live long enough
}

// ✅ 所有権を返す（ライフタイムの問題を回避）
fn good_function() -> String {
    let s = String::from("hello");
    s  // ← 所有権を呼び出し元に移動 → 解放されない
}
```

### 関数シグネチャでのライフタイム注釈

複数の参照を受け取って参照を返す関数では、コンパイラがどの参照のライフタイムを使うか判断できない場合があります。

```rust
// コンパイラに「戻り値の参照は x と同じ期間有効」と伝える
fn longer<'a>(x: &'a str, y: &'a str) -> &'a str {
    //     ↑ ライフタイムパラメータ 'a を宣言
    if x.len() > y.len() { x } else { y }
}

// 使う側:
let result;
let x = String::from("long string");
{
    let y = String::from("hi");
    result = longer(&x, &y);
    println!("{result}");  // ✅ OK: x も y もまだ有効
}
// println!("{result}");   // ❌ y はスコープを抜けて解放済み
```

### `'static` ライフタイム

`'static` は「プログラムの全実行期間」を意味する特殊なライフタイムです。

```rust
// 文字列リテラルは 'static
let s: &'static str = "hello";  // ← バイナリに埋め込まれる → プログラム終了まで有効

// tokio::spawn は 'static を要求する
tokio::spawn(async move {
    // ここで使う全てのデータが 'static でなければならない
    // → 参照ではなく owned 型（所有権を持つ型）を move で渡す
});
```

### 省略規則 — 多くの場合は書かなくてよい

Rust のコンパイラはライフタイムを自動推論できるケースが多い（**ライフタイム省略規則**）:

```rust
// 以下の2つは同じ意味（コンパイラが自動推論）
fn first_word(s: &str) -> &str { ... }
fn first_word<'a>(s: &'a str) -> &'a str { ... }  // ← 明示的に書いた場合
```

> **Axum での実践**: Axum ハンドラーではライフタイム注釈はほぼ不要です。詳しくは [Axum 実践パターンガイド — ライフタイム](./axum-patterns-guide.md#ライフタイム--axum-ではほぼ不要な理由) を参照してください。

## Turbofish 構文 (::<>)

### Turbofish とは

`::<>` は Rust の **型パラメータを明示的に指定する構文** です。通常は型推論に任せられますが、コンパイラが型を推論できない場合に使います。

### よく使われるパターン

```rust
// ① collect — コンパイラがコレクションの型を推論できない場合
let numbers = vec!["1", "2", "3"];

// ❌ コンパイルエラー: collect は Vec<T>, HashSet<T> など複数の型に対応
// コンパイラはどれに変換すべきか分からない
let parsed = numbers.iter().map(|s| s.parse().unwrap()).collect();

// ✅ Turbofish で Vec を指定
let parsed = numbers.iter().map(|s| s.parse::<i32>().unwrap()).collect::<Vec<_>>();
//                                           ↑ i32 にパース       ↑ Vec に収集
//                                                                  _ はコンパイラに推論させる

// ✅ 型注釈でも同じことができる
let parsed: Vec<i32> = numbers.iter().map(|s| s.parse().unwrap()).collect();
```

### このプロジェクトでの Turbofish 使用例

```rust
// handlers/tickets.rs — sqlx::query_as で Turbofish を使用
let row = sqlx::query_as::<_, TicketWithCategoryRow>(...)
    //                   ↑  ↑
    //                   |  └ 2番目の型パラメータ: 返す構造体の型
    //                   └ 1番目の型パラメータ: DB ドライバー（_ でコンパイラに推論させる）
    .fetch_optional(&state.db)
    .await?;

// sqlx::query_scalar でも同じパターン
let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) ...")
    //                          ↑  ↑
    //                          |  └ スカラー値の型: i64
    //                          └ DB ドライバー: 推論に任せる
    .fetch_one(&state.db)
    .await?;
```

### いつ Turbofish が必要になるか

| 場面                                 | Turbofish が必要？   | 理由                         |
| ------------------------------------ | -------------------- | ---------------------------- |
| `"42".parse::<i32>()`                | 必要                 | パース先の型が不明           |
| `vec.iter().collect::<Vec<_>>()`     | 必要（または型注釈） | 収集先のコレクション型が不明 |
| `sqlx::query_as::<_, T>(...)`        | 必要                 | 戻り値の構造体型を指定       |
| `let x: i32 = "42".parse().unwrap()` | 不要                 | 型注釈から推論可能           |
| `vec.push(42)`                       | 不要                 | Vec の型から推論可能         |

## unwrap() を使ってはいけない場面

### `unwrap()` の危険性

`unwrap()` は `Option` の `None` や `Result` の `Err` に対して呼ぶと **パニック（プログラムのクラッシュ）** します。Web サーバーではパニックが発生すると **そのリクエストの処理が中断** されます。

```rust
// ❌ 危険: データがなければサーバーがパニック
let ticket = sqlx::query_as::<_, Ticket>(...)
    .fetch_optional(&state.db)
    .await?
    .unwrap();  // ← None ならパニック！

// ✅ 安全: エラーを返して適切に処理
let ticket = sqlx::query_as::<_, Ticket>(...)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("チケット".to_string()))?;
    //           ^^ || はクロージャ（引数0個の無名関数）。論理ORではない
    // ↑ None なら AppError::NotFound を返す（パニックしない）
    // ok_or_else はクロージャを使うことで、None のときだけエラー値を生成する（遅延評価）
```

### unwrap の代替手段

| メソッド                   | 動作                        | 使うべき場面                                                           |
| -------------------------- | --------------------------- | ---------------------------------------------------------------------- |
| `.unwrap()`                | None/Err でパニック         | **テストコードのみ**                                                   |
| `.expect("メッセージ")`    | パニック + エラーメッセージ | 「ここで None/Err は論理的にありえない」場合（理由をメッセージに記載） |
| `.unwrap_or(デフォルト値)` | None ならデフォルト値       | フォールバック値がある場合                                             |
| `.unwrap_or_else(\|\| 式)` | None なら式を評価           | デフォルト値の計算にコストがある場合                                   |
| `.unwrap_or_default()`     | None なら型のデフォルト値   | `Default` トレイト実装済みの型                                         |
| `?` 演算子                 | Err/None を即 return        | 関数の戻り値が Result/Option の場合                                    |
| `if let Some(x)`           | パターンマッチ              | None の場合に別の処理をする場合                                        |

### このプロジェクトでの安全なパターン

```rust
// handlers/attachments.rs — unwrap_or でフォールバック
let file_name = field
    .file_name()
    .unwrap_or("unknown")       // ← ファイル名がなければ "unknown"
    .to_string();

let content_type = field
    .content_type()
    .unwrap_or("application/octet-stream")  // ← Content-Type がなければデフォルト
    .to_string();

// handlers/tickets.rs — unwrap_or でデフォルト値
let priority = body.priority.as_deref().unwrap_or("medium");
//                                      ↑ priority が None なら "medium"

let page = params.page.unwrap_or(1).max(1);
//                     ↑ page が None なら 1、0以下なら1に補正
```

### `expect()` が許容される場面

```rust
// 起動時の設定読み込み — ここで失敗したらサーバーを起動する意味がない
let database_url = std::env::var("DATABASE_URL")
    .expect("DATABASE_URL 環境変数が設定されていません");
// ↑ サーバー起動時の失敗はパニックで即終了してOK
// ↑ expect のメッセージで「何が問題か」を明確にする
```

## クロージャと move キーワードの基礎

### クロージャとは

クロージャは **無名関数**（名前のない関数）で、周囲の変数を「キャプチャ」（取り込み）できます。`|引数| 式` の形式で書きます。

**引数の数による構文（JavaScript との比較）:**

| 引数の数 | Rust            | JavaScript       |
| -------- | --------------- | ---------------- |
| 0個      | `\|\| expr`     | `() => expr`     |
| 1個      | `\|x\| expr`    | `(x) => expr`    |
| 2個      | `\|x, y\| expr` | `(x, y) => expr` |

> **注意:** `||` は論理OR演算子と同じ記号ですが、文脈で意味が異なります。

```rust
// || がクロージャの場合（引数が0個の無名関数）
.ok_or_else(|| AppError::NotFound("チケット".to_string()))
//           ^^ クロージャ: 「引数なしで、この式を実行する」

// || が論理OR演算子の場合
if a || b { ... }
//   ^^ 論理OR: 「a または b が true なら」

// | がパターンORの場合（match の分岐をまとめる）
match status {
    "open" | "in_progress" => { ... }
//         ^ パターンOR: 「"open" または "in_progress" なら」
}
```

**`ok_or_else(|| ...)` がクロージャを使う理由 — 遅延評価:**

```rust
// ok_or — 値を直接渡す → Some でも常にエラー値が生成される（無駄）
.ok_or(AppError::NotFound("チケット".to_string()))

// ok_or_else — クロージャを渡す → None のときだけエラー値が生成される（効率的）
.ok_or_else(|| AppError::NotFound("チケット".to_string()))
//           ^^ この || は「引数なしのクロージャ」
```

```rust
// 通常の関数
fn add_one(x: i32) -> i32 { x + 1 }

// クロージャ（同じことをする）
let add_one = |x: i32| x + 1;

// クロージャは周囲の変数をキャプチャできる
let offset = 10;
let add_offset = |x: i32| x + offset;  // ← offset をキャプチャ
println!("{}", add_offset(5));  // → 15
```

### キャプチャの3つの方式

| キャプチャ方式                   | Rust が使うトレイト | いつ使われるか                  |
| -------------------------------- | ------------------- | ------------------------------- |
| 参照でキャプチャ（`&T`）         | `Fn`                | 変数を読むだけ                  |
| 可変参照でキャプチャ（`&mut T`） | `FnMut`             | 変数を変更する                  |
| 所有権を移動（`T`）              | `FnOnce`            | 変数を消費する（1回だけ呼べる） |

```rust
let name = String::from("Alice");

// Fn: 参照でキャプチャ（name を読むだけ）
let greet = || println!("Hello, {name}");
greet();
greet();          // ✅ 何度でも呼べる
println!("{name}"); // ✅ name はまだ使える

// FnMut: 可変参照でキャプチャ
let mut count = 0;
let mut increment = || count += 1;
increment();
increment();      // ✅ 何度でも呼べる

// FnOnce: 所有権を消費（1回のみ）
let name = String::from("Alice");
let consume = || drop(name);  // ← name の所有権をドロップ
consume();
// consume();     // ❌ コンパイルエラー: name はもう消費済み
```

### `move` キーワード — 所有権を強制移動

`move` を付けると、クロージャは変数の **所有権を強制的に取得** します（参照ではなく値そのものを移動）。

```rust
let name = String::from("Alice");

// move なし: 参照でキャプチャ
let greet = || println!("{name}");
println!("{name}");  // ✅ name はまだ使える

// move あり: 所有権を移動
let greet = move || println!("{name}");
// println!("{name}");  // ❌ name の所有権は greet に移動済み
```

### クロージャ vs 名前付き関数 — 使い分けの公式ガイダンス

クロージャと名前付き関数のどちらを使うべきかは、公式ドキュメントやツールが明確な指針を示しています。

#### The Book（The Rust Programming Language）Chapter 13

- クロージャは `fn` と異なり**型注釈が不要** → 短い文脈で使うことを前提とした設計
- **クロージャの外側の変数を使わない場合は、関数ポインタやトレイトメソッド参照を優先する**

```rust
// ✅ クロージャの外側の変数を使う必要がある → クロージャが適切
let target_id = ticket_id;
let filtered: Vec<_> = comments.iter()
    .filter(|c| c.ticket_id == target_id)  // ← target_id をキャプチャ
    .collect();

// ✅ 複数フィールドを構築する → クロージャが適切
.map(|row| TicketWithCategory {
    id: row.id,
    title: row.title,
    category_name: row.category_name,
})
```

#### Clippy（公式リンター）の関連 lint

Clippy は**不要なクロージャ**を自動検出して警告します:

```rust
// ❌ Clippy 警告: redundant_closure
// クロージャが単に関数を呼ぶだけなら、関数を直接渡す
let tickets: Vec<Ticket> = rows.into_iter().map(|row| row.into()).collect();

// ✅ トレイトメソッド参照を使う（Clippy 推奨）
let tickets: Vec<Ticket> = rows.into_iter().map(Into::into).collect();

// ❌ Clippy 警告: redundant_closure_for_method_calls
let names: Vec<&str> = items.iter().map(|item| item.as_str()).collect();

// ✅ メソッド参照を使う（Clippy 推奨）
let names: Vec<&str> = items.iter().map(String::as_str).collect();
```

> 詳しくは [チートシート — `Into::into` クロージャの省略](./rust-tips-cheatsheet.md#intointo--クロージャの省略) も参照してください。

#### API Guidelines — ライブラリがクロージャを受け取る場合

ライブラリ API を設計する際は、できるだけ一般的な Fn トレイトを受け取ります:

- `FnOnce`（最も一般的）→ `FnMut` → `Fn`（最も制約が厳しい）
- 呼び出し側が柔軟に使えるよう、要件を満たす最も一般的なトレイトを選ぶ

#### まとめ — いつクロージャを使い、いつ関数参照を使うか

| 状況                       | 推奨                      | 根拠                                        |
| -------------------------- | ------------------------- | ------------------------------------------- |
| `\|x\| foo(x)`             | `foo` に置き換え          | Clippy `redundant_closure`                  |
| `\|x\| x.method()`         | `Type::method` に置き換え | Clippy `redundant_closure_for_method_calls` |
| 外側の変数を使う必要がある | クロージャを使う          | The Book Ch.13 — クロージャの本来の用途     |
| 複数フィールドの構築等     | クロージャで OK           | 関数に切り出す行数閾値の公式基準はない      |

> **注意:** 「N 行を超えたら関数に切り出す」という行数の公式基準はありません。Rust Style Guide, API Guidelines, Clippy のいずれにもそのようなルールは定められていません。可読性の判断はチームの合意に委ねられています。

### このプロジェクトでのクロージャ使用例

```rust
// handlers/tickets.rs — イテレータの map にクロージャを渡す
let comments_with_attachments: Vec<CommentWithAttachments> = comments
    .into_iter()
    .map(|c| {                          // ← |c| がクロージャの引数
        let comment_attachments: Vec<Attachment> = all_attachments
            .iter()
            .filter(|a| a.comment_id == Some(c.id))  // ← ネストしたクロージャ
            .cloned()
            .collect();
        CommentWithAttachments {
            id: c.id,
            ticket_id: c.ticket_id,
            body: c.body,
            created_at: c.created_at,
            attachments: comment_attachments,
        }
    })
    .collect();
```

### FnOnce / FnMut / Fn — 関数が要求するクロージャの種類

| トレイト | 意味                           | 呼び出し回数 | 例                                   |
| -------- | ------------------------------ | ------------ | ------------------------------------ |
| `FnOnce` | キャプチャした値を消費してよい | 1回のみ      | `Option::map()`, `Result::map_err()` |
| `FnMut`  | キャプチャした値を変更してよい | 複数回       | `Iterator::for_each()`               |
| `Fn`     | キャプチャした値を読むだけ     | 複数回       | `Iterator::filter()`                 |

関数やメソッドがクロージャを引数に取るとき、`FnOnce` / `FnMut` / `Fn` のどれを要求するかで、クロージャに許可される操作が決まります。JavaScript にはこの区別がないため、Rust 固有の概念です。

#### プロジェクトでの実例

**FnOnce — 最大1回だけ呼ばれるクロージャ:**

```rust
// ok_or_else は FnOnce を要求 → None のときだけ1回呼ばれる
// handlers/categories.rs
let category = sqlx::query_as::<_, Category>("SELECT ...")
    .fetch_optional(&state.db).await?
    .ok_or_else(|| AppError::NotFound("カテゴリ".to_string()))?;
//               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//               このクロージャは None のときだけ 1回 実行される
//               → 値を消費しても問題ない（もう呼ばれないから）

// unwrap_or_else も FnOnce → Err のときだけ1回呼ばれる
// config.rs
let host = env::var("SERVER_HOST")
    .unwrap_or_else(|_| "0.0.0.0".to_string());
//                  ^^^^^^^^^^^^^^^^^^^^^^^^^^
//                  Err のときだけ 1回 実行される
```

**FnMut — 各要素ごとに繰り返し呼ばれるクロージャ:**

```rust
// filter は FnMut を要求 → 要素の数だけ繰り返し呼ばれる
// handlers/tickets.rs
let ticket_attachments: Vec<Attachment> = all_attachments
    .iter()
    .filter(|a| a.comment_id.is_none())
//          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//          all_attachments の要素が 10 個あれば 10回 呼ばれる
//          → 外側の変数を変更してもOK（FnMut だから）
    .cloned()
    .collect();

// map も FnMut を要求 → 各要素を変換するために繰り返し呼ばれる
// handlers/dashboard.rs
let categories: Vec<CategoryCount> = category_rows
    .into_iter()
    .map(|r| CategoryCount {
//       ^^^^^^^^^^^^^^^^^^^^
//       category_rows の要素ごとに 1回ずつ 呼ばれる
        category_name: r.category_name.unwrap_or_else(|| "未分類".to_string()),
        count: r.count,
    })
    .collect();
```

**Fn — 外側の変数を一切変更しないクロージャ:**

```rust
// Into::into は純粋な関数参照 → Fn を満たす（状態を変更しない）
// handlers/tickets.rs
let tickets: Vec<TicketWithCategory> = rows
    .into_iter()
    .map(Into::into)  // 外側の変数をキャプチャしない純粋関数
    .collect();
```

#### 包含関係 — なぜ `Fn` のクロージャが最も多くの場所で使えるか

```
Fn ⊂ FnMut ⊂ FnOnce（Fn は FnMut の条件も FnOnce の条件も満たす）
```

**関数が受け付けるクロージャ**（関数側の視点）:

| 関数が要求するトレイト | 渡せるクロージャ                                             |
| ---------------------- | ------------------------------------------------------------ |
| `FnOnce`               | どんなクロージャでも渡せる（最も制約が緩い）                 |
| `FnMut`                | 外側の変数を読むだけ or 変更する クロージャ                  |
| `Fn`                   | 外側の変数を**読むだけ**のクロージャのみ（最も制約が厳しい） |

**クロージャが渡せる先**（クロージャ側の視点）:

| クロージャの種類    | 渡せる先                                                     |
| ------------------- | ------------------------------------------------------------ |
| `Fn` を満たす       | `Fn` / `FnMut` / `FnOnce` どこにでも渡せる（**最も汎用的**） |
| `FnMut` を満たす    | `FnMut` / `FnOnce` に渡せる                                  |
| `FnOnce` のみ満たす | `FnOnce` にしか渡せない（**最も限定的**）                    |

つまり、`Fn` を要求する**関数**は制約が厳しい（読むだけのクロージャしか受け付けない）一方で、`Fn` を満たす**クロージャ**はどこにでも渡せるので最も汎用的です。

#### シグネチャの読み方 — どのメソッドがどのトレイトを要求するか

メソッドのシグネチャ（型注釈）を見ると、どのトレイトが要求されているかが分かります。

**例1: `ok_or_else` のシグネチャ**

```rust
pub fn ok_or_else<E, F: FnOnce() -> E>(self, err: F) -> Result<T, E>
//                    ^^^^^^^^^^^^^^^^
//                    F: FnOnce() -> E の読み方:
//                      FnOnce → 最大1回だけ呼ばれるクロージャ
//                      ()     → 引数なし
//                      -> E   → エラー型 E を返す
```

**例2: `filter` のシグネチャ**

```rust
fn filter<P>(self, predicate: P) -> Filter<Self, P>
where
    P: FnMut(&Self::Item) -> bool,
//     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//     P: FnMut(&Self::Item) -> bool の読み方:
//       FnMut       → 各要素ごとに繰り返し呼ばれるクロージャ
//       &Self::Item → 各要素の参照を受け取る
//       -> bool     → true（残す）/ false（除外する）を返す
```

> **確認方法のヒント**:
> - **VSCode + rust-analyzer**: メソッド名にカーソルを合わせるとシグネチャがホバー表示されます
> - **コンパイラ**: 間違ったクロージャを渡すと「expected a closure that implements `FnMut`」のようなエラーが出るので、間違えても安心です

> **Axum での実践**: `tokio::spawn` に渡すクロージャで `move` が必要な理由は [Axum 実践パターンガイド — tokio::spawn](./axum-patterns-guide.md#tokiospawn-と-arcclone--move-パターン) を参照してください。

---

## 次に読む

実践的な変換パターンやよく使うイディオムは **[Rust / Axum 実践チートシート](./rust-tips-cheatsheet.md)** にまとめています。「この書き方、何をしているの？」と思ったときに引いてください。
