# AI指示書作成用メモ: helpdesk-app

## やりたいこと

- チケットを作成して、ステータスや優先度を変えながら対応を進められる
- チケットをカテゴリで分類できる。カテゴリ自体の追加・変更・削除もできる
- チケットにコメントを残して、対応履歴を追える
- チケットやコメントにファイルを添付して、関連資料をまとめて管理できる
- 添付ファイルの内容を AI に要約させて、中身をすぐ把握できる
- ダッシュボードで、今どれくらいチケットが溜まっているかひと目でわかる
- 画面をダークモードに切り替えられる

## やらないこと

- 認証・認可（ログイン機能、ユーザー管理、権限制御）
- メール通知やチャット連携
- 多言語対応（日本語のみ）
- 本番環境へのデプロイ（ローカル完結）

## 技術スタック

バックエンドは Axum + Rust で書く。DB は sqlx、Blob Storage は azure_storage_blobs クレート、AI 連携は Azure SDK for Rust を使う。SDK が安定していなければ reqwest で REST API を直接叩く。
フロントエンドは React + TypeScript で Vite で作る。
データベースは PostgreSQL で、public スキーマは使わず別途スキーマを切る。
ファイルの実体は Azurite (Azure Blob Storage のエミュレータ) に置く。
AI は Azure Document Intelligence + Azure OpenAI を使うけど、オプション扱いにして未設定でも動くようにする。
テストは bash + curl で API を叩く。全部 Docker Compose でローカル完結。

## 前提条件

開発環境は macOS で、Rancher Desktop と Rust ツールチェイン（rustup）をインストールしておく。フロントエンドのビルドには Node.js 22.x も必要。Rust は初回の `cargo build` で Cargo.lock を生成し、フロントエンドは `npm install` で package-lock.json を生成する。

フロントエンドの足場は `npm create vite@latest -- --template react-ts` で事前に作っておくこと。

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

## 参考

このドキュメントの構成は、以下の Spec-First Development に関する記事を参考にしている。

- [How to write a good spec for AI agents - Addy Osmani](https://addyosmani.com/blog/good-spec/)
- [How to Use a Spec-Driven Approach for Coding with AI - JetBrains Junie Blog](https://blog.jetbrains.com/junie/2025/10/how-to-use-a-spec-driven-approach-for-coding-with-ai/)
- [Coding Guidelines for Your AI Agents - JetBrains IntelliJ IDEA Blog](https://blog.jetbrains.com/idea/2025/05/coding-guidelines-for-your-ai-agents/)
- [Best practices for using AI coding Agents - Augment Code](https://www.augmentcode.com/blog/best-practices-for-using-ai-coding-agents)
