# Helpdesk App

社内 IT ヘルプデスク向けのチケット管理アプリケーションです。チケットの作成・管理、コメント、ファイル添付、AI によるドキュメント要約機能を提供します。

## 技術スタック

| レイヤー | 技術 |
|---|---|
| バックエンド | Rust 1.93 / Axum 0.8 / sqlx 0.8 |
| フロントエンド | React 19 / TypeScript 5.9 / Vite 7.3 |
| データベース | PostgreSQL 16 |
| ファイルストレージ | Azure Blob Storage（ローカルは Azurite エミュレータ） |
| インフラ | Docker Compose / nginx |

## クイックスタート

```bash
# 1. 環境変数ファイルを準備
cp .env.example .env

# 2. ビルド＆起動
docker compose up --build
```

## アクセス URL

| サービス | URL |
|---|---|
| フロントエンド | http://localhost:3000 |
| バックエンド API | http://localhost:8080/api |
| ヘルスチェック | http://localhost:8080/api/health |

## テスト実行

```bash
bash tests/run_all.sh
```

## ドキュメント

詳細なドキュメントは [docs/](./docs/README.md) にあります。

| ドキュメント | 内容 |
|---|---|
| [アーキテクチャ概要](./docs/architecture-overview.md) | システム全体構成、設計判断 |
| [データモデル](./docs/data-model.md) | ER 図、テーブル定義 |
| [バックエンド](./docs/backend/README.md) | Rust バックエンドの実装解説 |
| [API リファレンス](./docs/api-reference.md) | REST API 仕様 |
| [インフラストラクチャ](./docs/infrastructure.md) | Docker / nginx 構成 |
| [テスト](./docs/testing.md) | テストフレームワーク |

特にバックエンドの仕組みにフォーカスしており、Rust 初心者向けのパターン解説も含まれています。
