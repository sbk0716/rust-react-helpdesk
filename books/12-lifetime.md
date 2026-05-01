# ライフタイムを理解したい

**目的**: Axum 開発で遭遇するライフタイム関連の問題を解決する。結論: Axum ではほぼ不要だが、'static 制約と Turbofish は知っておくべき

---

> 第11章でトレイトとジェネリクスを学びました。本章では、ジェネリクスと密接に関わるライフタイムの概念を理解し、Axum 開発で遭遇する `'static` 制約や Turbofish 構文に対応できるようにします。

## ライフタイム ('a) — 基本概念

> **たとえ**: 図書館で借りた本（= 参照）は、図書館が閉館（= データ解放）したら読めない。
> Rust のライフタイムは「この本はいつまで読めるか」をコンパイラがチェックする仕組み。

### ライフタイムとは何か

ライフタイムは「参照が有効な期間」を表す注釈です。Rust のコンパイラ（借用チェッカー）は、参照が「既に解放されたデータ」を指していないことをコンパイル時に保証します。これにより C/C++ で起きがちな「解放済みメモリへのアクセス」が原理的に発生しません。

まずは基本から — Rust の変数はスコープ（`{}`）を抜けると自動で解放されます。

```rust
// 変数はスコープを抜けると自動で解放される
{
    let s = String::from("hello");
    println!("{s}");  // ✅ s はまだ有効
}
// println!("{s}");    // ❌ s はスコープを抜けて解放済み → コンパイルエラー
```

この仕組みがあるため、「スコープを抜けた変数への参照」を返そうとするとエラーになります。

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

複数の参照を受け取って参照を返す関数では、コンパイラがどの参照のライフタイムを使うか判断できない場合があります。そのとき、**ライフタイムパラメータ**で明示します。

#### 構文の読み方

`'a` という「名札」を作り、引数と戻り値に貼ることで寿命を紐づけます。ジェネリクスの `<T>` と同じ仕組みです。

| 部分         | 書く場所     | 意味                                                   |
| ------------ | ------------ | ------------------------------------------------------ |
| `<'a>`       | 関数名の直後 | ライフタイム `'a` を**宣言**（`<T>` と同じ位置）       |
| `x: &'a str` | 引数         | この参照は `'a` の期間有効                             |
| `-> &'a str` | 戻り値       | 戻り値も `'a` の期間有効（= 引数と同じ期間だけ使える） |

#### 例①: 引数が1つ → ライフタイム注釈は不要

```rust
// 参照の入力が1つしかないので、コンパイラが自動推論できる
fn first_word(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}
```

引数の参照が1つだけなら、戻り値のライフタイムはその引数と同じだとコンパイラが判断できます（**ライフタイム省略規則**）。「不要」は「書いてはいけない」ではなく「書かなくても大丈夫」という意味で、明示的に書いても同じ意味になります。

```rust
// 上と同じ意味 — 明示的に書いてもエラーにならない
fn first_word<'a>(s: &'a str) -> &'a str {
    s.split_whitespace().next().unwrap_or("")
}
```

```rust
// 使う側（省略版・明示版どちらで定義しても呼び方は同じ）:
let text = String::from("Hello World");
let word = first_word(&text);  // ← ライフタイムを書く必要はない
println!("{word}");  // ✅ "Hello" — text がまだ有効なので使える

drop(text);          // text を手動で解放
// println!("{word}"); // ❌ text が解放済み → word も無効
```

> **ポイント**: ライフタイム注釈は**関数を定義する側**の話です。呼ぶ側は注釈の有無に関係なく同じ書き方で呼べます。

#### 例②: 引数が複数 → 注釈が必要

注釈なしだと、コンパイラは戻り値が x 由来なのか y 由来なのかすらわかりません。

```rust
// ❌ 注釈なし → コンパイラは戻り値がどの引数に関係するかわからない
fn longer(x: &str, y: &str) -> &str { ... }  // コンパイルエラー！

// ✅ 注釈あり → 「戻り値は x と y の両方に関係する」と教える
fn longer<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}
```

ライフタイム注釈は「何年何月まで有効」を指定するのではなく、「**この引数とこの戻り値は同じグループ**」という**つながり**を教えるものです。具体的な期間はコンパイラが呼び出し箇所ごとに自動計算します。

| 誰が             | 何をする                                                     |
| ---------------- | ------------------------------------------------------------ |
| **人間**（注釈） | 「戻り値は x と y に**関係がある**」というつながりを教える   |
| **コンパイラ**   | そのつながりを元に「短い方に合わせよう」と制約を自動計算する |

#### 例③: 構造体が参照を持つ → 注釈が必要

```rust
// 「この構造体は、'a の期間有効なデータへの参照を持つ」という意味
struct Excerpt<'a> {
    text: &'a str,
}

let novel = String::from("むかしむかし...");
let exc = Excerpt { text: &novel };  // novel が生きている間だけ exc を使える
```

構造体が参照をフィールドに持つ場合も、その参照の寿命を明示する必要があります。

#### 使う側のコード — なぜライフタイムが重要か

```rust
let result;
let x = String::from("long string");
{
    let y = String::from("hi");
    result = longer(&x, &y);
    println!("{result}");  // ✅ OK: x も y もまだ有効
}
// println!("{result}");   // ❌ y はスコープを抜けて解放済み
```

`'a` は x と y の**短い方**（= y）に解決されるため、y のスコープを抜けた後は `result` も無効になります。この解決はコンパイラが自動で行うため、呼ぶ側が `'a` を指定する必要はありません（例①と同じく、ライフタイム注釈は定義側の話です）。

### `'static` ライフタイム

`'static` は「プログラムの全実行期間」を意味する特殊なライフタイムです。

```rust
// 文字列リテラルは 'static
let s: &'static str = "hello";  // ← バイナリに埋め込まれる → プログラム終了まで有効
```

`tokio::spawn` で作ったタスクは**いつ終わるかわからない**ため、タスク内で使うデータは `'static` を満たす必要があります。実務上は `String` や `Arc<T>` のような owned 型を `move` で渡すのが最も一般的なパターンです（`&'static str` のような `'static` 参照も条件を満たしますが、動的データには使えません）。

```rust
let name = String::from("チケットA");

// ❌ 参照を渡す → タスクより先に name が解放される可能性
tokio::spawn(async {
    println!("{name}");  // コンパイルエラー！
});

// ✅ move で所有権を渡す → タスクが name を所有するので安全
tokio::spawn(async move {
    println!("{name}");  // OK: name の所有権はタスク内に移動済み
});
// println!("{name}");   // ❌ name は move 済みなので使えない
```

> **まとめ**: ライフタイムは「参照がいつまで使えるか」のルール。
> 多くの場合コンパイラが自動推論するので書く必要はない。
> 書く必要がある場合はコンパイラがエラーで教えてくれるので、最初から暗記する必要はない。

> **Axum での実践**: Axum ハンドラーではライフタイム注釈はほぼ不要です。詳しくは [ライフタイム — Axum ではほぼ不要な理由](#ライフタイム--axum-ではほぼ不要な理由) を参照してください。

## ライフタイム — Axum ではほぼ不要な理由

> **基礎概念**: ライフタイムとは何か（`'a` の意味、`'static` の意味）は [ライフタイム ('a) — 基本概念](#ライフタイム-a--基本概念) を参照してください。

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

Axum 開発中にライフタイム注釈が必要かどうかを判断するフローです。

```mermaid
flowchart TD
    Start["Axum ハンドラーを書いている"] -->|"まず確認"| Q1{"ライフタイム注釈<br/>'a が必要？"}

    Q1 -->|"ハンドラーの引数/戻り値"| NoLifetime["不要 ✅<br/>Axum Extractor は<br/>全て owned 型を返す"]

    Q1 -->|"tokio::spawn のクロージャ"| Static["'static が必要<br/>Arc::clone → move<br/>パターンを使う"]

    Q1 -->|"ヘルパー関数が<br/>参照を受け取る"| Helper["必要になることがある<br/>ただし大半は省略可能<br/>（コンパイラが推論）"]

    Static -->|"具体例"| SpawnExample["let state = Arc::clone(&state);<br/>tokio::spawn(async move {<br/>  state.db ...<br/>});"]

    Helper -->|"具体例"| HelperExample["async fn fetch_ticket_detail(<br/>  state: &amp;AppState, // ← 参照だがライフタイム省略可<br/>  id: Uuid,<br/>) -> Result&lt;...&gt;"]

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

`tokio::spawn` が `'static` を要求する基本は [`'static` ライフタイム](#static-ライフタイム) で解説しています。ここではこのプロジェクトでの実践パターンを示します。

```rust
// ❌ 参照を spawn に渡すとエラー
pub async fn bad_example(State(state): State<SharedState>) {
    let db = &state.db;  // ← 参照
    tokio::spawn(async {
        db.fetch_one(...).await  // ❌ db は参照 → 'static ではない
    });
}

// ✅ Arc::clone して move で渡す（このプロジェクトの標準パターン）
pub async fn good_example(State(state): State<SharedState>) {
    let state = Arc::clone(&state);  // ← 所有権を持つ新しい Arc
    tokio::spawn(async move {
        state.db.fetch_one(...).await  // ✅ state は move された owned 型
    });
}
```

> **まとめ**: Axum ハンドラーは owned 型のみ → ライフタイム不要。
> `tokio::spawn` だけは `Arc::clone` + `move` パターンで対応。

## Turbofish 構文 (::<>)

> Turbofish はジェネリクスの型パラメータを明示する構文であり、ライフタイムパラメータと同じ `<>` 記法を共有するため本章で併せて解説します。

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
//                                            ↑ i32 にパース               ↑ Vec に収集
//                                                                           _ はコンパイラに推論させる

// ✅ 型注釈でも同じことができる
let parsed: Vec<i32> = numbers.iter().map(|s| s.parse().unwrap()).collect();
```

### このプロジェクトでの Turbofish 使用例

```rust
// handlers/tickets.rs — sqlx::query_as で Turbofish を使用
let row = sqlx::query_as::<_, TicketWithCategoryRow>(...)
    //                     ↑  ↑
    //                     |  └ 2番目の型パラメータ: 返す構造体の型
    //                     └ 1番目の型パラメータ: DB ドライバー（_ でコンパイラに推論させる）
    .fetch_optional(&state.db)
    .await?;

// sqlx::query_scalar でも同じパターン
let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) ...")
    //                           ↑  ↑
    //                           |  └ スカラー値の型: i64
    //                           └ DB ドライバー: 推論に任せる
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

> `parse()` や `as`、`From`/`Into` など型変換パターンの詳細は第13章「変換パターン逆引き」を参照してください。

## クイックリファレンス — ライフタイムと Send

**ライフタイム注釈は必要？**
- ほぼ不要。引数・戻り値は全て owned 型を使う
- `tokio::spawn` 時のみ `'static` が必要 → `Arc::clone` + `move` パターンで解決

**Send エラーが出たら？**
- `.await` の前後で `!Send` な型（`Rc`, `MutexGuard`）を保持していないか確認
- `#[debug_handler]` を付けてエラーメッセージを改善

> 第 4 部（Rust 基礎）はここまでです。続く第 5 部では、開発中に手元に置いて使える逆引きチートシート（変換パターン・ライブラリ）を提供します。

---

## Evidence（参考公式ドキュメント）

> **Rust Book: ライフタイム** — "Lifetimes are another kind of generic that we've already been using. Rather than ensuring that a type has the behavior we want, lifetimes ensure that references are valid as long as we need them to be."
> https://doc.rust-lang.org/book/ch10-03-lifetime-syntax.html

> **Rust Book: The Static Lifetime** — "One special lifetime we need to discuss is 'static, which denotes that the affected reference can live for the entire duration of the program."
> https://doc.rust-lang.org/book/ch10-03-lifetime-syntax.html#the-static-lifetime

> **tokio::task::spawn** — "The spawned task may execute on the current thread, or it may be sent to a different thread to be executed. The task must implement Send + 'static."
> https://docs.rs/tokio/latest/tokio/task/fn.spawn.html
