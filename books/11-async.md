# async/await・Arc・Send を理解したい

**目的**: Axum のハンドラーで必要となる非同期処理（async/await）、Arc による状態共有、Send/Sync 制約を理解する

> 第 10 章で Result/Option/? によるエラーハンドリングを学びました。本章では、Axum ハンドラーの裏側で動く非同期処理の仕組みと、Arc・Send の役割を解説します。

---

## Axum のリクエスト処理モデル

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

### プロセス・スレッド・タスクの違い

|              | プロセス                        | スレッド                          | 非同期タスク（Tokio）          |
| ------------ | ------------------------------- | --------------------------------- | ------------------------------ |
| 何か         | OS が管理する実行単位           | プロセス内の実行単位              | Tokio が管理する軽量な実行単位 |
| メモリ       | 独立（他プロセスと共有しない）  | 同じプロセス内で共有              | 同じプロセス内で共有           |
| 作成の重さ   | 重い（MB 単位）                 | 中程度（数 KB〜MB）               | 非常に軽い（数百バイト）       |
| 切替の重さ   | 重い（OS コンテキストスイッチ） | 中程度（OS コンテキストスイッチ） | 軽い（ユーザー空間で切替）     |
| 同時数の目安 | 数十〜数百                      | 数百〜数千                        | 数万〜数十万                   |
| 管理者       | OS                              | OS                                | Tokio ランタイム               |

Axum での対応関係:

```
1 プロセス（= Axum サーバー）
├─ N スレッド（= Tokio ワーカースレッドプール、CPU コア数分）
│   ├─ タスク A（リクエスト 1 の処理）
│   ├─ タスク B（リクエスト 2 の処理）
│   ├─ タスク C（リクエスト 3 の処理）
│   └─ ...数万タスクが少数のスレッド上で実行される
```

### よくある誤解

| よくある誤解                             | 実際の動き                                        |
| ---------------------------------------- | ------------------------------------------------- |
| リクエストごとにスレッドを作成する       | 起動時にスレッドプールを作成（固定数）            |
| 1 リクエスト = 1 スレッド                | 1 リクエスト = 1 非同期タスク（軽量）             |
| タスクは同じスレッドで最後まで実行される | `.await` の前後で別スレッドに移動する可能性がある |

この仕組みから、以下の要件が導かれます:

- **`Arc`**: タスクが複数スレッドで実行されるため、スレッド安全な共有が必要
- **`Send`**: タスクがスレッド間を移動するため、データも移動可能でなければならない

---

## Arc（参照カウント付きスマートポインタ）

`Arc<T>` は複数のスレッドから安全にデータを共有するための型です。Arc は **A**tomically **R**eference **C**ounted の略で、参照の数を追跡し、最後の参照がなくなったときにデータを解放します。

このプロジェクトでは `AppState`（DB プール、サービス、設定を保持する構造体）を `Arc` で包み、全ハンドラーから共有しています。

```rust
// lib.rs での型エイリアス定義
pub type SharedState = Arc<AppState>;
```

> **補足**: Axum 0.8 公式ドキュメントでは、フィールドごとに `Arc` で包み `AppState` に `#[derive(Clone)]` を付けるパターンも紹介されています。両パターンの比較は第 5 章を参照してください。

### Arc がなければどうなるか？

同じ `AppState` を複数のハンドラーで共有したい — これを素朴に実装しようとすると、Rust の所有権ルールに阻まれます。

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

Web サーバーは複数のリクエストを同時に処理するため、各ハンドラーが同じ `AppState` にアクセスするには `Arc` による共有が必要です。

> **補足**: このプロジェクトでは `type SharedState = Arc<AppState>` と定義しているため、`Arc` でラップし忘れると `expected Arc<AppState>, found AppState` という型不一致エラーが出ます。

### Arc vs Rc

| 型       | 正式名称                     | スレッド安全        | 用途                                |
| -------- | ---------------------------- | ------------------- | ----------------------------------- |
| `Arc<T>` | Atomically Reference Counted | あり（Atomic 操作） | マルチスレッド環境（Axum はこちら） |
| `Rc<T>`  | Reference Counted            | なし                | シングルスレッド環境のみ            |

Axum は各リクエストを別々のスレッド（正確には非同期タスク）で処理するため、**必ず `Arc` を使います**。`Rc` を使うとコンパイルエラーになります。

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

### Arc::clone() の処理の重さ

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

> Arc の Axum での具体的な使い分けフローチャートは [第5章 — Arc 判断フローチャート](05-state-di.md#arc-判断フローチャート--axum-での使い分け) を参照してください。

---

## async / await と Tokio

このプロジェクトの全ハンドラーは `async fn` として定義されています。`async` は「この関数は途中で一時停止できる」ことを意味し、`.await` がその一時停止ポイントです。

DB クエリやネットワーク通信などの I/O 待ちの間、スレッドは他のリクエストの処理に使われます。これにより、少ないスレッドで多数のリクエストを効率的に処理できます。

`#[tokio::main]` はエントリポイント（`main` 関数）を非同期ランタイム上で実行するためのマクロです。Tokio がスレッドプールとイベントループを管理します。

---

## Send / Sync — 非同期ハンドラーの落とし穴

### Send と Sync とは？

`Send` と `Sync` は **マーカートレイト**（メソッドを持たない、「印」としてのトレイト）です。型がスレッド間で安全に使えるかどうかをコンパイラに伝えます。

- **`Send`**: その型の値を **別のスレッドに移動** できることを保証する
- **`Sync`**: その型の **参照 `&T` を別のスレッドから読める** ことを保証する

| トレイト | 意味                   | 該当する型                             | 該当しない型                                     |
| -------- | ---------------------- | -------------------------------------- | ------------------------------------------------ |
| `Send`   | 別スレッドに移動可能   | `String`, `Vec<T>`, `Arc<T>`, `i32`    | `Rc<T>`（参照カウントが非Atomic）                |
| `Sync`   | 別スレッドから参照可能 | `i32`, `Arc<T>`, `std::sync::Mutex<T>` | `Cell<T>`, `RefCell<T>`（非Atomic な内部可変性） |

> **自分で実装する必要はありません。** コンパイラが構造体の全フィールドの型を見て、自動的に Send / Sync かどうかを判定します。全フィールドが Send なら、その構造体も Send になります。

### Send / Sync がなければどうなるか？

もし Send / Sync の仕組みがなければ、スレッド安全でない型を誤って別スレッドに渡してしまい、**実行時にデータ破壊やクラッシュ** が起きる可能性があります。Rust ではコンパイラがこれを **コンパイル時に検出** してくれます。

```rust
// ❌ コンパイルエラー — Rc は Send ではない
use std::rc::Rc;

pub async fn bad_handler() -> String {
    let data = Rc::new("共有データ".to_string());

    // .await の前後でスレッドが変わる可能性がある
    sqlx::query("SELECT 1").fetch_one(&pool).await;
    //                                       ^^^^^
    // ↑ この .await の後、別スレッドで再開される可能性がある
    //   Rc は Atomic でないため、別スレッドに移動すると参照カウントが壊れる

    data.to_string()  // ← Rc を .await の後にも使っている
}
```

コンパイラが以下のエラーを出します:

```
error: future cannot be sent between threads safely
   |
   = help: within `impl Future<Output = String>`, the trait `Send` is not satisfied
   = note: `Rc<String>` cannot be sent between threads safely
```

> **つまり Send / Sync は「実行時のバグをコンパイル時に防ぐ」安全装置です。** 実行してから壊れるのではなく、コンパイラが事前に教えてくれます。

### なぜ Axum ハンドラーで Send が必要なのか？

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

Axum の Send 関連のエラーメッセージは非常に読みにくいです。`#[debug_handler]` を使うと、エラーメッセージが劇的に改善されます。axum 0.8 では `#[axum::debug_handler]` として re-export されているため、`axum-macros` クレートを別途追加する必要はありません。

```rust
// axum 0.8 では #[axum::debug_handler] として re-export されているため、
// axum-macros を別途追加する必要はない。

#[axum::debug_handler]  // ← 開発時に追加すると Send エラーが分かりやすくなる
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // ...
}
```

> **このプロジェクトでは**: 全ハンドラーが `Arc<AppState>` と owned 型のみを使っているため Send 問題は発生しません。Send 問題が起きるのは、外部ライブラリの `!Send` な型を `.await` またぎで使う場合です。

---

## クロージャと move キーワードの基礎

> **本セクションについて**: クロージャは `tokio::spawn` や Iterator のコールバックなど、Axum 開発で頻出します。ここでは Axum 開発に必要な範囲に絞って解説します。クロージャ自体の網羅的な解説は [The Rust Programming Language Ch.13](https://doc.rust-lang.org/book/ch13-01-closures.html) を参照してください。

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

### FnOnce / FnMut / Fn — クロージャの分類

#### キャプチャの3つの方式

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

#### 関数が要求するクロージャの種類

| トレイト | 意味                           | 呼び出し回数 | 例                                   |
| -------- | ------------------------------ | ------------ | ------------------------------------ |
| `FnOnce` | キャプチャした値を消費してよい | 1回のみ      | `Option::map()`, `Result::map_err()` |
| `FnMut`  | キャプチャした値を変更してよい | 複数回       | `Iterator::for_each()`               |
| `Fn`     | キャプチャした値を読むだけ     | 複数回       | ―                                    |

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

**複雑なクロージャの例 — ネストしたイテレータ:**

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

#### 包含関係 — FnOnce / FnMut / Fn の2つの視点

FnOnce / FnMut / Fn には「関数が何を要求するか」と「クロージャがどこに渡せるか」の2つの視点があります。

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

> **Axum での実践**: `tokio::spawn` に渡すクロージャで `move` が必要な理由は [第4章 — tokio::spawn](04-handlers.md#tokiospawn-と-arcclone--move-パターン) を参照してください。

### まとめ — クロージャの使いどころ

> クロージャは外側の変数をキャプチャする場合に使い、不要な場合は関数参照を優先する（The Book Ch.13）

**Q1: クロージャを書くべき？ それとも関数をそのまま渡すべき？**

| コード                    | 改善後                  | 理由                                       |
| ------------------------- | ----------------------- | ------------------------------------------ |
| `\|x\| foo(x)`            | `foo`                   | 関数を呼ぶだけのクロージャは不要（Clippy） |
| `\|x\| x.into()`          | `Into::into`            | メソッド参照で十分（Clippy）               |
| `\|c\| c.ticket_id == id` | そのままクロージャで OK | 外部の変数 `id` をキャプチャしている       |

> Clippy が「不要なクロージャ」を警告してくれるので、基本的には Clippy に従えば OK です。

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

> 詳しくは第13章「変換パターン逆引き」も参照してください。

**Q2: FnOnce / FnMut / Fn のどれを使う？（関数の引数にクロージャを受け取る場合）**

| トレイト | 受け取れるクロージャ        | 呼び出し回数 | 使用例                   |
| -------- | --------------------------- | ------------ | ------------------------ |
| `FnOnce` | すべて（Fn, FnMut, FnOnce） | 1回だけ      | `Option::unwrap_or_else` |
| `FnMut`  | Fn と FnMut                 | 複数回       | `Iterator::map`          |
| `Fn`     | Fn のみ                     | 複数回       | ―                        |

- **自分で関数を書くとき**: 最も広く受け入れられる `FnOnce` を優先。複数回呼ぶ必要があれば `FnMut`、参照のみ必要なら `Fn`
- **標準ライブラリを使うとき**: シグネチャに書いてあるのでどの Fn トレイトかは気にしなくてよい

> **2つの視点があります（一見矛盾して見えますが、どちらも正しいです）:**
> - **関数を書く側**: `FnOnce` を要求すれば、どんなクロージャでも受け取れる（上の表）
> - **クロージャを渡す側**: `Fn` を満たすクロージャは、`FnOnce` にも `FnMut` にもどこにでも渡せる（[詳細は包含関係セクション](#包含関係--fnonce--fnmut--fn-の2つの視点)）

> **注意:** 「N 行を超えたら関数に切り出す」という行数の公式基準はありません。可読性の判断はチームの合意に委ねられています。

---

## State エクストラクタ

Axum では、ハンドラーの引数に特定の型を書くと、リクエストから自動的に値を取り出してくれます（**Extractor** パターン）。`State` はその一つで、アプリケーション全体の共有状態を受け取ります。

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

`State<T>` エクストラクタは、`with_state()` で登録した State を自動的に `clone()` してハンドラーに渡します。以下は axum 内部の動作イメージです。

```rust
// axum 内部の動作イメージ（実際のコードとは異なる擬似コード）
loop {
    // 1. クライアントからの HTTP リクエストを受け付ける（非同期で待機）
    let request = accept_request().await;

    // 2. Router が保持している state を clone() する
    //    → Arc<AppState> の参照カウントが +1 される（データのコピーは発生しない、超高速）
    //    → state_clone は元の state とは別の変数だが、同じ Heap データを指す
    let state_clone = state.clone();

    // 3. 新しい非同期タスクを生成してリクエストを処理
    //    → tokio::spawn() により、このリクエストは別タスクで並行処理される
    //    → async move により、state_clone の所有権がタスク内に移動する
    tokio::spawn(async move {
        // 4. State エクストラクタで state_clone をラップしてハンドラーに渡す
        //    → ハンドラー関数が State(state) として受け取る
        let response = handler(State(state_clone), request).await;

        // 5. ハンドラーの戻り値をクライアントに送信
        send_response(response).await;
    });
    // 6. タスク終了時、state_clone が drop される
    //    → 各フィールドの Arc の ref_count が -1 される
    //    → Router が持つ元の state は影響を受けない
}
```

各リクエストを処理する際、axum は内部で `state.clone()` を呼び出してハンドラーに渡します。`AppState` のフィールドが `Arc` や内部 Arc を持つ型（`PgPool` 等）であれば、この clone は参照カウントの増加のみで済みます。詳しくは [Arc（参照カウント付きスマートポインタ）](#arc参照カウント付きスマートポインタ) を参照してください。

---

## Evidence（参考公式ドキュメント）

> **Tokio チュートリアル** — "Tokio is an asynchronous runtime for the Rust programming language."
> https://tokio.rs/tokio/tutorial

> **std::sync::Arc** — "A thread-safe reference-counting pointer. The type Arc<T> provides shared ownership of a value of type T, allocated in the heap."
> https://doc.rust-lang.org/std/sync/struct.Arc.html

> **std::marker::Send** — "Types that can be transferred across thread boundaries."
> https://doc.rust-lang.org/std/marker/trait.Send.html

> **std::marker::Sync** — "Types for which it is safe to share references between threads."
> https://doc.rust-lang.org/std/marker/trait.Sync.html

> **Rust Book: Fearless Concurrency** — "Handling concurrent programming safely and efficiently is another of Rust's major goals."
> https://doc.rust-lang.org/book/ch16-00-concurrency.html
