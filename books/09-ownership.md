# 所有権・借用を理解したい

**目的**: Axum ハンドラー開発で頻出する所有権・借用・Clone/Copy のパターンを押さえる

> 第 3 部（第 1〜8 章）で Axum API 開発の実践パターンを一通り学びました。ここからの第 4 部では、それらのパターンを支える Rust の基礎知識を Axum の文脈で整理します。

---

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

> **「消費する」= データの所有権を渡して、自分はもう使えなくなること**
>
> 判断基準はシンプルです: **データを「見るだけ」なら参照、「どこかに持っていく」ならムーブ**。
>
> 本にたとえると:
>
> | パターン | 本のたとえ | Rust での書き方 |
> |---|---|---|
> | **参照（借用）** | 本を友人に**貸す** → 返してもらえる | `&T` / `&str` |
> | **ムーブ** | 本を友人に**あげる** → もう手元にない | `T`（値渡し） |
> | **コピーして渡す** | 本を**コピーして**コピーをあげる → 原本は手元に残る | `.clone()` / `.to_string()` |

```rust
// ① 参照 = 貸すだけ → まだ使える
let name = String::from("Alice");
print_log(&name);            // 見るだけなので参照で十分
println!("{}", name);         // ✅ まだ使える

// ② ムーブ = あげる → もう使えない
let name = String::from("Alice");
let user = User { name: name };  // User が所有者になる
// println!("{}", name);          // ❌ 所有権は User に移動済み

// ③ コピーして渡す = 原本は残る
let name = String::from("Alice");
let user = User { name: name.clone() };  // コピーを作って渡す
println!("{}", name);                     // ✅ 原本はまだ使える
```

> | 操作 | 所有権は移る？ | 理由 |
> |---|---|---|
> | データを読んでログに出す | いいえ（参照で十分） | 見るだけ → 貸すだけでいい |
> | データを構造体のフィールドに入れる | **はい（ムーブ）** | 構造体が新しい所有者になる → あげる |
> | バイト列を HTTP ボディとして送信 | **はい（ムーブ）** | ネットワークに送り出す → あげる |
> | 値を `Vec` に `push` する | **はい（ムーブ）** | `Vec` が新しい所有者になる → あげる |
> | 参照から `.to_string()` で新しい String を作って渡す | 元データは**いいえ** | コピーを作って渡す → 原本は残る |

> **関連セクション**: 所有権の移動が自動的にコピーになる型（`Copy`）と `.clone()` が必要な型の違いは [Clone vs Copy](#clone-vs-copy--いつ-clone-が必要か) を参照してください。
>
> Axum 開発での具体的な判断方法（フローチャート付き）は第5章「状態を共有したい — State・DI パターン」を参照してください。

## String と &str

| 型       | 所有権                 | 用途                             |
| -------- | ---------------------- | -------------------------------- |
| `String` | あり（ヒープ上に確保） | 構造体のフィールド、関数の戻り値 |
| `&str`   | なし（借用）           | 関数の引数、リテラル             |

構造体のフィールドには `String` を使い、関数の引数には `&str` を受け取るのが一般的なパターンです。`&str` → `String` の変換は `.to_string()` で行います。

### メモリレイアウトの違い

通常のポインタ（`&i32` など）はアドレスだけの 8 バイトですが、`&str` は **ファットポインタ**（fat pointer）と呼ばれ、アドレスに加えて**長さ**を持つ 16 バイトの構造です。

Rust の文字列には C 言語のようなヌル終端（`\0`）がないため、ポインタだけではどこまでがデータか分かりません。長さを一緒に持つことで、安全にスライスの範囲を把握しています。

| 型                                   | 構造                       | サイズ                        |
| ------------------------------------ | -------------------------- | ----------------------------- |
| 通常のポインタ（`&i32` 等）          | アドレスのみ               | 8 バイト                      |
| `&str`（文字列スライス）             | アドレス + 長さ            | 16 バイト（ファットポインタ） |
| `&[T]`（スライス）                   | アドレス + 長さ            | 16 バイト（ファットポインタ） |
| `&dyn Trait`（トレイトオブジェクト） | アドレス + vtable ポインタ | 16 バイト（ファットポインタ） |

`String` はファットポインタではなく、ヒープ上にデータを所有する構造体です。アドレス・長さに加えて**容量（capacity）** フィールドを持つ 24 バイトの構造になります。

```
&str (16 bytes - fat pointer)
+----------+--------+
| ptr (8B) | len(8B)|  ---->  [ H e l l o ]   * borrowed (not owned)
+----------+--------+

String (24 bytes - owns heap data)
+----------+--------+--------+
| ptr (8B) | len(8B)| cap(8B)|  ---->  [ H e l l o _ _ _ ]   * owned
+----------+--------+--------+
```

- **`&str`**: アドレスと長さだけを持つ「借用」。データそのものは別の場所にあり、所有していない
- **`String`**: ヒープ上にデータを確保して所有する。容量（`capacity`）フィールドがあるため、後から文字列を追加（`push_str`）できる

### なぜ使い分けるのか

- **構造体のフィールド → `String`**: 構造体はデータを**所有**する必要がある。`&str` だと参照先が先に解放される危険がある
- **関数の引数 → `&str`**: 関数は文字列を**読むだけ**でいい。`&str` なら `String` からもリテラル `"hello"` からも受け取れる

### `.to_string()` の仕組み

`.to_string()` は `&str` のアドレスを使って元のデータを読み取り、**ヒープ上に新しくコピー**します。

```rust
let s: &str = "チケットA";     // &str: アドレスと長さだけ持つ（データはバイナリ内）
let owned: String = s.to_string();  // ① ヒープにメモリ確保 → ② データをコピー → ③ String を返す
```

> `.to_string()` はメモリ確保 + データコピーが発生するため、不要な場面で繰り返し呼ぶとパフォーマンスに影響します。`&str` のまま使えるなら変換しない方が効率的です。

## トレイト（trait）

> ここからは、所有権に加えて後続の章で前提となる Rust の基礎概念も整理します。

トレイトは TypeScript の `interface` や Java の `interface` に相当する仕組みです。型が「何ができるか」を **仕様書** として定義します。

トレイトが定義するのは **関数のシグネチャ（関数名・Input・Output の型）** です。処理の中身は各型ごとに `impl` で実装します（デフォルト実装を持つメソッドを定義することもできます）。

```rust
// ① トレイトの定義 — シグネチャだけ宣言（中身はない）
trait Greet {
    fn hello(&self) -> String;
    //       ^^^^^ Input: 自分自身への参照
    //                     ^^^^^^ Output: String 型
}

// ② 型にトレイトを実装 — 実際の処理を書く
struct User { name: String }
impl Greet for User {
    fn hello(&self) -> String {
        // Input（self.name）を使って処理し、定義された Output（String）を返す
        format!("こんにちは、{}さん", self.name)
    }
}

// ③ 別の型にも同じトレイトを実装できる（中身は異なる）
struct Admin { department: String }
impl Greet for Admin {
    fn hello(&self) -> String {
        format!("管理者（{}部門）", self.department)
    }
}
```

**トレイトの仕組みまとめ:**

- **trait 定義**: 関数のシグネチャ（名前・引数・戻り値の型）だけを宣言。処理の中身は書かない
- **impl（実装）**: トレイトを実装する側が、引数を使った具体的な処理を書き、定義された型の値を返す
- **複数の型が同じトレイトを実装可能**: `User` と `Admin` がそれぞれ異なる `hello()` を実装できる。呼び出し側はトレイトだけ知っていれば、具体的な型を気にしなくてよい

### このプロジェクトで使われている主要トレイト

| トレイト       | 定義元         | 意味                                                     | 実装方法                            |
| -------------- | -------------- | -------------------------------------------------------- | ----------------------------------- |
| `IntoResponse` | Axum           | この型を HTTP レスポンスに変換できる                     | `impl` を手書き（error.rs）         |
| `FromRequest`  | Axum           | HTTP リクエストからこの型を取り出せる（Extractor）       | Axum が提供（通常は手書き不要）     |
| `From<A>`      | 標準ライブラリ | A 型からこの型に変換できる（`?` 演算子の自動変換に使用） | `impl` を手書き（models/*.rs）      |
| `Serialize`    | serde          | Rust 構造体 → JSON に変換できる                          | `#[derive(Serialize)]` で自動生成   |
| `Deserialize`  | serde          | JSON → Rust 構造体に変換できる                           | `#[derive(Deserialize)]` で自動生成 |
| `Clone`        | 標準ライブラリ | `.clone()` でコピーを作れる                              | `#[derive(Clone)]` で自動生成       |
| `Debug`        | 標準ライブラリ | `{:?}` でデバッグ出力できる                              | `#[derive(Debug)]` で自動生成       |

> `#[derive(...)]` はトレイトの `impl` をコンパイラに自動生成させるマクロです。手書きの `impl` と同じコードが生成されますが、定型的な実装を省略できます。詳細は下の「[derive マクロ](#derive-マクロ)」セクションを参照してください。

## Clone vs Copy — いつ .clone() が必要か

### 代入したとき何が起きるか？

Rust で `let b = a;` と書いたとき、型によって動作が3パターンに分かれます。

| パターン                | 何が起きるか               | 所有権                             | 本のたとえ                                       | 元の変数     |
| ----------------------- | -------------------------- | ---------------------------------- | ------------------------------------------------ | ------------ |
| **Copy できる**型       | 自動的にビットコピーされる | コピーが作られるので**移動しない** | 本をあげようとした瞬間、**自動で複製が作られる** | **使える**   |
| **Clone** で `.clone()` | 明示的にコピーを作る       | コピーが作られるので**移動しない** | 自分で**コピーを作って**渡す                     | **使える**   |
| **Move（移動のみ）**    | 値がそのまま渡される       | **移動する**（元の変数は無効）     | 本を**そのままあげる**                           | **使えない** |

```rust
// ① Copy できる型: 代入すると自動コピー → 両方使える
let id: Uuid = Uuid::new_v4();
let id2 = id;        // Uuid は Copy → 自動でコピーが作られる
println!("{id}");     // ✅ 元の id もまだ使える

// ② Clone で明示的にコピー → 両方使える
let name = String::from("チケットA");
let name2 = name.clone();  // .clone() でコピーを作って渡す
println!("{name}");         // ✅ 元の name もまだ使える

// ③ Move（移動のみ）: 代入すると所有権が移動 → 元は使えない
let name = String::from("チケットA");
let name2 = name;    // String は Copy ではない → 所有権が移動（あげた）
// println!("{name}"); // ❌ コンパイルエラー！所有権は name2 に移動済み
```

### Copy できる型・できない型

| 型                                    | Copy?  | 理由                                        |
| ------------------------------------- | ------ | ------------------------------------------- |
| `i32`, `bool`, `f64` 等の数値・真偽値 | はい   | スタック上の固定サイズ → ビットコピーで済む |
| `Uuid`                                | はい   | 内部は 128 ビットの固定サイズ               |
| `&T`（参照）                          | はい   | ポインタはただの数値                        |
| `(i32, bool)` 等のタプル              | はい   | 全要素が Copy なら Copy                     |
| `String`                              | いいえ | ヒープ上のデータを所有 → 自動コピーは危険   |
| `Vec<T>`                              | いいえ | ヒープ上の配列を所有 → 同上                 |
| `HashMap<K, V>`                       | いいえ | ヒープ上のデータを所有 → 同上               |

Copy できない型（`String` 等）がヒープデータを持つのは偶然ではありません。ヒープデータを自動コピーすると大量のメモリ確保が暗黙的に起きてしまうため、Rust は `.clone()` を**明示的に書かせる**設計にしています。

### `derive(Clone)` が生成するコード

`#[derive(Clone)]` を構造体に付けると、コンパイラが自動的に `Clone` トレイトの実装を生成します。生成されるコードは**各フィールドの `.clone()` を再帰的に呼ぶ**ものです。

```rust
// derive(Clone) を付けた場合のイメージ（AppState を例に）
// ※ 本プロジェクトでは AppState 全体を Arc<AppState> で包む方式を採用しているため、
//    AppState 自体に #[derive(Clone)] は付けていません。
//    一方、Axum 0.8 公式ドキュメントではフィールドごとに Arc で包み
//    #[derive(Clone)] を付けるパターンが紹介されています（→ 第 5 章参照）。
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

つまり `.clone()` の処理の重さは**フィールドの型によって決まります**。

| 型                    | `.clone()` の動作              | 処理の重さ                      |
| --------------------- | ------------------------------ | ------------------------------- |
| `String`              | ヒープ上のバイト列を丸ごと複製 | **重い**（メモリ確保 + コピー） |
| `Vec<T>`              | 全要素を複製                   | **重い**                        |
| `Arc<T>`              | ref_count を +1 するだけ       | **極めて軽い**                  |
| `PgPool`              | 内部 Arc の ref_count +1       | **極めて軽い**                  |
| `reqwest::Client`     | 内部 Arc の ref_count +1       | **極めて軽い**                  |
| `i32`, `bool`, `Uuid` | ビットコピー（Copy）           | **極めて軽い**                  |

このプロジェクトの `AppState` は全フィールドが Arc や内部 Arc を持つ型なので、`state.clone()` は実質的に参照カウントの増加だけで済みます。これが Axum 内部で毎リクエスト `state.clone()` しても問題ない理由です。詳しくは第5章「状態を共有したい — State・DI パターン」を参照してください。

### このプロジェクトで .clone() が使われる場面

イテレータの `.cloned()` メソッドは、各要素に `.clone()` を呼ぶショートカットです（`.map(|x| x.clone())` と同じ）。`.cloned()` を使うには、要素の型に `Clone` トレイトが実装されている必要があります。

以下は `handlers/tickets.rs` の実際のコードを簡略化した例です。DB から取得した全添付ファイル（`all_attachments`）を **2回フィルタする** ため、`into_iter()` ではなく `iter()` + `.cloned()` を使っています。

```rust
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Attachment { ... }
// ↑ #[derive(Clone)] があるから .clone() が使える → .cloned() も使える

// DB から全添付ファイルを取得
let all_attachments: Vec<Attachment> = sqlx::query_as(...)
    .fetch_all(&state.db).await?;

// ── 1回目: チケット直接の添付ファイルをフィルタ ──
let ticket_attachments: Vec<Attachment> = all_attachments
    .iter()           // iter() = 参照で借りるだけ（所有権を渡さない）
    .filter(|a| a.ticket_id == Some(id) && a.comment_id.is_none())
    .cloned()         // &Attachment → Attachment にコピー
    .collect();
// ✅ all_attachments はまだ使える（貸しただけ）

// ── 2回目: 各コメントの添付ファイルをフィルタ（ここで再利用！）──
let comments_with_attachments = comments
    .into_iter()      // comments は後で使わない → 所有権を渡して OK
    .map(|c| {
        let comment_attachments: Vec<Attachment> = all_attachments
            .iter()   // ← ここでまた all_attachments を使っている！
            .filter(|a| a.comment_id == Some(c.id))
            .cloned()
            .collect();
        CommentWithAttachments { comment: c, attachments: comment_attachments }
    })
    .collect();
```

> **使い分けのポイント:**
>
> | データ | 後で使う？ | イテレータ | 理由 |
> |---|---|---|---|
> | `all_attachments` | **はい**（2回フィルタする） | `.iter()` + `.cloned()` | 所有権を残す必要がある |
> | `comments` | いいえ | `.into_iter()` | 所有権を渡して効率的に処理 |

> **Copy/Clone の Axum での実践的な影響** については第5章「状態を共有したい — State・DI パターン」を参照してください。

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

なぜ 2 つの構造体が必要かは第7章「モデルとデータベース」を参照してください。

## モジュールシステム

Rust のモジュールシステムはファイルシステムと連動しています。

- `mod.rs` — ディレクトリをモジュールとして認識させる
- `pub mod xxx;` — サブモジュール `xxx` を公開
- `use crate::xxx` — クレートルートからの絶対パスでインポート

`lib.rs` が `pub mod handlers;` と宣言すると、`handlers/mod.rs` が読み込まれ、その中の `pub mod tickets;` が `handlers/tickets.rs` を読み込みます。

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

> **クロージャの詳細**（キャプチャ方式、`move` キーワード、`FnOnce`/`FnMut`/`Fn` の違い、ベストプラクティス等）は第11章「async/await・Arc・Send を理解したい」を参照してください。

---

## Evidence（参考公式ドキュメント）

> **Rust Book: 所有権** — "Ownership is Rust's most unique feature and has deep implications for the rest of the language."
> https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html

> **Rust Book: 参照と借用** — "References allow you to refer to some value without taking ownership of it."
> https://doc.rust-lang.org/book/ch04-02-references-and-borrowing.html

> **std::clone::Clone** — "A common trait for the ability to explicitly duplicate an object."
> https://doc.rust-lang.org/std/clone/trait.Clone.html

> **std::marker::Copy** — "Types whose values can be duplicated simply by copying bits."
> https://doc.rust-lang.org/std/marker/trait.Copy.html
