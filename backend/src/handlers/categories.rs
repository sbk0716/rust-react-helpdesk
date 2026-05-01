// =============================================================================
// handlers/categories.rs — カテゴリ CRUD ハンドラ
// =============================================================================
//
// チケットを分類するカテゴリの CRUD（作成・読み取り・更新・削除）操作を提供します。
//
// エンドポイント:
//   GET    /api/categories        → list()   カテゴリ一覧取得
//   GET    /api/categories/{id}   → get()    カテゴリ詳細取得
//   POST   /api/categories        → create() カテゴリ作成
//   PUT    /api/categories/{id}   → update() カテゴリ更新
//   DELETE /api/categories/{id}   → delete() カテゴリ削除
//
// 設計ポイント:
//   - Category 構造体を DB 行マッピングとレスポンスの両方に使用（シンプルな CRUD パターン）
//   - 一意制約違反（カテゴリ名重複）を検出して 409 Conflict を返す
//   - COALESCE を使った部分更新パターン
//
// → 詳しくは docs/backend/routing-and-handlers.md 参照
// =============================================================================

// Axum のエクストラクタ（Extractor）をインポート
// Path: URL パスパラメータ（例: /categories/{id} の id）を抽出
// State: Router に設定した共有状態（SharedState）を取得
use axum::extract::{Path, State};
use axum::http::StatusCode;
// Json: リクエストボディの JSON デシリアライズ / レスポンスの JSON シリアライズ
use axum::Json;
use uuid::Uuid;

// crate:: は現在のクレート（helpdesk_backend）のルートを指します。
// lib.rs で pub mod した各モジュールにアクセスできます。
use crate::error::AppError;
use crate::models::category::{Category, CreateCategoryRequest, UpdateCategoryRequest};
use crate::SharedState;

// ---------------------------------------------------------------------------
// list — カテゴリ一覧取得
// ---------------------------------------------------------------------------
// GET /api/categories
//
// ハンドラの引数パターン:
//   State(state): State<SharedState>
//   ↑ 分割束縛（destructuring）: State 構造体の中身を直接 state 変数に取り出します。
//   これは以下と同等です:
//     let state_wrapper: State<SharedState> = ...;
//     let state = state_wrapper.0;  // State はタプル構造体 State(T) なので .0 でアクセス
//
// 戻り値:
//   Result<Json<Vec<Category>>, AppError>
//   成功時: カテゴリの配列を JSON で返す
//   失敗時: AppError が IntoResponse により HTTP エラーレスポンスに変換される
// → 詳しくは docs/backend/axum-patterns-guide.md「State エクストラクタと DI パターン」参照
pub async fn list(State(state): State<SharedState>) -> Result<Json<Vec<Category>>, AppError> {
    // sqlx::query_as::<_, Category>() は DB クエリの結果を Category 構造体に変換します。
    //
    // Turbofish ::<_, Category> の意味:
    //   第1型パラメータ _: DB ドライバの型（Postgres）。推論に任せるので _ を使用。
    //   第2型パラメータ Category: クエリ結果をマッピングする構造体。
    //   Category には sqlx::FromRow が derive されているため、カラム名とフィールド名が
    //   一致すれば自動的にマッピングされます。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Turbofish 構文」参照
    let categories = sqlx::query_as::<_, Category>(
        "SELECT id, name, description, created_at, updated_at FROM helpdesk.category ORDER BY name",
    )
    // .fetch_all() は全行を Vec<Category> として返します。
    // &state.db は PgPool の参照。state は Arc<AppState> なので、
    // Arc を通じて AppState のフィールドに直接アクセスできます（Deref コアーション）。
    .fetch_all(&state.db)
    // .await で非同期クエリの完了を待ちます。
    .await?;
    // ↑ ? 演算子: Result が Err の場合、sqlx::Error → AppError::Database に自動変換して
    //   関数から早期リターンします。

    // Ok(Json(categories)): 成功を表す Ok で Json ラッパーを返します。
    // Vec<Category> は Serialize を実装しているので JSON 配列に変換されます。
    Ok(Json(categories))
}

// ---------------------------------------------------------------------------
// get — カテゴリ詳細取得
// ---------------------------------------------------------------------------
// GET /api/categories/{id}
//
// Path(id): Path<Uuid> は URL パスの {id} 部分を Uuid 型として抽出します。
// Axum 0.8 では URL パラメータに {} を使います（旧版の :id とは異なる）。
// → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序ルール」参照
pub async fn get(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Category>, AppError> {
    let category = sqlx::query_as::<_, Category>(
        "SELECT id, name, description, created_at, updated_at FROM helpdesk.category WHERE id = $1",
    )
    // .bind(id): SQL の $1 プレースホルダに Uuid 値をバインドします。
    // sqlx はプリペアドステートメントを使うため、SQL インジェクションの心配はありません。
    .bind(id)
    // .fetch_optional(): 0行または1行を Option<Category> として返します。
    // 該当行がなければ None、あれば Some(category)。
    // .fetch_one() と違い、行がない場合にエラーにならないため、
    // 「見つからない」ケースを明示的にハンドリングできます。
    .fetch_optional(&state.db)
    .await?
    // .ok_or_else(): Option を Result に変換します。
    //   Some(val) → Ok(val)
    //   None → Err(AppError::NotFound(...))
    // || は遅延評価のクロージャ。None の場合のみ AppError が生成されます。
    .ok_or_else(|| AppError::NotFound("カテゴリ".to_string()))?;

    Ok(Json(category))
}

// ---------------------------------------------------------------------------
// create — カテゴリ作成
// ---------------------------------------------------------------------------
// POST /api/categories
//
// 引数の順序: State, Json
// Json<T> はリクエストボディを消費（consume）する Extractor です。
// ボディを消費する Extractor は引数の最後に配置する必要があります。
// → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序ルール」参照
//
// 戻り値: (StatusCode, Json<Category>)
// タプルで StatusCode を指定すると、デフォルトの 200 OK ではなく
// 指定したステータスコード（ここでは 201 CREATED）を返せます。
// → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
pub async fn create(
    State(state): State<SharedState>,
    Json(body): Json<CreateCategoryRequest>,
) -> Result<(StatusCode, Json<Category>), AppError> {
    // バリデーション: カテゴリ名が空でないことを確認
    if body.name.is_empty() {
        return Err(AppError::BadRequest("カテゴリ名は必須です".to_string()));
    }

    let category = sqlx::query_as::<_, Category>(
        "INSERT INTO helpdesk.category (name, description) VALUES ($1, $2) RETURNING id, name, description, created_at, updated_at",
    )
    // &body.name は String の参照（&str）を渡しています。
    // sqlx の bind は &T を受け取るので、& を付けて参照を渡します。
    .bind(&body.name)
    // Option<String> もそのまま bind できます。None は SQL の NULL になります。
    .bind(&body.description)
    .fetch_one(&state.db)
    .await
    // .map_err() は Err の場合にエラーを変換するメソッドです。
    // ? を使う前にエラーの種類を判別して、適切な AppError バリアントに変換します。
    .map_err(|e| {
        // if let でパターンマッチ: sqlx::Error の中身が Database エラーかチェック
        // ref はパターン内での参照取得。e の所有権を移動させずに db_err を参照として取得。
        if let sqlx::Error::Database(ref db_err) = e {
            // .constraint() で違反した制約名を取得。
            // category_name_key はユニーク制約の名前（マイグレーションで定義）。
            if db_err.constraint() == Some("category_name_key") {
                return AppError::Conflict(format!("カテゴリ名 '{}' は既に存在します", body.name));
            }
        }
        // その他の DB エラーはそのまま AppError::Database に変換
        AppError::Database(e)
    })?;

    Ok((StatusCode::CREATED, Json(category)))
}

// ---------------------------------------------------------------------------
// update — カテゴリ更新
// ---------------------------------------------------------------------------
// PUT /api/categories/{id}
//
// 引数の順序: State, Path, Json
// Path はボディを消費しないので State の次に配置。
// Json はボディを消費するので最後に配置。
pub async fn update(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateCategoryRequest>,
) -> Result<Json<Category>, AppError> {
    // 存在確認: まず対象カテゴリが存在するか確認してから更新
    // query_scalar は単一カラム・単一行の値を取得するための軽量なクエリメソッド。
    // ::<_, Uuid> で Uuid 型として取得。
    let existing = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM helpdesk.category WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;

    // .is_none() は Option が None かどうかをチェック。
    // 存在しない場合は 404 NotFound を返す。
    if existing.is_none() {
        return Err(AppError::NotFound("カテゴリ".to_string()));
    }

    // COALESCE($2, name): $2（body.name）が NULL（= None）の場合は既存値を維持。
    // これにより、リクエストに含まれたフィールドのみを更新する「部分更新」を実現。
    // RETURNING で更新後の行を取得し、追加の SELECT クエリを省略。
    let category = sqlx::query_as::<_, Category>(
        r#"UPDATE helpdesk.category
           SET name = COALESCE($2, name),
               description = COALESCE($3, description)
           WHERE id = $1
           RETURNING id, name, description, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .fetch_one(&state.db)
    .await
    // create() と同様に、ユニーク制約違反を検出して 409 Conflict を返す
    .map_err(|e| {
        if let sqlx::Error::Database(ref db_err) = e {
            if db_err.constraint() == Some("category_name_key") {
                return AppError::Conflict("カテゴリ名が重複しています".to_string());
            }
        }
        AppError::Database(e)
    })?;

    Ok(Json(category))
}

// ---------------------------------------------------------------------------
// delete — カテゴリ削除
// ---------------------------------------------------------------------------
// DELETE /api/categories/{id}
//
// 戻り値: Result<StatusCode, AppError>
// 削除成功時はボディなしの 204 No Content を返します。
// StatusCode 単体も Axum の IntoResponse を実装しているため、そのまま返せます。
pub async fn delete(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    // sqlx::query() は行を返さない DELETE/UPDATE 文に使用します。
    // query_as() と違い、結果を構造体にマッピングしません。
    let result =
        sqlx::query("DELETE FROM helpdesk.category WHERE id = $1")
            .bind(id)
            // .execute() はクエリを実行し、影響を受けた行数等の情報を返します。
            .execute(&state.db)
            .await?;

    // .rows_affected() で削除された行数をチェック。
    // 0 行 = 対象が存在しなかった → 404 を返す。
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("カテゴリ".to_string()));
    }

    // StatusCode::NO_CONTENT (204) を返す。レスポンスボディはなし。
    Ok(StatusCode::NO_CONTENT)
}
