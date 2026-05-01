# フロントエンド概要

React / TypeScript で構築された SPA（Single Page Application）です。本ドキュメントはフロントエンドの構成を簡潔にまとめたものです（バックエンドの仕組み理解が主目的のため）。

## 技術スタック

| 技術 | バージョン | 用途 |
|---|---|---|
| React | 19 | UI ライブラリ |
| TypeScript | 5.9 | 型安全な JavaScript |
| Vite | 7.3 | ビルドツール / 開発サーバー |
| react-router-dom | 7 | クライアントサイドルーティング |

## ページ構成

| パス | ページ | 内容 |
|---|---|---|
| `/` | DashboardPage | チケット統計（ステータス別・優先度別・カテゴリ別） |
| `/tickets` | TicketListPage | チケット一覧（フィルタ・ページネーション） |
| `/tickets/:id` | TicketDetailPage | チケット詳細（コメント・添付ファイル・AI 要約） |
| `/categories` | CategoryPage | カテゴリ管理（CRUD） |

## ディレクトリ構成

```
frontend/src/
├── App.tsx            # ルーティング定義
├── main.tsx           # エントリポイント
├── api/client.ts      # API クライアント（fetch ベース）
├── types/index.ts     # 型定義（バックエンドのモデルと対応）
├── components/
│   ├── layout/        # Header, Layout
│   └── ui/            # Button, Badge, Modal, FileUpload, ThemeToggle
├── pages/             # 各ページコンポーネント + CSS
├── hooks/useTheme.ts  # ダークモード切替フック
└── styles/            # CSS 変数、グローバルスタイル
```

## テーマシステム

CSS Custom Properties によるダークモード対応です。`useTheme` フックで `localStorage` にテーマ設定を永続化しています。`ThemeToggle` コンポーネントでライト/ダーク切替が可能です。
