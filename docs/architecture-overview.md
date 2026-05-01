# アーキテクチャ概要

社内 IT ヘルプデスク向けのチケット管理アプリケーションです。チケットの作成・管理、コメント、ファイル添付、AI によるドキュメント要約機能を提供します。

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

## 外部 Azure サービス（オプション）

AI によるドキュメント要約機能は、2 つの Azure サービスを利用します。これらは**オプション**であり、環境変数が未設定の場合はアプリケーション全体は正常に動作し、要約リクエストのみ 503 を返します。

| サービス | 用途 |
|---|---|
| **Azure Document Intelligence** | 添付ファイル（PDF 等）からテキストを抽出 |
| **Azure OpenAI** | 抽出テキストを日本語で要約 |

詳細は [サービス層](./backend/services.md) を参照してください。

## 主要な設計判断

| 判断 | 理由 |
|---|---|
| 認証・認可なし | 学習用サンプルアプリのためスコープ外 |
| `helpdesk` スキーマ（`public` ではない） | 他アプリとの共存を想定したスキーマ分離 |
| AI 機能はオプション | 外部サービス依存を避け、ローカル開発を容易にする |
| Cascading Delete | チケット削除時にコメント・添付ファイルも連動して削除 |
| Azurite を使用 | Azure アカウント不要でローカル開発可能 |
| PostgreSQL Enum | ステータス・優先度の値を DB レベルで制約 |

## 技術スタック

| レイヤー | 技術 |
|---|---|
| バックエンド | Rust 1.93 / Axum 0.8 / sqlx 0.8 / tokio |
| フロントエンド | React 19 / TypeScript 5.9 / Vite 7.3 |
| データベース | PostgreSQL 16 |
| ファイルストレージ | Azure Blob Storage（ローカルは Azurite） |
| リバースプロキシ | nginx |
| コンテナ | Docker Compose |

## 次に読むドキュメント

- [データモデル](./data-model.md) — DB のテーブル設計とリレーション
- [バックエンド](./backend/README.md) — Rust バックエンドのモジュール構成
- [インフラストラクチャ](./infrastructure.md) — Docker / nginx の構成詳細
