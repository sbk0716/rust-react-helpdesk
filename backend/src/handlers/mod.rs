// =============================================================================
// handlers/mod.rs — ハンドラモジュールのルート
// =============================================================================
//
// ハンドラは HTTP リクエストを受け取り、ビジネスロジックを実行して
// レスポンスを返す関数群です。Axum では「非同期関数」がハンドラになります。
//
// 各モジュールの担当:
//   - health.rs:      ヘルスチェック（GET /api/health）
//   - tickets.rs:     チケット CRUD + 一覧検索
//   - categories.rs:  カテゴリ CRUD
//   - comments.rs:    コメント一覧・作成・削除
//   - attachments.rs: 添付ファイルアップロード・ダウンロード・削除・AI要約
//   - dashboard.rs:   ダッシュボード統計
//
// ハンドラの共通パターン:
//   1. State(state): State<SharedState> で共有状態（DB プール等）を取得
//   2. Path(id): Path<Uuid> や Json(body): Json<T> で引数を抽出
//   3. sqlx でDBクエリを実行
//   4. Result<成功型, AppError> を返す（? 演算子でエラーを自動変換）
//
// → 詳しくは docs/backend/routing-and-handlers.md 参照
// → 詳しくは docs/backend/axum-patterns-guide.md「Extractor の引数順序ルール」参照
// =============================================================================

pub mod attachments;
pub mod categories;
pub mod comments;
pub mod dashboard;
pub mod health;
pub mod tickets;
