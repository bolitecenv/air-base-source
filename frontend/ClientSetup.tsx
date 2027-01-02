import { useEffect, useState } from 'react';
import { RefreshCw, Plus, Unplug } from 'lucide-react';

type Kind = 'reads' | 'dev' | 'preview' | 'project';
type Entry = {
  kind: Kind;
  name: string;
  state: 'absent' | 'registered' | 'conflict';
  definition: Record<string, unknown>;
};
type Settings = { file: string; rows: Entry[] };
export type Manage = (
  op: 'client_list' | 'client_change',
  args: Record<string, string>,
) => Promise<Settings | null>;
const names = {
  reads: '公開設計の読み取り',
  dev: 'AIR DEV MCP',
  preview: '公開前プレビュー',
  project: 'プロジェクト参照',
};
const help = {
  reads: '公開検索・作品情報・専門手順・設計概要・回路図・PCB・BOMの7操作を一括許可します。全プロジェクトで公開回路の調査を優先する指示も追加します。シェル・投稿・更新は対象外です。',
  dev: '本番の部品・SDK検索と設計ガイド。初回はクライアントから OAuth 認証が必要です。',
  preview:
    'この Mac の AIR BASE で公開候補を確認します。ファイル承認や送信はできません。',
  project:
    '選択したプロジェクトの設計・部品表を AI が読み取れます。非公開データの共有範囲にご注意ください。',
};
function action(row: Entry) {
  return row.state === 'registered' ? '解除' : row.kind === 'reads' ? '一括許可' : '登録';
}
export function ClientSetup({
  list,
  current,
  manage,
}: {
  list: { title: string; path: string }[];
  current?: string;
  manage: Manage;
}) {
  const [client, pick] = useState('Codex');
  const [scope, select] = useState(
    list.find((x) => x.path === current)?.path || '',
  );
  const [data, set] = useState<Settings | null>(null);
  const [entry, confirm] = useState<Entry | null>(null);
  const [version, reload] = useState(0);
  const [busy, wait] = useState(false);
  const [message, notify] = useState('');
  const [error, fail] = useState('');
  useEffect(() => {
    let active = true;
    set(null);
    fail('');
    confirm(null);
    manage('client_list', { client, scope })
      .then((v) => {
        if (active) set(v);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [client, scope, version]);
  async function change(row: Entry) {
    const add = row.state === 'absent';
    wait(true);
    notify('');
    fail('');
    try {
      await manage('client_change', {
        client,
        scope,
        kind: row.kind,
        action: add ? 'add' : 'remove',
      });
      notify(
        client +
          ' の ' +
          names[row.kind] +
          ' を' + action(row) + 'しました。' +
          'クライアントを再起動して確認してください。',
      );
      reload((x) => x + 1);
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      confirm(null);
    }
  }
  return (
    <div className="ai-setup">
      <div className="row">
        <label>
          登録先
          <select
            aria-label="登録先"
            disabled={busy}
            value={client}
            onChange={(e) => {
              pick(e.target.value);
              notify('');
            }}
          >
            {['Codex', 'Antigravity', 'Claude Code', 'Cursor', 'VS Code'].map(
              (x) => (
                <option key={x}>{x}</option>
              ),
            )}
          </select>
        </label>
        <button
          disabled={busy}
          onClick={() => {
            reload((x) => x + 1);
            notify('');
          }}
        >
          <RefreshCw />
          再読み込み
        </button>
      </div>
      {data && <p className="ai-file">{data.file}</p>}
      {message && <p role="status">{message}</p>}
      {error && <p role="alert">{error}</p>}
      {data && !entry && (
        <>
          {data.rows.map((row) => (
            <div className="ai-entry" key={row.name}>
              <div>
                <strong>{names[row.kind]}</strong> <code>{row.kind === 'reads' && client === 'Antigravity' ? 'Antigravity CLI' : row.name}</code>
                <p>{help[row.kind]}</p>
              </div>
              {row.state === 'conflict' ? (
                <b>{row.kind === 'reads' ? '既存の権限・指示を保護中' : '別設定あり・保護中'}</b>
              ) : (
                <>
                  <b className={row.state === 'registered' ? 'ready' : ''}>
                    {row.kind === 'reads' ? (row.state === 'registered' ? '許可済み' : '未許可') : row.state === 'registered' ? '登録済み' : '未登録'}
                  </b>
                  <button
                    disabled={busy || (row.kind === 'dev' && data.rows.some(r => r.kind === 'reads' && r.state === 'registered'))}
                    title={row.kind === 'dev' ? '読み取りを許可中の場合は先に許可を解除してください' : undefined}
                    aria-label={
                      names[row.kind] +
                      'を' + action(row)
                    }
                    onClick={() => {
                      confirm(row);
                      notify('');
                    }}
                  >
                    {row.state === 'registered' ? (
                      <>
                        <Unplug />
                        解除
                      </>
                    ) : (
                      <>
                        <Plus />
                        {action(row)}
                      </>
                    )}
                  </button>
                </>
              )}
            </div>
          ))}
          <label>
            参照対象
            <select
              aria-label="参照対象"
              disabled={busy}
              value={scope}
              onChange={(e) => {
                select(e.target.value);
                notify('');
              }}
            >
              <option value="">プロジェクトを選択…</option>
              {list.map((p) => (
                <option key={p.path} value={p.path}>
                  {p.title} · {p.path}
                </option>
              ))}
            </select>
          </label>
          <p>
            ユーザー設定を編集します。登録状態は認証やアプリのインストール状況とは別です。解除してもサーバーの認証は失効しません。
          </p>
        </>
      )}
      {entry && (
        <div className="ai-confirm">
          <h3>
            {client} で {names[entry.kind]} を
            {action(entry)}しますか？
          </h3>
          <p>
            {entry.state === 'absent'
              ? help[entry.kind]
              : entry.kind === 'reads' ? '7操作の許可と公開設計の調査指示を削除します。MCP 接続は維持します。' : 'この接続設定のみ削除します。プロジェクトや他の接続設定は残ります。'}
          </p>
          <pre>
            {JSON.stringify({ [entry.name]: entry.definition }, null, 2)}
          </pre>
          <div className="row">
            <button disabled={busy} onClick={() => confirm(null)}>
              キャンセル
            </button>
            <button
              className="primary"
              disabled={busy}
              onClick={() => change(entry)}
            >
              {action(entry) + 'する'}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
