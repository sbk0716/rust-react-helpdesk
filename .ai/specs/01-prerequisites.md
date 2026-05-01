# 前提条件・環境セットアップ

## 必要なソフトウェア

| ソフトウェア | バージョン | 用途 |
|-------------|-----------|------|
| macOS | — | 開発環境 |
| Rancher Desktop | 最新 | Docker ランタイム |
| Rust ツールチェイン (rustup) | stable | バックエンド開発 |
| Node.js | 22.x | フロントエンドビルド |

Rust は初回の `cargo build` で `Cargo.lock` を生成し、フロントエンドは `npm install` で `package-lock.json` を生成する。

フロントエンドの足場は `npm create vite@latest -- --template react-ts` で事前に作っておくこと。

## CA 証明書の設定

Netskope 等の企業プロキシ環境では CA 証明書の対応が必要になる。プロジェクトルートに `.certs/nscacert.pem` を配置して、ホスト・Docker の両方で証明書を認識させる。

```bash
# ホスト側（フロントエンド用）
export NODE_EXTRA_CA_CERTS=/path/to/project/.certs/nscacert.pem
# ホスト側（Rust / reqwest 用）
export SSL_CERT_FILE=/path/to/project/.certs/nscacert.pem
```

```dockerfile
# Dockerfile (バックエンド)
COPY .certs/nscacert.pem /etc/ssl/certs/nscacert.pem
ENV SSL_CERT_FILE=/etc/ssl/certs/nscacert.pem
```

```dockerfile
# Dockerfile (フロントエンド)
COPY .certs/nscacert.pem /etc/ssl/certs/nscacert.pem
ENV NODE_EXTRA_CA_CERTS=/etc/ssl/certs/nscacert.pem
```

```yaml
# compose.yaml (バックエンド)
volumes:
  - ./.certs/nscacert.pem:/etc/ssl/certs/nscacert.pem:ro
environment:
  - SSL_CERT_FILE=/etc/ssl/certs/nscacert.pem
```

```yaml
# compose.yaml (フロントエンド)
volumes:
  - ./.certs/nscacert.pem:/etc/ssl/certs/nscacert.pem:ro
environment:
  - NODE_EXTRA_CA_CERTS=/etc/ssl/certs/nscacert.pem
```

## プロジェクトディレクトリ構成

```
helpdesk-app/
├── .ai-prep/                    # AI 指示書作成用メモ（参照用）
├── .certs/
│   └── nscacert.pem             # CA 証明書
├── .instructions/               # AI 指示書（本ドキュメント群）
├── backend/
│   ├── Cargo.toml
│   ├── Cargo.lock               # cargo build で自動生成
│   ├── migrations/              # sqlx マイグレーション
│   │   ├── 20260211000001_create_schema.sql
│   │   ├── 20260211000002_create_enums.sql
│   │   ├── 20260211000003_create_category.sql
│   │   ├── 20260211000004_create_ticket.sql
│   │   ├── 20260211000005_create_comment.sql
│   │   └── 20260211000006_create_attachment.sql
│   └── src/
│       ├── main.rs              # エントリーポイント
│       ├── lib.rs               # クレートルート
│       ├── config.rs            # 環境変数読み込み
│       ├── error.rs             # カスタムエラー型
│       ├── db.rs                # DB 接続プール初期化
│       ├── routes/
│       │   ├── mod.rs
│       │   ├── health.rs
│       │   ├── tickets.rs
│       │   ├── categories.rs
│       │   ├── comments.rs
│       │   ├── attachments.rs
│       │   └── dashboard.rs
│       ├── models/
│       │   ├── mod.rs
│       │   ├── ticket.rs
│       │   ├── category.rs
│       │   ├── comment.rs
│       │   └── attachment.rs
│       ├── handlers/
│       │   ├── mod.rs
│       │   ├── tickets.rs
│       │   ├── categories.rs
│       │   ├── comments.rs
│       │   ├── attachments.rs
│       │   └── dashboard.rs
│       └── services/
│           ├── mod.rs
│           ├── blob_storage.rs  # Azurite Blob 操作
│           └── ai_summarization.rs  # AI 要約
├── frontend/                    # Vite + React + TypeScript
│   ├── index.html
│   ├── package.json
│   ├── package-lock.json        # npm install で自動生成
│   ├── vite.config.ts
│   ├── tsconfig.json
│   ├── tsconfig.app.json
│   ├── tsconfig.node.json
│   ├── eslint.config.js
│   └── src/
│       ├── main.tsx
│       ├── App.tsx
│       ├── api/
│       │   └── client.ts        # API クライアント
│       ├── components/
│       │   ├── layout/
│       │   │   ├── Header.tsx
│       │   │   └── Layout.tsx
│       │   ├── ui/
│       │   │   ├── Button.tsx
│       │   │   ├── Modal.tsx
│       │   │   ├── Badge.tsx
│       │   │   ├── FileUpload.tsx
│       │   │   └── ThemeToggle.tsx
│       │   ├── tickets/
│       │   │   ├── TicketList.tsx
│       │   │   ├── TicketDetail.tsx
│       │   │   ├── TicketForm.tsx
│       │   │   └── TicketStatusBadge.tsx
│       │   ├── categories/
│       │   │   ├── CategoryList.tsx
│       │   │   └── CategoryForm.tsx
│       │   ├── comments/
│       │   │   ├── CommentList.tsx
│       │   │   └── CommentForm.tsx
│       │   ├── attachments/
│       │   │   ├── AttachmentList.tsx
│       │   │   └── AiSummary.tsx
│       │   └── dashboard/
│       │       ├── StatCard.tsx
│       │       └── Dashboard.tsx
│       ├── hooks/
│       │   ├── useTickets.ts
│       │   ├── useCategories.ts
│       │   └── useTheme.ts
│       ├── pages/
│       │   ├── DashboardPage.tsx
│       │   ├── TicketListPage.tsx
│       │   ├── TicketDetailPage.tsx
│       │   └── CategoryPage.tsx
│       ├── types/
│       │   └── index.ts
│       └── styles/
│           ├── global.css
│           └── variables.css
├── tests/                       # bash + curl テスト
│   ├── run_all.sh
│   ├── test_categories.sh
│   ├── test_tickets.sh
│   ├── test_comments.sh
│   ├── test_attachments.sh
│   └── test_dashboard.sh
├── compose.yaml
├── Dockerfile.backend
└── Dockerfile.frontend
```

## 初期セットアップ手順

```bash
# 1. CA 証明書の配置（企業プロキシ環境の場合）
mkdir -p .certs
cp /path/to/nscacert.pem .certs/nscacert.pem

# 2. バックエンド（Cargo.lock 生成）
cd backend
cargo build
cd ..

# 3. フロントエンド（既に足場作成済み、依存インストール済み）
cd frontend
npm install  # package-lock.json 生成（未実行の場合）
cd ..

# 4. Docker Compose で全サービス起動
docker compose up --build
```
