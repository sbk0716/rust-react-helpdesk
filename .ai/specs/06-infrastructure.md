# インフラ構成（Docker Compose）

## compose.yaml

```yaml
services:
  db:
    image: postgres:16-alpine
    ports:
      - "5432:5432"
    environment:
      POSTGRES_USER: helpdesk
      POSTGRES_PASSWORD: helpdesk
      POSTGRES_DB: helpdesk
    volumes:
      - db-data:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U helpdesk -d helpdesk"]
      interval: 5s
      timeout: 5s
      retries: 5

  azurite:
    image: mcr.microsoft.com/azure-storage/azurite
    ports:
      - "10000:10000"
    volumes:
      - azurite-data:/data
    command: azurite-blob --blobHost 0.0.0.0 --blobPort 10000

  backend:
    build:
      context: .
      dockerfile: Dockerfile.backend
    ports:
      - "8080:8080"
    environment:
      DATABASE_URL: postgres://helpdesk:helpdesk@db:5432/helpdesk?options=-c search_path%3Dhelpdesk
      SERVER_HOST: 0.0.0.0
      SERVER_PORT: "8080"
      AZURE_STORAGE_CONNECTION_STRING: "DefaultEndpointsProtocol=http;AccountName=devstoreaccount1;AccountKey=Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==;BlobEndpoint=http://azurite:10000/devstoreaccount1;"
      AZURE_STORAGE_CONTAINER_NAME: attachments
      SSL_CERT_FILE: /etc/ssl/certs/nscacert.pem
      # AI 関連（オプション — 必要に応じてコメントアウトを外す）
      # AZURE_DOCUMENT_INTELLIGENCE_ENDPOINT: https://xxx.cognitiveservices.azure.com
      # AZURE_DOCUMENT_INTELLIGENCE_KEY: xxx
      # AZURE_OPENAI_ENDPOINT: https://xxx.openai.azure.com
      # AZURE_OPENAI_API_KEY: xxx
      # AZURE_OPENAI_DEPLOYMENT_NAME: gpt-4o
    volumes:
      - ./.certs/nscacert.pem:/etc/ssl/certs/nscacert.pem:ro
    depends_on:
      db:
        condition: service_healthy
      azurite:
        condition: service_started

  frontend:
    build:
      context: .
      dockerfile: Dockerfile.frontend
    ports:
      - "3000:80"
    environment:
      NODE_EXTRA_CA_CERTS: /etc/ssl/certs/nscacert.pem
    volumes:
      - ./.certs/nscacert.pem:/etc/ssl/certs/nscacert.pem:ro
    depends_on:
      - backend

volumes:
  db-data:
  azurite-data:
```

## Dockerfile.backend

マルチステージビルドで最終イメージを軽量化する。

```dockerfile
# ---- ビルドステージ ----
FROM rust:1.84-slim AS builder

RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# 依存関係のキャッシュ（ソースより先に Cargo.toml / Cargo.lock をコピー）
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# ソースコードをコピーしてビルド
COPY backend/src ./src
COPY backend/migrations ./migrations
RUN touch src/main.rs && cargo build --release

# ---- 実行ステージ ----
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/helpdesk-backend .
COPY --from=builder /app/migrations ./migrations

# CA 証明書
COPY .certs/nscacert.pem /etc/ssl/certs/nscacert.pem
ENV SSL_CERT_FILE=/etc/ssl/certs/nscacert.pem

EXPOSE 8080

CMD ["./helpdesk-backend"]
```

> **注意**: `rust:1.84-slim` は実装時点の最新安定版に合わせて調整すること。

## Dockerfile.frontend

マルチステージビルドで、Node.js でビルドし、nginx で静的ファイルを配信する。

```dockerfile
# ---- ビルドステージ ----
FROM node:22-alpine AS builder

WORKDIR /app

# CA 証明書（npm install 時に必要）
COPY .certs/nscacert.pem /etc/ssl/certs/nscacert.pem
ENV NODE_EXTRA_CA_CERTS=/etc/ssl/certs/nscacert.pem

# 依存関係のキャッシュ
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci

# ソースコードをコピーしてビルド
COPY frontend/ .
RUN npm run build

# ---- 実行ステージ ----
FROM nginx:alpine

# ビルド成果物をコピー
COPY --from=builder /app/dist /usr/share/nginx/html

# nginx 設定
COPY nginx.conf /etc/nginx/conf.d/default.conf

# CA 証明書
COPY .certs/nscacert.pem /etc/ssl/certs/nscacert.pem
ENV NODE_EXTRA_CA_CERTS=/etc/ssl/certs/nscacert.pem

EXPOSE 80
```

## nginx.conf

SPA のルーティングとバックエンド API へのリバースプロキシを設定する。

```nginx
server {
    listen 80;
    server_name localhost;

    root /usr/share/nginx/html;
    index index.html;

    # SPA ルーティング: 存在しないパスは index.html にフォールバック
    location / {
        try_files $uri $uri/ /index.html;
    }

    # API リバースプロキシ
    location /api/ {
        proxy_pass http://backend:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;

        # ファイルアップロード用にボディサイズ上限を設定
        client_max_body_size 50m;
    }
}
```

`nginx.conf` はプロジェクトルートに配置する。

## 環境変数一覧

| 変数名 | サービス | 必須 | デフォルト | 説明 |
|--------|---------|------|-----------|------|
| `POSTGRES_USER` | db | Yes | — | PostgreSQL ユーザー名 |
| `POSTGRES_PASSWORD` | db | Yes | — | PostgreSQL パスワード |
| `POSTGRES_DB` | db | Yes | — | PostgreSQL データベース名 |
| `DATABASE_URL` | backend | Yes | — | PostgreSQL 接続文字列 |
| `SERVER_HOST` | backend | No | `0.0.0.0` | バインドホスト |
| `SERVER_PORT` | backend | No | `8080` | バインドポート |
| `AZURE_STORAGE_CONNECTION_STRING` | backend | Yes | — | Azurite 接続文字列 |
| `AZURE_STORAGE_CONTAINER_NAME` | backend | No | `attachments` | Blob コンテナ名 |
| `SSL_CERT_FILE` | backend | No | — | CA 証明書パス |
| `NODE_EXTRA_CA_CERTS` | frontend | No | — | CA 証明書パス |
| `AZURE_DOCUMENT_INTELLIGENCE_ENDPOINT` | backend | No | — | Document Intelligence エンドポイント |
| `AZURE_DOCUMENT_INTELLIGENCE_KEY` | backend | No | — | Document Intelligence キー |
| `AZURE_OPENAI_ENDPOINT` | backend | No | — | Azure OpenAI エンドポイント |
| `AZURE_OPENAI_API_KEY` | backend | No | — | Azure OpenAI キー |
| `AZURE_OPENAI_DEPLOYMENT_NAME` | backend | No | — | Azure OpenAI デプロイメント名 |

## 起動・停止

```bash
# 全サービス起動（初回はビルドも実行）
docker compose up --build

# バックグラウンドで起動
docker compose up --build -d

# 停止
docker compose down

# ボリュームも含めて完全削除
docker compose down -v
```

## 起動順序

1. `db` (PostgreSQL) が起動し、ヘルスチェック通過
2. `azurite` が起動
3. `backend` が起動 → DB マイグレーション実行 → Blob コンテナ作成確認
4. `frontend` (nginx) が起動

## アクセス URL

| サービス | URL | 説明 |
|---------|-----|------|
| フロントエンド | http://localhost:3000 | メイン UI |
| バックエンド API | http://localhost:8080/api | REST API（直接アクセスも可） |
| PostgreSQL | localhost:5432 | DB 接続（ユーザー: helpdesk / パスワード: helpdesk） |
| Azurite Blob | http://localhost:10000 | Blob Storage エミュレータ |
