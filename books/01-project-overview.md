# アプリの全体像を理解したい

**目的**: 題材となるヘルプデスクアプリケーションのシステム構成・技術スタック・モジュール構造を把握する

---

## サンプルコード

本書のサンプルコードは GitHub で公開しています。

https://github.com/sbk0716/rust-react-helpdesk


## システム構成

アプリケーションは 4 つの Docker サービスで構成されています。フロントエンド（nginx）がブラウザからのリクエストを受け、静的ファイルの配信と API リクエストのプロキシを担当します。

```mermaid
graph LR
    subgraph Browser
        B[ブラウザ]
    end
    subgraph Docker Compose
        subgraph Frontend
            NG[nginx :80]
        end
        subgraph Backend
            AX[Axum :8080]
        end
        subgraph Data
            PG[PostgreSQL :5432]
            AZ[Azurite :10000]
        end
    end
    B -->|"HTTP"| NG
    NG -->|"静的ファイル配信"| NG
    NG -->|"/api/* をプロキシ"| AX
    AX -->|"SQL クエリ"| PG
    AX -->|"Blob 操作"| AZ
```

各 Docker サービスの役割は以下の通りです。

| サービス | 技術 | 役割 |
|---|---|---|
| **frontend** | nginx + React SPA | 静的ファイル配信、API リバースプロキシ |
| **backend** | Rust / Axum | REST API、ビジネスロジック |
| **db** | PostgreSQL 16 | データ永続化（チケット、カテゴリ、コメント、添付メタデータ） |
| **azurite** | Azurite（Azure Blob エミュレータ） | 添付ファイルのバイナリ保存 |

## リクエストフロー

チケット一覧取得を例に、リクエストがシステム内をどのように流れるかを示します。

```mermaid
sequenceDiagram
    autonumber
    participant B as ブラウザ
    participant NG as nginx
    participant AX as Axum
    participant PG as PostgreSQL

    B->>NG: GET /api/tickets?status=open
    NG->>AX: プロキシ転送
    AX->>AX: State・Query Extractor で引数を抽出
    AX->>PG: SELECT（フィルタ・ページネーション付き）
    PG-->>AX: 結果行
    AX-->>NG: JSON レスポンス
    NG-->>B: JSON レスポンス
```

## バックエンドのディレクトリ構成

```
backend/
├── Cargo.toml              # 依存クレートの定義
├── migrations/             # sqlx マイグレーション（6 ファイル）
└── src/
    ├── main.rs             # エントリポイント（起動シーケンス → 第 2 章）
    ├── lib.rs              # AppState 定義、モジュールのエクスポート
    ├── config.rs           # 環境変数からの設定読み込み
    ├── db.rs               # PgPool 作成
    ├── error.rs            # AppError 定義（→ 第 6 章）
    ├── handlers/           # HTTP リクエストハンドラー（→ 第 4 章）
    │   ├── health.rs       #   ヘルスチェック
    │   ├── tickets.rs      #   チケット CRUD + 一覧検索
    │   ├── categories.rs   #   カテゴリ CRUD
    │   ├── comments.rs     #   コメント一覧・作成・削除
    │   ├── attachments.rs  #   添付ファイルアップロード・ダウンロード・AI要約
    │   └── dashboard.rs    #   ダッシュボード統計
    ├── routes/             # Axum ルーティング定義（→ 第 3 章）
    ├── models/             # データモデル（→ 第 7 章）
    └── services/           # 外部サービス連携（→ 第 8 章）
        ├── blob_storage.rs #   Azure Blob Storage 操作
        └── ai_summarization.rs  # AI 要約
```

## モジュール依存関係

`main.rs` が全体を組み立て、`handlers` がリクエスト処理の中心です。

```mermaid
graph TD
    subgraph main.rs
        MAIN[main]
    end
    subgraph lib.rs
        LIB[AppState / SharedState]
    end
    MAIN -->|"初期化"| LIB
    LIB -->|"保持"| CONFIG[config]
    LIB -->|"保持"| DB[db]
    LIB -->|"保持"| SERVICES[services]
    MAIN -->|"組み立て"| ROUTES[routes]
    ROUTES -->|"呼び出し"| HANDLERS[handlers]
    HANDLERS -->|"使用"| MODELS[models]
    HANDLERS -->|"使用"| SERVICES
    HANDLERS -->|"返却"| ERR[error]
```

## 主要な依存クレート

バックエンドで使用している主要クレートとバージョンの一覧です。

| クレート | バージョン | 用途 |
|---|---|---|
| `axum` | 0.8 | Web フレームワーク（ルーティング、Extractor、ミドルウェア） |
| `tokio` | 1 | 非同期ランタイム |
| `sqlx` | 0.8 | PostgreSQL ドライバ（コネクションプール、マイグレーション） |
| `serde` / `serde_json` | 1 | JSON シリアライズ/デシリアライズ |
| `tower-http` | 0.6 | CORS、HTTP トレーシングミドルウェア |
| `reqwest` | 0.12 | HTTP クライアント（Azure AI サービス呼び出し）。※ 0.13 がリリース済みだが、本書執筆時点では 0.12 を使用 |
| `thiserror` | 2 | エラー型の derive マクロ |
| `uuid` | 1 | UUID v4 生成 |
| `chrono` | 0.4 | 日時型（`DateTime<Utc>`） |
| `tracing` | 0.1 | 構造化ログ |
| `dotenvy` | 0.15 | `.env` ファイル読み込み |

## AppState — アプリケーション全体の共有状態

全ハンドラーから共有されるアプリケーション状態です。`lib.rs` で定義されています。

`AppState` は DB コネクションプール、Blob Storage サービス、AI サービス、設定情報を保持します。本プロジェクトでは `Arc` で全体を包んでスレッド間で安全に共有しています（`pub type SharedState = Arc<AppState>`）。

各ハンドラーは Axum の `State` Extractor（エクストラクタ）経由でこの共有状態を受け取ります。

> Axum 0.8 公式ドキュメントでは、フィールドごとに `Arc` で包み `AppState` に `#[derive(Clone)]` を付けるパターンも紹介されています。両パターンの比較は第 5 章で解説しています。

## 主要な設計判断

本プロジェクトで採用した設計上の判断とその理由です。

| 判断 | 理由 |
|---|---|
| 認証・認可なし | 学習用サンプルアプリのためスコープ外 |
| `helpdesk` スキーマ（`public` ではない） | 他アプリとの共存を想定したスキーマ分離 |
| AI 機能はオプション | 外部サービス依存を避け、ローカル開発を容易にする |
| Cascading Delete | チケット削除時にコメント・添付ファイルも連動して削除 |
| Azurite を使用 | Azure アカウント不要でローカル開発可能 |
| PostgreSQL Enum | ステータス・優先度の値を DB レベルで制約 |

## 外部 Azure サービス（オプション）

AI によるドキュメント要約機能は、2 つの Azure サービスを利用します。これらは**オプション**であり、環境変数が未設定の場合はアプリケーション全体は正常に動作し、要約リクエストのみ 503 を返します。

| サービス | 用途 |
|---|---|
| **Azure Document Intelligence** | 添付ファイル（PDF 等）からテキストを抽出 |
| **Azure OpenAI** | 抽出テキストを日本語で要約 |

> 詳細は第 8 章「外部サービスと連携したい」で解説します。

---

## Evidence（参考公式ドキュメント）

> **Axum** — "axum is a web application framework that focuses on ergonomics and modularity."
> https://docs.rs/axum/latest/axum/

> **sqlx** — "SQLx is an async, pure Rust SQL crate featuring compile-time checked queries without a DSL."
> https://docs.rs/sqlx/latest/sqlx/

> **tokio** — "A runtime for writing reliable, asynchronous, and slim applications with the Rust programming language."
> https://docs.rs/tokio/latest/tokio/

> **tower-http** — "tower-http is a collection of HTTP specific Tower middleware, services, and utilities."
> https://docs.rs/tower-http/latest/tower_http/

> **serde** — "Serde is a framework for serializing and deserializing Rust data structures efficiently and generically."
> https://serde.rs/

> **thiserror** — "This library provides a convenient derive macro for the standard library's std::error::Error trait."
> https://docs.rs/thiserror/latest/thiserror/
