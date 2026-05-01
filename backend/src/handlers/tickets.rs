// =============================================================================
// handlers/tickets.rs — チケット CRUD ハンドラー（Rust 初心者向け詳細コメント付き）
// =============================================================================
//
// このファイルは Helpdesk アプリのチケット API ハンドラーを定義しています。
// Axum フレームワークの「ハンドラー関数」として、HTTP リクエストを受け取り、
// データベース操作を行い、JSON レスポンスを返す一連の流れを実装します。
//
// 【対応するHTTPエンドポイント】
//   GET    /api/tickets          → list()   : チケット一覧（ページネーション・フィルタ付き）
//   GET    /api/tickets/{id}     → get()    : チケット詳細取得
//   POST   /api/tickets          → create() : チケット新規作成
//   PUT    /api/tickets/{id}     → update() : チケット更新
//   DELETE /api/tickets/{id}     → delete() : チケット削除
//
// 【このファイルで学べるパターン】
//   - Axum の Extractor パターン（State, Path, Query, Json）
//   - sqlx による非同期 DB アクセス（query_as, query_scalar, query）
//   - Turbofish 構文（::<_, T>）
//   - ? 演算子によるエラー伝播
//   - 動的 SQL の組み立て
//   - 所有権と参照（ref, &, into(), .into_iter(), .iter()）
//   - Option のパターン（is_some(), unwrap_or(), ok_or_else()）
//   - Row → Response 型変換（From/Into トレイト）
//
// → 詳しくは docs/backend/axum-patterns-guide.md 参照
// → 詳しくは docs/backend/rust-patterns-for-beginners.md 参照
// =============================================================================

// ---------------------------------------------------------------------------
// use 宣言 — 外部クレートとプロジェクト内モジュールのインポート
// ---------------------------------------------------------------------------
// Rust では use で型や関数をスコープに持ち込みます。
// `crate::` はこのプロジェクトのルート（lib.rs）からの絶対パスです。

// Axum の Extractor（リクエストからデータを自動抽出する仕組み）
// → 詳しくは docs/backend/axum-patterns-guide.md「Axum ハンドラーの引数と戻り値の仕組み」参照
use axum::extract::{Path, Query, State};
// HTTP ステータスコード（201 CREATED, 204 NO_CONTENT など）
use axum::http::StatusCode;
// JSON リクエスト/レスポンスの Extractor
use axum::Json;
// UUID 型。チケットの主キーに使用。Uuid は Copy トレイトを実装しているため、
// 代入や関数呼び出し時に自動的にコピーされ、所有権の移動は発生しない。
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
use uuid::Uuid;

// プロジェクト内のモジュールからインポート
use crate::error::AppError;
use crate::models::attachment::Attachment;
use crate::models::comment::{Comment, CommentWithAttachments};
use crate::models::ticket::{
    CreateTicketRequest, ListTicketsParams, TicketDetail, TicketWithCategory,
    TicketWithCategoryRow, UpdateTicketRequest,
};
use crate::models::PaginatedResponse;
// SharedState = Arc<AppState>。全ハンドラーで共有するアプリケーション状態。
// Arc で包むことで、複数の非同期タスク（リクエスト）から安全に参照できる。
// → 詳しくは docs/backend/axum-patterns-guide.md「Axum の State パターン」参照
use crate::SharedState;

// =============================================================================
// list() — チケット一覧取得ハンドラー
// =============================================================================
// HTTP: GET /api/tickets?status=open&priority=high&page=1&per_page=20&search=...
//
// 【処理の流れ】
//   1. クエリパラメータからフィルタ条件・ページ情報を取得
//   2. 動的に WHERE 句を組み立て（条件がある場合のみ）
//   3. COUNT クエリで総件数を取得
//   4. DATA クエリでページ分のデータを取得
//   5. Row 型 → レスポンス型に変換してレスポンスを返す
//
// 【戻り値の型】
//   Result<Json<PaginatedResponse<TicketWithCategory>>, AppError>
//   - 成功時: Json(...) で 200 OK + JSON レスポンス
//   - 失敗時: AppError → IntoResponse によりエラーJSON + 適切なステータスコードに変換
//   → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
pub async fn list(
    // ---------------------------------------------------------------------------
    // Axum Extractor（引数）の解説
    // ---------------------------------------------------------------------------
    // Axum はハンドラー関数の引数の「型」を見て、HTTPリクエストから自動的に
    // データを取り出します。これを Extractor（抽出器）と呼びます。
    //
    // 【引数の順序ルール（重要）】
    //   State, Path, Query → どの順序でもOK（リクエストボディを消費しない）
    //   Json, Multipart    → 必ず最後に置く（リクエストボディ全体を消費するため）
    //   ここでは Json を使わないので順序は自由。
    //   → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序に注意」参照
    //
    // State(state): State<SharedState>
    //   - State<SharedState> は Axum が Router に登録した共有状態を注入する Extractor。
    //   - `State(state)` はパターンマッチによる分割代入:
    //     State 構造体（タプル構造体: struct State<S>(pub S)）の中身を
    //     `state` という変数名で取り出している。
    //   - state の型は SharedState = Arc<AppState>。
    //   → 詳しくは docs/backend/axum-patterns-guide.md「なぜ State(state) という書き方なのか」参照
    State(state): State<SharedState>,
    // Query(params): Query<ListTicketsParams>
    //   - URL のクエリ文字列（?key=value&...）を ListTicketsParams 構造体に自動変換。
    //   - ListTicketsParams は Deserialize を derive しているため serde がパースを行う。
    //   - 全フィールドが Option<T> なので、どのパラメータも省略可能。
    Query(params): Query<ListTicketsParams>,
) -> Result<Json<PaginatedResponse<TicketWithCategory>>, AppError> {
    // ---------------------------------------------------------------------------
    // ページネーション計算
    // ---------------------------------------------------------------------------
    // params.page は Option<i64> 型。
    // unwrap_or(1): None（パラメータ未指定）なら 1 をデフォルト値として使う。
    // .max(1): 0 以下の値が渡された場合でも最低 1 に補正する。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option<T>」参照
    let page = params.page.unwrap_or(1).max(1);
    // per_page: デフォルト 20、最大 100、最小 1 にクランプ（制限）
    let per_page = params.per_page.unwrap_or(20).min(100).max(1);
    // SQL の OFFSET 計算: 例えば page=2, per_page=20 なら offset=20
    let offset = (page - 1) * per_page;

    // ---------------------------------------------------------------------------
    // 動的 SQL の WHERE 条件を構築
    // ---------------------------------------------------------------------------
    // 検索条件はクエリパラメータに応じて動的に組み立てる必要がある。
    // sqlx は（ActiveRecord のような ORM と違い）生の SQL を書くスタイルなので、
    // 条件の有無に応じて SQL 文字列を動的に構築する。
    //
    // bind_index: PostgreSQL のプレースホルダ $1, $2, ... の番号を管理する変数。
    //   - パラメータの bind 順序と SQL 内の $N の番号を正確に対応させるために必要。
    //   - 0u32 の `u32` は型サフィックス（この変数が u32 型であることを明示）。
    let mut conditions = Vec::new();
    let mut bind_index = 0u32;

    // is_some(): Option が Some（値あり）かどうかを bool で返すメソッド。
    // ここでは「クエリパラメータが指定されているか」をチェックしている。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option<T>」参照
    if params.status.is_some() {
        bind_index += 1;
        // format!() マクロ: 文字列テンプレートに変数を埋め込む。
        // {bind_index} は Rust のフォーマット文字列構文で、変数を直接展開する。
        // ::helpdesk.ticket_status は PostgreSQL のカスタム ENUM 型へのキャスト。
        conditions.push(format!("t.status = ${bind_index}::helpdesk.ticket_status"));
    }
    if params.priority.is_some() {
        bind_index += 1;
        conditions.push(format!(
            "t.priority = ${bind_index}::helpdesk.ticket_priority"
        ));
    }
    if params.category_id.is_some() {
        bind_index += 1;
        conditions.push(format!("t.category_id = ${bind_index}"));
    }
    if params.search.is_some() {
        bind_index += 1;
        // ILIKE: PostgreSQL の大文字小文字を区別しない LIKE 検索。
        // '%' || ${bind_index} || '%' で部分一致検索を実現。
        // 同じ $N を2回使っている（title と description の両方を検索するため）。
        conditions.push(format!(
            "(t.title ILIKE '%' || ${bind_index} || '%' OR t.description ILIKE '%' || ${bind_index} || '%')"
        ));
    }

    // conditions が空の場合は WHERE 句なし（全件取得）、
    // そうでなければ条件を " AND " で結合して WHERE 句を構築。
    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };

    // ---------------------------------------------------------------------------
    // COUNT クエリ — 総件数の取得
    // ---------------------------------------------------------------------------
    // format!() で動的に SQL 文字列を構築。{where_clause} が展開される。
    let count_sql = format!(
        "SELECT COUNT(*) FROM helpdesk.ticket t {where_clause}"
    );

    // sqlx::query_scalar::<_, i64>(&count_sql)
    // ---------------------------------------------------------------------------
    // 【sqlx::query_scalar の解説】
    //   query_scalar は「1カラム・1行だけ」の結果を取得するための関数。
    //   COUNT(*) のような集約関数の結果を取得するのに最適。
    //
    // 【Turbofish 構文 ::<_, i64> の解説】
    //   ::<A, B> は型パラメータを明示的に指定する構文。
    //   - 第1パラメータ (_): DB ドライバーの型。_ でコンパイラに推論を任せる
    //     （state.db が PgPool なので Postgres と自動判定される）。
    //   - 第2パラメータ (i64): 取得する値の型。COUNT(*) は i64 で受け取る。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Turbofish 構文」参照
    //
    // 【&count_sql — 参照渡しの理由】
    //   query_scalar は &str（文字列スライスの参照）を受け取る。
    //   &count_sql で String → &str に自動変換（deref coercion）される。
    //   count_sql の所有権は移動しないので、この後も count_sql を使える。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用」参照
    let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);

    // ---------------------------------------------------------------------------
    // bind — SQL プレースホルダへの値バインド
    // ---------------------------------------------------------------------------
    // 動的 SQL では、条件が存在する場合のみ対応する値を bind する必要がある。
    // bind の呼び出し順序が SQL 内の $1, $2, ... の番号に対応する。
    //
    // 【if let Some(ref v) = params.status の解説】
    //   - `if let` はパターンマッチと if 文を組み合わせた構文。
    //     Option が Some の場合だけブロック内を実行し、中の値を v に束縛する。
    //   - `ref` キーワード: params.status の「中身の参照」を v に束縛する。
    //     ref を付けないと params.status の中身が v にムーブ（所有権移動）してしまい、
    //     params.status が使えなくなる（後で data_query の bind でも使うため困る）。
    //     ref を付けることで「所有権を移動させずに参照だけ借りる」ことができる。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用」参照
    //
    // 【count_query = count_query.bind(v) の解説】
    //   sqlx の bind() は self を消費して新しい Query を返す（ビルダーパターン）。
    //   そのため、bind の結果を同じ変数に再代入する必要がある。
    //   count_query が mut なのはこのため。
    if let Some(ref v) = params.status {
        count_query = count_query.bind(v);
    }
    if let Some(ref v) = params.priority {
        count_query = count_query.bind(v);
    }
    if let Some(ref v) = params.category_id {
        count_query = count_query.bind(v);
    }
    if let Some(ref v) = params.search {
        count_query = count_query.bind(v);
    }

    // ---------------------------------------------------------------------------
    // fetch_one — クエリ実行（1行取得）
    // ---------------------------------------------------------------------------
    // 【&state.db — PgPool の参照渡し】
    //   state.db は PgPool 型。PgPool は内部で Arc<SharedPool> を保持しており、
    //   プールからDB接続を「借りる」だけなので参照(&)で渡す。
    //   → 詳しくは docs/backend/axum-patterns-guide.md「PgPool はなぜそのまま AppState に入れられるのか」参照
    //
    // 【.await? の解説】
    //   .await: 非同期処理の完了を待つ。この間スレッドは他のリクエストを処理できる。
    //   ?: await の結果が Result<i64, sqlx::Error> なので、
    //     - Ok(value) → value（i64）を取り出す
    //     - Err(e)    → From<sqlx::Error> for AppError の変換を適用して即座に return
    //   sqlx::Error → AppError::Database への変換は error.rs の #[from] 属性で自動実装されている。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Result<T, E> と ? 演算子」参照
    //   → 詳しくは docs/backend/axum-patterns-guide.md「エラーハンドリング — IntoResponse 実装」参照
    let total = count_query.fetch_one(&state.db).await?;

    // ---------------------------------------------------------------------------
    // DATA クエリ — ページ分のデータ取得
    // ---------------------------------------------------------------------------
    // data_bind_offset: DATA クエリでも同じ where_clause を使うため、
    // WHERE 条件のバインドが $1〜$N を占有し、LIMIT/OFFSET はその次の番号になる。
    let data_bind_offset = bind_index;
    // r#"..."# は Rust の「生文字列（raw string）」リテラル。
    // エスケープなしで引用符やバックスラッシュを使える。複数行 SQL に便利。
    let data_sql = format!(
        r#"SELECT t.id, t.title, t.description,
                  t.status::text, t.priority::text,
                  t.category_id, t.created_at, t.updated_at,
                  c.name AS category_name
           FROM helpdesk.ticket t
           LEFT JOIN helpdesk.category c ON c.id = t.category_id
           {where_clause}
           ORDER BY t.created_at DESC
           LIMIT ${} OFFSET ${}"#,
        data_bind_offset + 1,
        data_bind_offset + 2
    );

    // ---------------------------------------------------------------------------
    // sqlx::query_as::<_, TicketWithCategoryRow>
    // ---------------------------------------------------------------------------
    // 【query_as vs query_scalar vs query の使い分け】
    //   - query_as::<_, T>()  : 複数カラムの結果を構造体 T にマッピングする。
    //                           T は sqlx::FromRow を derive している必要がある。
    //   - query_scalar::<_, T>(): 1カラムの結果をスカラー値 T として取得する。
    //   - query()              : 結果を返さない（INSERT/UPDATE/DELETE の execute 用）。
    //
    // 【Turbofish ::<_, TicketWithCategoryRow> の解説】
    //   第1パラメータ (_): DB ドライバー → コンパイラに推論を任せる
    //   第2パラメータ: DB の行をマッピングする先の構造体型
    //   TicketWithCategoryRow は sqlx::FromRow を derive しているので、
    //   SELECT の各カラム名と構造体のフィールド名が自動的に対応する。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Turbofish 構文」参照
    let mut data_query = sqlx::query_as::<_, TicketWithCategoryRow>(&data_sql);
    // WHERE 条件のバインド（COUNT クエリと同じ順序で同じ値をバインド）
    if let Some(ref v) = params.status {
        data_query = data_query.bind(v);
    }
    if let Some(ref v) = params.priority {
        data_query = data_query.bind(v);
    }
    if let Some(ref v) = params.category_id {
        data_query = data_query.bind(v);
    }
    if let Some(ref v) = params.search {
        data_query = data_query.bind(v);
    }
    // LIMIT と OFFSET の値をバインド。
    // per_page, offset は i64 型（Copy トレイト実装済み）なのでそのまま渡せる。
    data_query = data_query.bind(per_page).bind(offset);

    // ---------------------------------------------------------------------------
    // fetch_all — 複数行の取得
    // ---------------------------------------------------------------------------
    // fetch_all: クエリ結果の全行を Vec<TicketWithCategoryRow> として返す。
    // （fetch_one は1行、fetch_optional は 0 or 1行）
    let rows = data_query.fetch_all(&state.db).await?;

    // ---------------------------------------------------------------------------
    // Row → レスポンス型への変換: into_iter() + Into::into
    // ---------------------------------------------------------------------------
    // 【rows.into_iter() の解説】
    //   into_iter() は Vec の所有権を消費してイテレータに変換する。
    //   各要素（TicketWithCategoryRow）の所有権がイテレータに移動するため、
    //   rows は以後使えなくなる。
    //   ※ .iter() は「参照のイテレータ」（元の Vec は使い続けられる）。
    //   ここでは rows を後で使わないので into_iter() で所有権を移動して効率的に変換する。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「クロージャとイテレータ」参照
    //
    // 【.map(Into::into) の解説】
    //   Into::into は Into トレイトの into() メソッドをクロージャの代わりに渡すパターン。
    //   .map(|row| row.into()) と同じ意味。
    //   From<TicketWithCategoryRow> for TicketWithCategory が実装されているため、
    //   .into() で TicketWithCategoryRow → TicketWithCategory に自動変換される。
    //   From を実装すると Into は自動的に使えるようになる（Rust の blanket implementation）。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「From トレイトと型変換」参照
    //
    // 【.collect() の解説】
    //   イテレータの要素を Vec に収集する。
    //   変数 data の型注釈 Vec<TicketWithCategory> があるので、
    //   collect() が何の型に収集すべきかコンパイラが推論できる。
    //   型注釈がなければ .collect::<Vec<TicketWithCategory>>() と Turbofish で指定する必要がある。
    let data: Vec<TicketWithCategory> = rows.into_iter().map(Into::into).collect();

    // 総ページ数の計算（切り上げ除算）
    let total_pages = (total + per_page - 1) / per_page;

    // ---------------------------------------------------------------------------
    // レスポンスの返却
    // ---------------------------------------------------------------------------
    // Ok(Json(...)) で Result の成功側を返す。
    // Json() でラップすると Axum が自動的に Content-Type: application/json を設定し、
    // PaginatedResponse を JSON にシリアライズ（Serialize トレイト）して返す。
    // 戻り値の型が Result<Json<...>, AppError> なので、ステータスコードは自動的に 200 OK。
    // → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
    Ok(Json(PaginatedResponse {
        data,
        total,
        page,
        per_page,
        total_pages,
    }))
}

// =============================================================================
// get() — チケット詳細取得ハンドラー
// =============================================================================
// HTTP: GET /api/tickets/{id}
//
// URL パスの {id} パラメータからチケットIDを取得し、詳細情報を返す。
// コメントや添付ファイルも含む完全な詳細データを返す。
pub async fn get(
    // State(state): アプリケーション共有状態を取り出す。
    State(state): State<SharedState>,
    // Path(id): Path<Uuid>
    //   URL パスパラメータ（例: /api/tickets/550e8400-e29b-41d4-a716-446655440000）
    //   を Uuid 型に自動パースする Extractor。
    //   パース失敗時は Axum が自動的に 400 Bad Request を返す。
    //   Uuid は Copy トレイトを実装しているので、id は自由にコピーして使える。
    Path(id): Path<Uuid>,
) -> Result<Json<TicketDetail>, AppError> {
    // ---------------------------------------------------------------------------
    // fetch_ticket_detail の呼び出しと .map(Json) の解説
    // ---------------------------------------------------------------------------
    // fetch_ticket_detail はこのファイル末尾に定義されたヘルパー関数。
    // 戻り値は Result<TicketDetail, AppError>。
    //
    // 【&state の解説】
    //   state は Arc<AppState> 型。fetch_ticket_detail は &AppState を受け取る。
    //   Arc<T> は &T に自動デリファレンスされるため、&state と書くだけで
    //   &Arc<AppState> → &AppState に変換される（Deref トレイトによる自動変換）。
    //
    // 【.map(Json) の解説】
    //   Result の Ok 側の値に関数を適用するメソッド。
    //   .map(Json) は .map(|detail| Json(detail)) と同じ意味。
    //   Ok(TicketDetail) → Ok(Json<TicketDetail>) に変換される。
    //   Err の場合は何もせずそのまま Err(AppError) を返す。
    fetch_ticket_detail(&state, id).await.map(Json)
}

// =============================================================================
// create() — チケット新規作成ハンドラー
// =============================================================================
// HTTP: POST /api/tickets
// リクエストボディ（JSON）: { "title": "...", "description": "...", "priority": "...", "category_id": "..." }
//
// 【戻り値の型 Result<(StatusCode, Json<TicketDetail>), AppError>】
//   成功時にタプル (StatusCode::CREATED, Json(detail)) を返すことで、
//   レスポンスのステータスコードを 201 Created に指定できる。
//   （Json<T> だけの場合はデフォルトの 200 OK になる。）
//   → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
pub async fn create(
    State(state): State<SharedState>,
    // 【Json Extractor の引数順序ルール】
    //   Json(body) はリクエストボディ全体を消費する Extractor なので、
    //   引数の「最後」に置く必要がある。
    //   State はボディを消費しないので先に書いてOK。
    //   → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序に注意」参照
    //
    // 【Json(body): Json<CreateTicketRequest> の解説】
    //   Axum が JSON リクエストボディを自動的に CreateTicketRequest 構造体に
    //   デシリアライズ（JSON → Rust 構造体）する。
    //   CreateTicketRequest は serde の Deserialize を derive しているため、
    //   フィールド名とJSONキーが自動的にマッピングされる。
    //   デシリアライズ失敗時はここに到達せず、Axum が 422 エラーを返す。
    //   → 詳しくは docs/backend/axum-patterns-guide.md「JSON デシリアライズのエラー処理」参照
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<TicketDetail>), AppError> {
    // バリデーション: タイトルが空文字列かチェック。
    // serde の Deserialize では「キーが存在するが空文字列」は有効な値として通る。
    // そのため、ハンドラー側で追加のバリデーションを行っている。
    if body.title.is_empty() {
        // return Err(...) で早期リターン。? 演算子を使わず明示的にエラーを返す。
        // AppError::BadRequest はステータスコード 400 に変換される。
        // "...".to_string() は &str（文字列リテラル）→ String への変換。
        return Err(AppError::BadRequest("タイトルは必須です".to_string()));
    }

    // ---------------------------------------------------------------------------
    // as_deref() と unwrap_or() の組み合わせパターン
    // ---------------------------------------------------------------------------
    // body.priority は Option<String> 型。
    //
    // 【as_deref() の解説】
    //   Option<String> → Option<&str> に変換する。
    //   String の「デリファレンス」型が &str なので、as_deref() で
    //   Some(String) → Some(&str)、None → None に変換される。
    //   これにより body.priority の所有権を奪わずに中身を参照できる。
    //
    // 【unwrap_or("medium") の解説】
    //   Option が None なら "medium" をデフォルト値として使う。
    //   Some(&str) ならその値を使う。
    //   unwrap() と違い、None の場合にパニック（クラッシュ）しないので安全。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「unwrap() を使ってはいけない場面」参照
    let priority = body.priority.as_deref().unwrap_or("medium");

    // ---------------------------------------------------------------------------
    // INSERT クエリ — CTE (WITH句) を使ったパターン
    // ---------------------------------------------------------------------------
    // WITH inserted AS (INSERT ... RETURNING *) SELECT ... FROM inserted
    // というパターンで、INSERT した行を JOIN 付きで即座に取得している。
    // これにより INSERT と SELECT を1回のクエリで実行でき、効率的。
    //
    // 【sqlx::query_as::<_, TicketWithCategoryRow>(...) の解説】
    //   query_as はクエリ結果を指定した構造体にマッピングする関数。
    //   Turbofish ::<_, TicketWithCategoryRow> で「結果の型」を指定。
    //   TicketWithCategoryRow は sqlx::FromRow を derive しているので、
    //   SELECT のカラム名とフィールド名が自動的に対応する。
    let row = sqlx::query_as::<_, TicketWithCategoryRow>(
        r#"WITH inserted AS (
            INSERT INTO helpdesk.ticket (title, description, priority, category_id)
            VALUES ($1, $2, $3::helpdesk.ticket_priority, $4)
            RETURNING *
        )
        SELECT i.id, i.title, i.description,
               i.status::text, i.priority::text,
               i.category_id, i.created_at, i.updated_at,
               c.name AS category_name
        FROM inserted i
        LEFT JOIN helpdesk.category c ON c.id = i.category_id"#,
    )
    // ---------------------------------------------------------------------------
    // .bind() — SQL プレースホルダへの値バインド
    // ---------------------------------------------------------------------------
    // bind の呼び出し順が SQL の $1, $2, $3, $4 に対応する。
    //
    // 【&body.title — 参照で渡す理由】
    //   bind() は値を参照で受け取る（内部でクローンする）ため、
    //   &body.title で String の参照を渡す。body.title の所有権は奪わない。
    //   → 詳しくは docs/backend/axum-patterns-guide.md「所有権と借用」参照
    .bind(&body.title)        // $1: title (String の参照)
    .bind(&body.description)  // $2: description (Option<String> の参照。None なら SQL の NULL)
    .bind(priority)           // $3: priority (&str 型。上で unwrap_or で確定済み)
    .bind(body.category_id)   // $4: category_id (Option<Uuid>。Uuid は Copy なのでそのまま渡せる)
    // 【fetch_one — 1行だけ取得】
    //   INSERT ... RETURNING * は必ず1行返すので fetch_one を使用。
    //   結果がない場合は sqlx::Error が発生し、? で AppError に変換される。
    .fetch_one(&state.db)
    .await?;

    // ---------------------------------------------------------------------------
    // Row → レスポンス型への変換: .into()
    // ---------------------------------------------------------------------------
    // row は TicketWithCategoryRow 型。
    // .into() で From<TicketWithCategoryRow> for TicketWithCategory の変換が呼ばれる。
    // row の所有権は into() に移動する（row はこの後使えなくなる）。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「From トレイトと型変換」参照
    let ticket_with_cat: TicketWithCategory = row.into();

    // TicketDetail 構造体を手動で構築。
    // 新規作成直後なのでコメントと添付ファイルは空（vec![]）。
    let detail = TicketDetail {
        id: ticket_with_cat.id,
        title: ticket_with_cat.title,
        description: ticket_with_cat.description,
        status: ticket_with_cat.status,
        priority: ticket_with_cat.priority,
        category_id: ticket_with_cat.category_id,
        category: ticket_with_cat.category,
        comments: vec![],      // 新規作成時はコメントなし
        attachments: vec![],   // 新規作成時は添付ファイルなし
        created_at: ticket_with_cat.created_at,
        updated_at: ticket_with_cat.updated_at,
    };

    // タプル (StatusCode::CREATED, Json(detail)) を返すことで
    // HTTPレスポンスのステータスコードを 201 Created に指定。
    Ok((StatusCode::CREATED, Json(detail)))
}

// =============================================================================
// update() — チケット更新ハンドラー
// =============================================================================
// HTTP: PUT /api/tickets/{id}
// リクエストボディ（JSON）: { "title": "...", "status": "...", ... }（部分更新可能）
//
// 【引数の順序】
//   State → Path → Json の順。Json はボディ消費するので最後。
//   → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序に注意」参照
pub async fn update(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateTicketRequest>,
) -> Result<Json<TicketDetail>, AppError> {
    // ---------------------------------------------------------------------------
    // 存在確認 — fetch_optional パターン
    // ---------------------------------------------------------------------------
    // update 前にチケットが存在するか確認。
    //
    // 【sqlx::query_scalar::<_, Uuid> の解説】
    //   id カラム（Uuid 型）だけを取得するので query_scalar を使用。
    //   全カラムは不要（存在確認だけなので軽量な SELECT id にしている）。
    //
    // 【fetch_optional の解説】
    //   fetch_optional: 結果が 0 行なら None、1 行なら Some(値) を返す。
    //   fetch_one と違い、結果がなくてもエラーにならない（None が返るだけ）。
    //   「存在するかどうか」をチェックしたい場合に最適。
    let exists =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM helpdesk.ticket WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?;

    // 【is_none() の解説】
    //   Option が None かどうかを bool で返す。
    //   exists が None = チケットが存在しない → 404 エラーを返す。
    if exists.is_none() {
        return Err(AppError::NotFound("チケット".to_string()));
    }

    // ---------------------------------------------------------------------------
    // UPDATE クエリ — COALESCE パターンによる部分更新
    // ---------------------------------------------------------------------------
    // COALESCE($N, column): $N が NULL でなければ $N を使い、NULL なら既存値を維持。
    // これにより、リクエストで送信されたフィールドだけが更新される。
    //
    // 【sqlx::query() の解説】
    //   query() は query_as() と違い、結果を構造体にマッピングしない。
    //   UPDATE 文は結果行を返さないので query() + .execute() を使用。
    sqlx::query(
        r#"UPDATE helpdesk.ticket SET
            title = COALESCE($2, title),
            description = COALESCE($3, description),
            status = COALESCE($4::helpdesk.ticket_status, status),
            priority = COALESCE($5::helpdesk.ticket_priority, priority),
            category_id = CASE WHEN $6 THEN $7 ELSE category_id END
        WHERE id = $1"#,
    )
    .bind(id)              // $1: WHERE 条件の id (Uuid は Copy なのでそのまま渡せる)
    .bind(&body.title)     // $2: Option<String>。None なら SQL の NULL → COALESCE で既存値維持
    .bind(&body.description) // $3: 同上
    .bind(&body.status)    // $4: Option<String>。ENUM キャスト付き
    .bind(&body.priority)  // $5: 同上
    // ---------------------------------------------------------------------------
    // Option<Option<Uuid>> パターンの活用
    // ---------------------------------------------------------------------------
    // body.category_id は Option<Option<Uuid>> 型（二重 Option）。
    //   - None: リクエストに category_id フィールドが含まれない → 更新しない
    //   - Some(None): category_id: null が明示的に送信された → NULL にセット
    //   - Some(Some(uuid)): 新しい値が送信された → その値にセット
    //
    // 【is_some() — $6: bool 値として bind】
    //   body.category_id.is_some() は外側の Option が Some かどうかを返す。
    //   つまり「category_id フィールドが送信されたか」を bool で表現。
    //   CASE WHEN $6（true）THEN $7 ELSE category_id END で条件分岐。
    //
    // 【.flatten() — $7: Option<Uuid> に変換】
    //   Option<Option<Uuid>> を Option<Uuid> にフラット化する。
    //   None → None, Some(None) → None, Some(Some(uuid)) → Some(uuid)。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option<Option<T>> パターン」参照
    .bind(body.category_id.is_some()) // $6: category_idが送信されたか
    .bind(body.category_id.flatten())  // $7: 新しいcategory_id (null可)
    // 【.execute() の解説】
    //   query() の結果を実行する（結果行を返さない）。
    //   戻り値は PgQueryResult で、rows_affected() 等のメタ情報にアクセスできる。
    //   ここでは結果を使わないが、? でエラーだけ処理している。
    .execute(&state.db)
    .await?;

    // 更新後のチケット詳細を取得して返す。
    // fetch_ticket_detail でコメント・添付ファイルも含めた完全な詳細を取得。
    // .map(Json) で TicketDetail を Json<TicketDetail> に変換。
    fetch_ticket_detail(&state, id).await.map(Json)
}

// =============================================================================
// delete() — チケット削除ハンドラー
// =============================================================================
// HTTP: DELETE /api/tickets/{id}
//
// 【処理の流れ】
//   1. 関連する添付ファイルの Blob パスを取得
//   2. Blob Storage から添付ファイルを削除
//   3. DB からチケットを削除（CASCADE で関連レコードも削除）
//   4. 204 No Content を返す
//
// 【戻り値 Result<StatusCode, AppError>】
//   ボディなしのレスポンス。StatusCode 単体も IntoResponse を実装しているので、
//   Ok(StatusCode::NO_CONTENT) で 204 レスポンスが返る。
//   → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
pub async fn delete(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    // ---------------------------------------------------------------------------
    // 関連 Blob の削除 — sqlx::query_scalar で複数行取得
    // ---------------------------------------------------------------------------
    // チケットに直接添付されたファイルと、コメント経由の添付ファイルの
    // Blob Storage 上のパスを全て取得する。
    //
    // 【query_scalar::<_, String> + fetch_all の解説】
    //   query_scalar で 1 カラム（blob_path）だけ取得し、
    //   fetch_all で全行を Vec<String> として返す。
    //   query_as だと構造体が必要だが、1カラムなら query_scalar が簡潔。
    let blob_paths = sqlx::query_scalar::<_, String>(
        r#"SELECT a.blob_path FROM helpdesk.attachment a
           WHERE a.ticket_id = $1
              OR a.comment_id IN (SELECT id FROM helpdesk.comment WHERE ticket_id = $1)"#,
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;

    // ---------------------------------------------------------------------------
    // Blob Storage からファイルを削除
    // ---------------------------------------------------------------------------
    // 【&blob_paths — 参照でイテレート】
    //   for blob_path in &blob_paths は blob_paths の各要素を参照（&String）として借用する。
    //   blob_paths の所有権は奪わないので、後で必要なら blob_paths を再利用できる。
    //   &String は自動的に &str にデリファレンスされる（Deref coercion）。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用」参照
    //
    // 【let _ = ... の解説】
    //   `_` に代入することで戻り値（Result）を明示的に無視する。
    //   Blob 削除が失敗してもチケット削除は続行するという設計判断。
    //   （Blob が孤立しても DB レコードは削除される = 最悪 Blob は後で清掃）
    for blob_path in &blob_paths {
        let _ = state.blob_service.delete(blob_path).await;
    }

    // ---------------------------------------------------------------------------
    // DB からチケットを削除
    // ---------------------------------------------------------------------------
    // 【.execute() の戻り値の活用】
    //   execute() は PgQueryResult を返す。
    //   rows_affected() で実際に削除された行数を確認できる。
    //   0 行 = 該当チケットが存在しなかった → 404 エラー。
    let result =
        sqlx::query("DELETE FROM helpdesk.ticket WHERE id = $1")
            .bind(id)
            .execute(&state.db)
            .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("チケット".to_string()));
    }

    // 204 No Content: 削除成功、レスポンスボディなし。
    Ok(StatusCode::NO_CONTENT)
}

// =============================================================================
// fetch_ticket_detail() — チケット詳細取得ヘルパー関数（内部用）
// =============================================================================
// get() と update() の両方から呼ばれる共通ロジック。
// チケット本体 + コメント一覧 + 添付ファイル一覧を取得して TicketDetail に組み立てる。
//
// 【pub でない（private）理由】
//   この関数はこのモジュール内からのみ呼ばれるヘルパーなので、
//   pub キーワードを付けない（モジュール外からアクセス不可）。
//
// 【引数 state: &crate::AppState の解説】
//   この関数は Axum のハンドラーではなく内部ヘルパーなので、
//   Extractor（State<SharedState>）ではなく直接 &AppState を参照で受け取る。
//   &AppState（参照）で十分な理由: state は読み取り専用で使うだけなので、
//   所有権を移動させる必要がない。
//   → 詳しくは docs/backend/axum-patterns-guide.md「ライフタイム — Axum ではほぼ不要な理由」参照
//
// 【引数 id: Uuid の解説】
//   Uuid は Copy トレイトを実装しているので、値渡しでも自動的にコピーされる。
//   呼び出し元の id はそのまま使い続けられる。
//   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
async fn fetch_ticket_detail(
    state: &crate::AppState,
    id: Uuid,
) -> Result<TicketDetail, AppError> {
    // ---------------------------------------------------------------------------
    // チケット本体の取得 — fetch_optional + ok_or_else パターン
    // ---------------------------------------------------------------------------
    // 【fetch_optional → ok_or_else → ? のチェーンの解説】
    //   この3つのメソッドチェーンは以下のステップで処理される:
    //
    //   Step 1: .fetch_optional(&state.db).await?
    //     DB クエリを実行。結果は Result<Option<TicketWithCategoryRow>, sqlx::Error>。
    //     ? で sqlx::Error をハンドル → Ok(Option<Row>) を取り出す。
    //
    //   Step 2: .ok_or_else(|| AppError::NotFound(...))
    //     Option を Result に変換する。
    //     Some(row) → Ok(row)、None → Err(AppError::NotFound(...))
    //     ok_or_else はクロージャ（|| ...）を受け取り、None の場合のみ評価する（遅延評価）。
    //     ok_or("固定エラー") と違い、エラーの構築コストが None の場合にのみ発生する。
    //     → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option<T>」参照
    //
    //   Step 3: 末尾の ?
    //     Step 2 の Result が Err なら即座に return（エラー伝播）。
    //     Ok(row) なら row を取り出して変数に束縛。
    //     → 詳しくは docs/backend/rust-patterns-for-beginners.md「Result<T, E> と ? 演算子」参照
    let row = sqlx::query_as::<_, TicketWithCategoryRow>(
        r#"SELECT t.id, t.title, t.description,
                  t.status::text, t.priority::text,
                  t.category_id, t.created_at, t.updated_at,
                  c.name AS category_name
           FROM helpdesk.ticket t
           LEFT JOIN helpdesk.category c ON c.id = t.category_id
           WHERE t.id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("チケット".to_string()))?;

    // Row → レスポンス型変換。row の所有権は into() に移動する。
    let ticket: TicketWithCategory = row.into();

    // ---------------------------------------------------------------------------
    // コメント一覧の取得
    // ---------------------------------------------------------------------------
    // query_as::<_, Comment> でコメントテーブルの行を Comment 構造体にマッピング。
    // fetch_all で全コメントを Vec<Comment> として取得。
    // ORDER BY created_at ASC で作成日時の古い順にソート。
    let comments = sqlx::query_as::<_, Comment>(
        "SELECT id, ticket_id, body, created_at FROM helpdesk.comment WHERE ticket_id = $1 ORDER BY created_at ASC",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;

    // ---------------------------------------------------------------------------
    // 添付ファイル一覧の取得（チケット直接 + コメント経由）
    // ---------------------------------------------------------------------------
    // 1回のクエリでチケットに関連する全添付ファイルを取得し、
    // 後でコード側でチケット直接分とコメント経由分に振り分ける。
    // DB への問い合わせ回数を減らすための効率化パターン。
    let all_attachments = sqlx::query_as::<_, Attachment>(
        r#"SELECT id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at
           FROM helpdesk.attachment
           WHERE ticket_id = $1 OR comment_id IN (SELECT id FROM helpdesk.comment WHERE ticket_id = $1)
           ORDER BY created_at ASC"#,
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;

    // ---------------------------------------------------------------------------
    // チケット直接の添付ファイルをフィルタリング
    // ---------------------------------------------------------------------------
    // 【.iter() の解説】
    //   .iter() は Vec の各要素を「参照」(&Attachment) として借用するイテレータを作る。
    //   into_iter() と違い、all_attachments の所有権を奪わない。
    //   all_attachments は後でコメントの添付ファイル振り分けにも使うため、
    //   ここで所有権を消費してはいけない。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「クロージャとイテレータ」参照
    //
    // 【.filter(|a| ...) の解説】
    //   クロージャ |a| でフィルタ条件を指定。a は &&Attachment 型（iter() が返す参照の参照）。
    //   ticket_id == Some(id): チケットに直接紐づく添付ファイル
    //   comment_id.is_none(): コメント経由でない（チケット直接の添付）
    //
    // 【.cloned() の解説】
    //   .iter() は参照のイテレータなので、collect() すると Vec<&Attachment> になってしまう。
    //   .cloned() で &Attachment → Attachment にクローン（コピー）する。
    //   Attachment は #[derive(Clone)] が付いているので .clone() が可能。
    //   ※ into_iter() + filter を使えば cloned() は不要だが、
    //     all_attachments を後でも使うため iter() + cloned() パターンを採用している。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
    let ticket_attachments: Vec<Attachment> = all_attachments
        .iter()
        .filter(|a| a.ticket_id == Some(id) && a.comment_id.is_none())
        .cloned()
        .collect();

    // ---------------------------------------------------------------------------
    // コメントごとの添付ファイルをマッピング
    // ---------------------------------------------------------------------------
    // 各コメントに対して、そのコメントに紐づく添付ファイルを割り当てる。
    //
    // 【comments.into_iter() の解説】
    //   into_iter() で comments の所有権をイテレータに移動。
    //   各 Comment の所有権が map のクロージャ |c| に移動する。
    //   comments はこの後使わないので所有権を渡して問題ない。
    //   （.iter() にすると &Comment になり、フィールドの所有権を CommentWithAttachments に
    //    移動できないため、.clone() が必要になってしまう。into_iter() の方が効率的。）
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「クロージャとイテレータ」参照
    //
    // 【all_attachments.iter() をクロージャ内で使う理由】
    //   クロージャ |c| 内で all_attachments を参照している。
    //   all_attachments.iter() は参照のイテレータなので、
    //   all_attachments の所有権はクロージャにキャプチャされない（参照でキャプチャ）。
    //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「クロージャと move キーワードの基礎」参照
    let comments_with_attachments: Vec<CommentWithAttachments> = comments
        .into_iter()
        .map(|c| {
            // このコメントに紐づく添付ファイルだけをフィルタ
            let comment_attachments: Vec<Attachment> = all_attachments
                .iter()
                .filter(|a| a.comment_id == Some(c.id))
                .cloned()
                .collect();
            // Comment + 添付ファイル一覧 → CommentWithAttachments 構造体に変換
            CommentWithAttachments {
                id: c.id,
                ticket_id: c.ticket_id,
                body: c.body,
                created_at: c.created_at,
                attachments: comment_attachments,
            }
        })
        .collect();

    // ---------------------------------------------------------------------------
    // TicketDetail レスポンスの構築
    // ---------------------------------------------------------------------------
    // 全てのデータを TicketDetail 構造体にまとめて返す。
    // ticket（TicketWithCategory）の各フィールドの所有権を TicketDetail に移動する。
    // ticket は into() で row から変換済みの owned 型なので、所有権の移動が可能。
    Ok(TicketDetail {
        id: ticket.id,
        title: ticket.title,
        description: ticket.description,
        status: ticket.status,
        priority: ticket.priority,
        category_id: ticket.category_id,
        category: ticket.category,
        comments: comments_with_attachments,
        attachments: ticket_attachments,
        created_at: ticket.created_at,
        updated_at: ticket.updated_at,
    })
}
