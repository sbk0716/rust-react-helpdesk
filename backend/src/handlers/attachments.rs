// =============================================================================
// handlers/attachments.rs — 添付ファイル関連のHTTPハンドラー
// =============================================================================
//
// このファイルは Helpdesk アプリの「添付ファイル」機能に関する全APIエンドポイント
// のハンドラー関数を定義しています。
//
// 【このファイルで扱う機能】
//   - チケットへのファイルアップロード (POST /api/tickets/:ticket_id/attachments)
//   - コメントへのファイルアップロード (POST /api/tickets/:ticket_id/comments/:comment_id/attachments)
//   - ファイルダウンロード (GET /api/attachments/:id/download)
//   - ファイル削除 (DELETE /api/attachments/:id)
//   - AI要約生成 (POST /api/attachments/:id/summarize)
//
// 【学習ポイント — このファイルで学べるRustパターン】
//   1. Axum の Extractor 引数順序ルール（State, Path, Multipart の順番が重要）
//   2. Multipart ファイルアップロードパターン（なぜ Multipart は最後の引数か）
//   3. sqlx の3種類のクエリ関数（query_as, query_scalar, query）の使い分け
//   4. Response::builder() によるカスタムレスポンス構築
//   5. ? 演算子によるエラー伝播チェーン
//   6. 所有権と借用の実践パターン（&str, .to_string(), .to_vec()）
//   7. Azure Blob Storage との連携（アップロード/ダウンロード/削除）
//
// → 詳しくは docs/backend/axum-patterns-guide.md「Multipart ファイルアップロードの注意点」参照
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用（基本ルール）」参照
// → 詳しくは docs/backend/services.md「BlobStorageService」参照
// =============================================================================

// ---------------------------------------------------------------------------
// use 文 — 外部クレートとプロジェクト内モジュールのインポート
// ---------------------------------------------------------------------------
// Rust では、使いたい型や関数を `use` で明示的にインポートする必要がある。
// Python の `from xxx import yyy` に相当する。

// axum::body::Body — HTTPレスポンスのボディを表す型。
// ファイルダウンロード時に Body::from(data) でバイナリデータをレスポンスボディに変換する。
use axum::body::Body;

// axum::extract — リクエストからデータを「抽出（Extract）」するための型群。
// Axum では、ハンドラー関数の引数の型を見て、リクエストから自動的にデータを取り出す。
// これを「Extractor（抽出器）」パターンと呼ぶ。
// → 詳しくは docs/backend/axum-patterns-guide.md「Axum ハンドラーの引数と戻り値の仕組み」参照
//
// - Multipart: マルチパートフォームデータ（ファイルアップロード）を読み取る Extractor
// - Path:      URLパスパラメータ（例: /tickets/{id} の {id}）を取り出す Extractor
// - State:     アプリケーション共有状態（DB接続プール等）を取り出す Extractor
use axum::extract::{Multipart, Path, State};

// axum::http — HTTP プロトコル関連の型群。
// - header: Content-Type, Content-Disposition 等のHTTPヘッダー定数
// - StatusCode: 201 Created, 204 No Content 等のHTTPステータスコード
use axum::http::{header, StatusCode};

// axum::response::Response — カスタムHTTPレスポンスを構築するための型。
// Response::builder() でヘッダーやステータスコードを細かく制御できる。
// ファイルダウンロードのように、JSON以外のレスポンスを返すときに使う。
// → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
use axum::response::Response;

// axum::Json — JSONリクエスト/レスポンスのためのExtractor兼レスポンス型。
// 引数に書くとリクエストボディからJSONをデシリアライズし、
// 戻り値に書くと構造体をJSONにシリアライズしてレスポンスを返す。
use axum::Json;

// uuid::Uuid — UUID（Universally Unique Identifier）を表す型。
// DB のプライマリキーやファイルパスの一意性確保に使用。
// Uuid は Copy トレイトを実装しているため、代入時に自動コピーされる（ムーブしない）。
// → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
use uuid::Uuid;

// crate:: — このプロジェクト（クレート）内のモジュールからのインポート。
// - AppError:          全ハンドラー共通のエラー型。IntoResponse を実装しており、
//                      エラーの種別に応じたHTTPステータスコードとJSONレスポンスを自動生成する。
// - AiSummaryResponse: AI要約レスポンス用の構造体（id + ai_summary）
// - Attachment:        添付ファイルのDB行に対応する構造体（sqlx::FromRow を derive）
// - SharedState:       Arc<AppState> の型エイリアス。全ハンドラーで共有する状態。
use crate::error::AppError;
use crate::models::attachment::{AiSummaryResponse, Attachment};
use crate::SharedState;

// =============================================================================
// upload_to_ticket — チケットへのファイルアップロード
// =============================================================================
// HTTPメソッド: POST
// パス:         /api/tickets/:ticket_id/attachments
//
// 【処理の流れ】
//   1. 指定されたチケットがDBに存在するか確認
//   2. Multipart リクエストからファイルデータを抽出
//   3. Azure Blob Storage にファイルをアップロード
//   4. DB に添付ファイルのメタ情報を保存
//   5. 作成された Attachment を 201 Created で返す
//
// 【Extractor引数の順序ルール ★重要★】
//   State(state)  → リクエストボディを消費しない → どこに置いてもOK
//   Path(id)      → リクエストボディを消費しない → どこに置いてもOK
//   multipart     → リクエストボディ全体を消費する → 必ず最後！
//
//   Multipart や Json はHTTPリクエストのボディを「消費」（読み取って使い切る）する。
//   もしこれらを引数の途中に置くと、後続の Extractor がボディを読めなくなる。
//   そのため「ボディを消費する Extractor は常に最後の引数」というルールがある。
//   → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序に注意」参照
// ---------------------------------------------------------------------------
pub async fn upload_to_ticket(
    // State(state) — Axum の State Extractor。
    // State<SharedState> という型を引数に書くだけで、Axum が自動的に
    // Router に登録された Arc<AppState> を注入してくれる（DIパターン）。
    // `State(state)` の書き方は「パターンマッチによる分割代入」で、
    // State 構造体の中身（Arc<AppState>）を state 変数に取り出している。
    // → 詳しくは docs/backend/axum-patterns-guide.md「Axum の State パターン」参照
    State(state): State<SharedState>,

    // Path(ticket_id) — URLパスの :ticket_id 部分を Uuid 型として取り出す。
    // 例: /api/tickets/550e8400-e29b-41d4-a716-446655440000/attachments
    //     → ticket_id = Uuid("550e8400-e29b-41d4-a716-446655440000")
    // Uuid は Copy トレイトを実装しているので、ticket_id を複数箇所で使っても
    // 所有権の問題は発生しない（自動的にビットコピーされる）。
    Path(ticket_id): Path<Uuid>,

    // multipart — Multipart Extractor。リクエストボディ全体を消費するため、
    // 必ず引数の最後に置く。パターンマッチ分割代入は不要（そのまま変数として受け取る）。
    // → 詳しくは docs/backend/axum-patterns-guide.md「Multipart ファイルアップロードの注意点」参照
    multipart: Multipart,

// 【戻り値の型】Result<(StatusCode, Json<Attachment>), AppError>
//
// - 成功時: タプル (StatusCode::CREATED, Json(attachment)) を返す。
//   タプルの第1要素がHTTPステータスコード(201)、第2要素がJSONレスポンスボディ。
//   Axum はこのタプルを自動的にHTTPレスポンスに変換する（IntoResponse トレイト）。
//   → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
//
// - 失敗時: AppError を返す。AppError は IntoResponse を実装しており、
//   エラー種別に応じたステータスコード（404, 400, 500 等）とJSONエラーメッセージを返す。
//   → 詳しくは docs/backend/axum-patterns-guide.md「エラーハンドリング — IntoResponse 実装」参照
) -> Result<(StatusCode, Json<Attachment>), AppError> {
    // ---------------------------------------------------------------------------
    // Step 1: チケット存在確認
    // ---------------------------------------------------------------------------
    // sqlx::query_scalar — 単一のスカラー値（1行1列）を取得するクエリ関数。
    //
    // Turbofish 構文 ::<_, Uuid> の意味:
    //   - 第1型パラメータ `_` : DBドライバーの型（コンパイラに推論させる）
    //   - 第2型パラメータ `Uuid` : 取得するスカラー値の型
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Turbofish 構文」参照
    //
    // .bind(ticket_id) — SQLの $1 プレースホルダーに値をバインド（束縛）する。
    //   ticket_id は Uuid 型で Copy を実装しているため、bind に渡しても
    //   後で再利用できる（所有権は移動しない）。
    //
    // .fetch_optional(&state.db) — 結果が0行の可能性がある場合に使う。
    //   - 行がある → Some(Uuid)
    //   - 行がない → None
    //   &state.db は &PgPool（参照渡し）。プールから接続を「借りる」だけで、
    //   クエリ終了後に接続は自動的にプールに返却される。
    //
    // .await? — 2つの処理を1つにまとめた書き方:
    //   .await  → 非同期処理（DB問い合わせ）の完了を待つ
    //   ?       → Result が Err の場合、AppError に変換して即 return する
    //            （From<sqlx::Error> for AppError が実装されているため自動変換される）
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Result<T, E> と ? 演算子」参照
    let exists =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM helpdesk.ticket WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(&state.db)
            .await?;

    // exists は Option<Uuid> 型。
    // .is_none() で None（チケットが存在しない）かを判定する。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「Option<T>」参照
    if exists.is_none() {
        // `return Err(...)` で関数を即座に終了し、エラーレスポンスを返す。
        // AppError::NotFound は 404 Not Found に変換される。
        // "チケット".to_string() — &str リテラルを String に変換。
        // AppError::NotFound は String 型のフィールドを要求するため、
        // &str（借用）から String（所有権あり）への変換が必要。
        // → 詳しくは docs/backend/rust-patterns-for-beginners.md「String と &str」参照
        return Err(AppError::NotFound("チケット".to_string()));
    }

    // ---------------------------------------------------------------------------
    // Step 2: Multipart リクエストからファイルデータを抽出
    // ---------------------------------------------------------------------------
    // extract_file() はこのファイル末尾で定義されているヘルパー関数。
    // Multipart データから "file" フィールドを探し、ファイル名・Content-Type・バイナリデータの
    // タプル (String, String, Vec<u8>) を返す。
    //
    // multipart の所有権は extract_file() に移動する（ムーブ）。
    // Multipart は内部状態を持つストリームなので、Copy も Clone もできない。
    // → この関数内では multipart を以後使わないので問題ない。
    let (file_name, content_type, data) = extract_file(multipart).await?;

    // ---------------------------------------------------------------------------
    // Step 3: Azure Blob Storage にファイルをアップロード
    // ---------------------------------------------------------------------------
    // ★所有権の重要ポイント★
    // data.len() を先に取得してから blob_service.upload() に data を渡している。
    // なぜなら upload() は data: Vec<u8> の所有権を取得する（ムーブ）ため、
    // upload() の後では data にアクセスできなくなるから。
    //
    // 【よくある間違い】
    //   blob_service.upload(..., data, ...).await?;
    //   let file_size = data.len();  // ❌ コンパイルエラー！data はもう使えない
    //
    // 【正しい順序】（このコードの書き方）
    //   let file_size = data.len();  // ✅ 所有権移動の前に取得
    //   blob_service.upload(..., data, ...).await?;
    //
    // → 詳しくは docs/backend/axum-patterns-guide.md「所有権と借用 — よくある所有権エラーと対処法」参照
    let file_size = data.len() as i64;

    // state.blob_service.upload() — Azure Blob Storage にファイルをアップロード。
    //
    // 引数の所有権/借用パターン:
    //   - ticket_id: Uuid（Copy 型なので自動コピー。所有権の心配不要）
    //   - &file_name: &str（参照で渡す。file_name は後で DB 保存にも使うため、所有権を渡さない）
    //   - data: Vec<u8>（所有権を渡す。Azure SDK の put_block_blob() が HTTP ボディとしてデータを消費するため）
    //   - &content_type: &str（参照で渡す。content_type も後で DB 保存に使う）
    //
    // → 詳しくは docs/backend/axum-patterns-guide.md「所有権と借用 — このプロジェクトの具体例」参照
    // → 詳しくは docs/backend/services.md「BlobStorageService — メソッド一覧」参照
    //
    // 戻り値の blob_path は "{ticket_id}/{uuid}__{file_name}" 形式の文字列。
    // → 詳しくは docs/backend/services.md「Blob パスの命名規則」参照
    let blob_path = state
        .blob_service
        .upload(ticket_id, &file_name, data, &content_type)
        .await?;

    // ---------------------------------------------------------------------------
    // Step 4: DB に添付ファイルのメタ情報を保存
    // ---------------------------------------------------------------------------
    // sqlx::query_as — クエリ結果を指定した構造体にマッピングする関数。
    //
    // Turbofish ::<_, Attachment> の意味:
    //   - `_`: DBドライバー（推論に任せる）
    //   - `Attachment`: 結果をマッピングする構造体。
    //     Attachment には #[derive(sqlx::FromRow)] が付いており、
    //     DB の列名と構造体のフィールド名が自動的に対応づけられる。
    //
    // r#"..."# — Rust の「生文字列リテラル」。
    //   通常の文字列 "..." では、内部の " をエスケープする必要があるが、
    //   r#"..."# では " をそのまま書ける。複数行のSQLを書くのに便利。
    //
    // RETURNING句 — INSERT と同時に挿入された行のデータを返す PostgreSQL の機能。
    //   これにより、挿入後に別途 SELECT する必要がなくなる。
    //
    // .bind() の順番は SQL の $1, $2, $3... に対応する。
    //   .bind(ticket_id)     → $1
    //   .bind(&file_name)    → $2（参照で渡す：String は Copy ではないので、
    //                             所有権を渡すと後で使えなくなる。ただしここでは
    //                             最後の使用なので所有権を渡しても問題ないが、
    //                             &str で渡す方が一般的で安全）
    //   .bind(file_size)     → $3（i64 は Copy 型なので自動コピー）
    //   .bind(&content_type) → $4（同上、参照で渡す）
    //   .bind(&blob_path)    → $5（同上、参照で渡す）
    //
    // .fetch_one() — 結果が必ず1行あることを期待する場合に使う。
    //   RETURNING句付きの INSERT は必ず1行返すので fetch_one が適切。
    //   もし0行なら sqlx::Error が発生し、? で AppError::Database に変換される。
    let attachment = sqlx::query_as::<_, Attachment>(
        r#"INSERT INTO helpdesk.attachment (ticket_id, file_name, file_size, content_type, blob_path)
           VALUES ($1, $2, $3, $4, $5)
           RETURNING id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at"#,
    )
    .bind(ticket_id)
    .bind(&file_name)
    .bind(file_size)
    .bind(&content_type)
    .bind(&blob_path)
    .fetch_one(&state.db)
    .await?;

    // ---------------------------------------------------------------------------
    // Step 5: 成功レスポンスを返す
    // ---------------------------------------------------------------------------
    // タプル (StatusCode::CREATED, Json(attachment)) を返す。
    // Axum はこのタプルを「HTTPステータスコード 201 + JSON ボディ」のレスポンスに変換する。
    // タプル (StatusCode, Json<T>) が IntoResponse トレイトを実装しているため可能。
    // → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け」参照
    Ok((StatusCode::CREATED, Json(attachment)))
}

// =============================================================================
// upload_to_comment — コメントへのファイルアップロード
// =============================================================================
// HTTPメソッド: POST
// パス:         /api/tickets/:ticket_id/comments/:comment_id/attachments
//
// 【upload_to_ticket との違い】
//   - URLに ticket_id と comment_id の2つのパスパラメータがある
//   - DB保存時に comment_id も INSERT する
//   - コメントの存在確認時に ticket_id との紐付けもチェックする
// ---------------------------------------------------------------------------
pub async fn upload_to_comment(
    State(state): State<SharedState>,

    // Path((ticket_id, comment_id)) — 複数のパスパラメータをタプルで受け取る。
    // URL /api/tickets/:ticket_id/comments/:comment_id/attachments から
    // 2つの Uuid を一度に取り出す。
    //
    // タプルのパターンマッチ分割代入:
    //   Path((ticket_id, comment_id)): Path<(Uuid, Uuid)>
    //   外側の Path(...) で Path 構造体の中身を取り出し、
    //   内側の (ticket_id, comment_id) でタプルの各要素を変数に束縛する。
    Path((ticket_id, comment_id)): Path<(Uuid, Uuid)>,

    // multipart は引数の最後に置く（ボディ消費ルール）。
    // → upload_to_ticket のコメント参照
    multipart: Multipart,
) -> Result<(StatusCode, Json<Attachment>), AppError> {
    // コメント存在確認
    // ticket_id との紐付けも確認することで、別のチケットのコメントIDを
    // 指定された場合にも 404 を返す（セキュリティ上の配慮）。
    let exists = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM helpdesk.comment WHERE id = $1 AND ticket_id = $2",
    )
    .bind(comment_id)
    .bind(ticket_id)
    .fetch_optional(&state.db)
    .await?;

    if exists.is_none() {
        return Err(AppError::NotFound("コメント".to_string()));
    }

    // ファイル抽出 → Blob アップロード → DB保存の流れは upload_to_ticket と同じ。
    // → 各ステップの詳細は upload_to_ticket のコメント参照
    let (file_name, content_type, data) = extract_file(multipart).await?;

    let file_size = data.len() as i64;
    let blob_path = state
        .blob_service
        .upload(ticket_id, &file_name, data, &content_type)
        .await?;

    // upload_to_ticket との違い: comment_id も INSERT する（$2 に comment_id をバインド）。
    let attachment = sqlx::query_as::<_, Attachment>(
        r#"INSERT INTO helpdesk.attachment (ticket_id, comment_id, file_name, file_size, content_type, blob_path)
           VALUES ($1, $2, $3, $4, $5, $6)
           RETURNING id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at"#,
    )
    .bind(ticket_id)
    .bind(comment_id)
    .bind(&file_name)
    .bind(file_size)
    .bind(&content_type)
    .bind(&blob_path)
    .fetch_one(&state.db)
    .await?;

    Ok((StatusCode::CREATED, Json(attachment)))
}

// =============================================================================
// download — 添付ファイルのダウンロード
// =============================================================================
// HTTPメソッド: GET
// パス:         /api/attachments/:id/download
//
// 【戻り値が Result<Response, AppError> である理由】
//   ファイルダウンロードでは JSON ではなくバイナリデータを返す必要があるため、
//   Response::builder() でレスポンスを細かく制御する。
//   Content-Type ヘッダーでファイルの種類（image/png 等）を、
//   Content-Disposition ヘッダーでブラウザにダウンロードさせるかどうかを指定する。
//   → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け — パターン4」参照
// ---------------------------------------------------------------------------
pub async fn download(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    // ---------------------------------------------------------------------------
    // Step 1: DB から添付ファイルのメタ情報を取得
    // ---------------------------------------------------------------------------
    // .fetch_optional() + .ok_or_else() のチェーンパターン:
    //
    // fetch_optional() は Option<Attachment> を返す:
    //   - Some(attachment) → 行が見つかった
    //   - None             → 行が見つからない
    //
    // .ok_or_else(|| AppError::NotFound(...))? は2段階の処理:
    //   1. ok_or_else() — Option を Result に変換する
    //      Some(v)  → Ok(v)
    //      None     → Err(AppError::NotFound("添付ファイル".to_string()))
    //   2. ? — Result が Err なら即 return、Ok なら値を取り出す
    //
    // || AppError::NotFound(...) はクロージャ（無名関数）。
    // ok_or_else はエラー値を「遅延評価」する（None の場合のみクロージャを実行する）。
    // ok_or() と違い、エラー値の生成コストを None の場合だけに限定できる。
    // → 詳しくは docs/backend/rust-patterns-for-beginners.md「unwrap() を使ってはいけない場面」参照
    let attachment = sqlx::query_as::<_, Attachment>(
        r#"SELECT id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at
           FROM helpdesk.attachment WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("添付ファイル".to_string()))?;

    // ---------------------------------------------------------------------------
    // Step 2: Azure Blob Storage からファイルデータをダウンロード
    // ---------------------------------------------------------------------------
    // &attachment.blob_path — blob_path フィールドを参照（&str）で渡す。
    // download() はパス文字列を読むだけなので、所有権を渡す必要はない。
    // → 詳しくは docs/backend/services.md「BlobStorageService — メソッド一覧」参照
    let data = state.blob_service.download(&attachment.blob_path).await?;

    // ---------------------------------------------------------------------------
    // Step 3: カスタム HTTP レスポンスを構築
    // ---------------------------------------------------------------------------
    // Response::builder() — ビルダーパターンでレスポンスを組み立てる。
    // メソッドチェーンでヘッダーやボディを順に設定していく。
    //
    // .header(header::CONTENT_TYPE, ...) — ファイルの MIME タイプを設定。
    //   例: "image/png", "application/pdf" など。
    //   ブラウザはこのヘッダーを見てファイルの表示方法を決める。
    //
    // .header(header::CONTENT_DISPOSITION, ...) — ダウンロード時のファイル名を指定。
    //   "attachment; filename=\"xxx\"" と設定すると、ブラウザがファイルを
    //   ダウンロードダイアログで表示する（インライン表示ではなく保存を促す）。
    //   format!() マクロで動的にファイル名を埋め込む。
    //
    // .body(Body::from(data)) — レスポンスボディにバイナリデータを設定。
    //   Body::from(data) は Vec<u8> を HTTP レスポンスボディに変換する。
    //   data（Vec<u8>）の所有権は Body::from() に移動する。
    //
    // .map_err(|e| AppError::Internal(...))? — ビルダーのエラー処理。
    //   Response::builder().body() は Result を返す。
    //   ヘッダー値が不正な場合などにエラーになりうるため、
    //   map_err で http::Error を AppError::Internal に変換してから ? で伝播する。
    let response = Response::builder()
        .header(header::CONTENT_TYPE, &attachment.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", attachment.file_name),
        )
        .body(Body::from(data))
        .map_err(|e| AppError::Internal(format!("レスポンス構築エラー: {e}")))?;

    Ok(response)
}

// =============================================================================
// delete — 添付ファイルの削除
// =============================================================================
// HTTPメソッド: DELETE
// パス:         /api/attachments/:id
//
// 【戻り値が Result<StatusCode, AppError> である理由】
//   削除成功時はレスポンスボディが不要（204 No Content）なので、
//   StatusCode のみを返す。StatusCode も IntoResponse を実装している。
//   → 詳しくは docs/backend/axum-patterns-guide.md「レスポンス型の使い分け — パターン3」参照
// ---------------------------------------------------------------------------
pub async fn delete(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    // ---------------------------------------------------------------------------
    // Step 1: DB から添付ファイルのメタ情報を取得（blob_path が必要なため）
    // ---------------------------------------------------------------------------
    // Blob Storage からファイルを削除するために blob_path が必要。
    // そのため、先に DB からメタ情報を取得する。
    let attachment = sqlx::query_as::<_, Attachment>(
        r#"SELECT id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at
           FROM helpdesk.attachment WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("添付ファイル".to_string()))?;

    // ---------------------------------------------------------------------------
    // Step 2: Azure Blob Storage からファイルを削除
    // ---------------------------------------------------------------------------
    // `let _ = ...` — 戻り値を明示的に破棄するパターン。
    // Blob 削除が失敗しても、DB からのレコード削除は続行する。
    // これは「ベストエフォート」な削除戦略：
    //   - Blob が既に削除されていた場合のエラーを無視する
    //   - Blob 削除が一時的に失敗しても、DB レコードは確実に削除する
    //   - 孤立した Blob は後でクリーンアップジョブで対応できる
    //
    // もし Blob 削除の失敗をエラーとして扱いたい場合は `let _ =` を外して
    // `.await?;` とすればよい。
    let _ = state.blob_service.delete(&attachment.blob_path).await;

    // ---------------------------------------------------------------------------
    // Step 3: DB から添付ファイルのレコードを削除
    // ---------------------------------------------------------------------------
    // sqlx::query() — 結果を構造体にマッピングしない単純なクエリ実行。
    // SELECT 以外の DML（INSERT/UPDATE/DELETE）で結果行が不要な場合に使う。
    //
    // query_as との違い:
    //   - query_as::<_, T>()  → 結果を T 構造体にマッピングして返す（SELECT 用）
    //   - query_scalar::<_, T>() → 単一のスカラー値を返す（COUNT 等）
    //   - query()             → 結果行は不要、実行するだけ（DELETE/UPDATE 用）
    //
    // .execute(&state.db) — クエリを実行し、影響行数等のメタ情報を返す。
    //   fetch_one/fetch_optional と違い、行データは返さない。
    sqlx::query("DELETE FROM helpdesk.attachment WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;

    // 204 No Content — 削除成功。レスポンスボディは空。
    Ok(StatusCode::NO_CONTENT)
}

// =============================================================================
// summarize — 添付ファイルのAI要約を生成
// =============================================================================
// HTTPメソッド: POST
// パス:         /api/attachments/:id/summarize
//
// 【処理の流れ】
//   1. DB から添付ファイルのメタ情報を取得
//   2. AI サービスの利用可否を確認
//   3. Blob Storage からファイルデータをダウンロード
//   4. AI サービスで要約を生成（2段階パイプライン）
//      - Stage 1: Azure Document Intelligence でテキスト抽出
//      - Stage 2: Azure OpenAI で要約生成
//   5. 要約を DB に保存
//   6. 要約結果を JSON で返す
//
// → 詳しくは docs/backend/services.md「AiSummarizationService — パイプライン全体像」参照
// ---------------------------------------------------------------------------
pub async fn summarize(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Json<AiSummaryResponse>, AppError> {
    // ---------------------------------------------------------------------------
    // Step 1: DB から添付ファイルのメタ情報を取得
    // ---------------------------------------------------------------------------
    let attachment = sqlx::query_as::<_, Attachment>(
        r#"SELECT id, ticket_id, comment_id, file_name, file_size, content_type, blob_path, ai_summary, created_at
           FROM helpdesk.attachment WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("添付ファイル".to_string()))?;

    // ---------------------------------------------------------------------------
    // Step 2: AI サービスの利用可否を確認
    // ---------------------------------------------------------------------------
    // AI サービスは環境変数（Document Intelligence / OpenAI のエンドポイント・キー等）
    // が全て設定されている場合のみ利用可能。
    // 設定されていない場合は 503 Service Unavailable を返す。
    // これにより、AI 機能なしでもアプリの他の機能は正常に動作する
    // （グレースフルデグラデーション）。
    // → 詳しくは docs/backend/services.md「グレースフルデグラデーション」参照
    if !state.ai_service.is_available() {
        return Err(AppError::AiServiceUnavailable);
    }

    // ---------------------------------------------------------------------------
    // Step 3: Blob Storage からファイルデータをダウンロード
    // ---------------------------------------------------------------------------
    let file_data = state.blob_service.download(&attachment.blob_path).await?;

    // ---------------------------------------------------------------------------
    // Step 4: AI サービスで要約を生成
    // ---------------------------------------------------------------------------
    // ai_service.summarize() の内部では:
    //   1. Azure Document Intelligence にファイルを送信してテキスト抽出
    //   2. 抽出テキストを Azure OpenAI に送信して日本語要約を生成
    // という2段階のパイプラインが実行される。
    // → 詳しくは docs/backend/services.md「AiSummarizationService」参照
    let summary = state.ai_service.summarize(file_data).await?;

    // ---------------------------------------------------------------------------
    // Step 5: 要約を DB に保存
    // ---------------------------------------------------------------------------
    // UPDATE で ai_summary カラムを更新する。
    // sqlx::query() は結果行が不要な DML に使用する。
    // &summary — String を参照で渡す。summary は後でレスポンスにも使うため、
    // 所有権を渡さずに参照で渡している。
    sqlx::query("UPDATE helpdesk.attachment SET ai_summary = $2 WHERE id = $1")
        .bind(id)
        .bind(&summary)
        .execute(&state.db)
        .await?;

    // ---------------------------------------------------------------------------
    // Step 6: 要約結果を JSON で返す
    // ---------------------------------------------------------------------------
    // AiSummaryResponse 構造体を直接作成してレスポンスとして返す。
    // Json() で包むことで、自動的に JSON シリアライズ + Content-Type 設定される。
    // id は Uuid（Copy 型）なのでそのまま使える。
    // summary は String の所有権をこの構造体に移動する（ムーブ）。
    // この後 summary を使わないので問題ない。
    Ok(Json(AiSummaryResponse {
        id,
        ai_summary: summary,
    }))
}

// =============================================================================
// extract_file — Multipart リクエストからファイルを抽出するヘルパー関数
// =============================================================================
//
// 【なぜこの関数が必要か】
//   upload_to_ticket と upload_to_comment の両方で同じファイル抽出ロジックが必要なため、
//   共通処理をヘルパー関数として切り出している（DRY原則: Don't Repeat Yourself）。
//
// 【pub ではなく非公開関数にしている理由】
//   pub が付いていないので、このモジュール（ファイル）内でのみ使える。
//   ファイル抽出ロジックはこのハンドラー内部の詳細であり、
//   外部のモジュールから直接呼ぶ必要がないため、公開しない。
//
// 【引数: mut multipart】
//   `mut` を付けている理由: Multipart の next_field() メソッドは &mut self を要求する。
//   これは next_field() が内部の読み取り位置（ストリームカーソル）を変更するため。
//   Rust では変数を変更する（可変にする）場合、明示的に `mut` を宣言する必要がある。
//   → 詳しくは docs/backend/rust-patterns-for-beginners.md「所有権と借用（基本ルール）」参照
//   → 詳しくは docs/backend/axum-patterns-guide.md「Multipart ファイルアップロードの注意点」参照
//
// 【戻り値: Result<(String, String, Vec<u8>), AppError>】
//   成功時はタプル (ファイル名, Content-Type, バイナリデータ) を返す。
//   タプルの各要素:
//     - String:   ファイル名（例: "document.pdf"）
//     - String:   Content-Type（例: "application/pdf"）
//     - Vec<u8>:  ファイルのバイナリデータ
//   全て「所有権を持つ型」を返しているのは、呼び出し元で自由に使えるようにするため。
//   &str や &[u8] を返すと、ライフタイムの問題が発生する。
//   → 詳しくは docs/backend/rust-patterns-for-beginners.md「ライフタイム ('a)」参照
// ---------------------------------------------------------------------------
async fn extract_file(mut multipart: Multipart) -> Result<(String, String, Vec<u8>), AppError> {
    // ---------------------------------------------------------------------------
    // while let Some(field) = ... パターン — イテレータ的なフィールド読み取り
    // ---------------------------------------------------------------------------
    // Multipart のフィールドは「ストリーム」のように順番に読み出す。
    // next_field() を呼ぶたびに次のフィールドが返され、
    // 全てのフィールドを読み終わると None が返る。
    //
    // while let Some(field) = expr {
    //     // field を使った処理
    // }
    // は以下と同じ意味:
    //   loop {
    //       match expr {
    //           Some(field) => { /* 処理 */ },
    //           None => break,  // None になったらループ終了
    //       }
    //   }
    //
    // .map_err(|e| AppError::BadRequest(...))? の流れ:
    //   1. next_field().await が Result を返す
    //   2. .map_err() で Err の場合のエラー型を変換（MultipartError → AppError::BadRequest）
    //   3. ? で Err なら即 return、Ok なら値（Option<Field>）を取り出す
    //   4. while let Some(field) で Option をパターンマッチ
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart エラー: {e}")))?
    {
        // field.name() — フォームフィールドの名前を取得（Option<&str>）。
        // "file" という名前のフィールドを探している。
        // HTMLフォームの <input type="file" name="file"> に対応する。
        if field.name() == Some("file") {
            // field.file_name() — アップロードされたファイルの元の名前。
            // Option<&str> を返す（ファイル名がない場合もある）。
            //
            // .unwrap_or("unknown") — None の場合のデフォルト値。
            //   .unwrap() はパニックの危険があるので本番コードでは使わない。
            //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「unwrap() を使ってはいけない場面」参照
            //
            // .to_string() — &str から String への変換。
            //   file_name() が返す &str は field を借用しているため、
            //   field がドロップ（解放）されると &str も無効になる。
            //   .to_string() でヒープ上に独立した String を作ることで、
            //   field のライフタイムに依存しない値を得る。
            //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「String と &str」参照
            let file_name = field
                .file_name()
                .unwrap_or("unknown")
                .to_string();

            // field.content_type() — ファイルの MIME タイプ。
            // "application/octet-stream" は「バイナリデータ（種類不明）」を意味する汎用的なデフォルト。
            let content_type = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();

            // field.bytes().await — ファイルの全バイトデータを非同期で読み取る。
            //   戻り値は Result<Bytes, MultipartError>。
            //   Bytes は axum が使う効率的なバイト列型。
            //
            // .to_vec() — Bytes を Vec<u8> に変換する。
            //   Bytes 型のままでも使えるが、Vec<u8> の方が汎用的で、
            //   blob_service.upload() が Vec<u8> を受け取るため変換している。
            //   .to_vec() は内部データのコピーを作成する。
            //   → 詳しくは docs/backend/rust-patterns-for-beginners.md「Clone vs Copy」参照
            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("ファイル読み取りエラー: {e}")))?
                .to_vec();

            // `return` で関数を即座に終了し、抽出結果を返す。
            // "file" フィールドが見つかったら、残りのフィールドは読み飛ばす。
            return Ok((file_name, content_type, data));
        }
    }

    // while ループが終了 = 全フィールドを読んでも "file" フィールドが見つからなかった。
    // クライアントがファイルを添付し忘れた場合にここに到達する。
    // 400 Bad Request を返してクライアントにエラー内容を伝える。
    Err(AppError::BadRequest(
        "ファイルが見つかりません。'file' フィールドでアップロードしてください".to_string(),
    ))
}
