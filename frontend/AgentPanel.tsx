import { useState, useEffect } from 'react';
import { ShieldCheck, RotateCw } from 'lucide-react';
import './agents.css';
type Entry = {
  agent: {
    id: string;
    title: { ja: string };
    version: string;
    description: { ja: string };
    workflow: string[];
  };
  state: 'absent' | 'active' | 'update' | 'conflict';
  file: string;
  fingerprint: string;
  preview: string;
};
type Release = { revision: number; rows: Entry[] };
export type AgentApi = (
  op: string,
  args: Record<string, string>,
) => Promise<Release>;
export function AgentPanel({
  api,
  list,
  current,
}: {
  api: AgentApi;
  list: { path: string; title: string }[];
  current?: string;
}) {
  const [client, setClient] = useState('Codex'),
    [mode, setMode] = useState('rules');
  const [scope, setScope] = useState(
    list.find((l) => l.path === current)?.path || list[0]?.path || '',
  );
  const [release, set] = useState<Release>(),
    [busy, wait] = useState(false),
    [msg, say] = useState(''),
    [error, fail] = useState('');
  const [review, select] = useState<{ entry: Entry; action: string }>();
  const project = client === 'Cursor' || client === 'VS Code';
  const args = { client, mode, scope };
  useEffect(() => {
    let active = true;
    set(undefined);
    select(undefined);
    say('');
    fail('');
    if (project && !scope) {
      fail('登録済みプロジェクトが必要です。');
      return;
    }
    wait(true);
    api('agent_list', args)
      .then((x) => {
        if (active) set(x);
      })
      .catch((e) => {
        if (active) fail(String(e));
      })
      .finally(() => {
        if (active) wait(false);
      });
    return () => {
      active = false;
    };
  }, [client, mode, scope]);
  async function run(change: boolean) {
    wait(true);
    fail('');
    say('');
    try {
      const entry = review?.entry;
      const result =
        change && entry && review
          ? await api('agent_change', {
              ...args,
              id: entry.agent.id,
              action: review.action,
              fingerprint: entry.fingerprint,
              revision: String(release?.revision),
            })
          : await api('agent_refresh', args);
      set(result);
      select(undefined);
      say(
        change
          ? '設定を保存しました。クライアントで新しい会話を開始してください。'
          : result.revision === release?.revision
            ? '署名を確認しました。最新版です。'
            : '新しい定義を取得しました。変更内容を確認して適用してください。',
      );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <div className="agent-panel">
      <div className="agent-select">
        <label>
          登録先
          <select
            disabled={busy}
            value={client}
            onChange={(e) => setClient(e.target.value)}
          >
            {['Codex', 'Antigravity', 'Claude Code', 'Cursor', 'VS Code'].map(
              (x) => (
                <option key={x}>{x}</option>
              ),
            )}
          </select>
        </label>
        <label>
          使い方
          <select
            value={mode}
            disabled={busy}
            onChange={(e) => setMode(e.target.value)}
          >
            <option value="rules">会話で自動参照</option>
            <option value="profile">個別のエージェント定義</option>
          </select>
        </label>
        <button
          disabled={busy || !!review || (project && !scope)}
          onClick={() => run(false)}
        >
          <RotateCw size={15} /> 更新を確認
        </button>
      </div>
      {project && (
        <label>
          対象プロジェクト
          <select
            value={scope}
            disabled={busy}
            onChange={(e) => setScope(e.target.value)}
          >
            {list.map((x) => (
              <option key={x.path} value={x.path}>
                {x.title}
              </option>
            ))}
          </select>
        </label>
      )}
      <p>
        {mode === 'rules'
          ? '設計の相談時に AIR DEV MCP の専門手順を参照するよう、指示を追加します。'
          : '個別に選択できる定義を追加します。利用可否は各クライアントの対応状況によります。'}
        {project
          ? 'プロジェクト内に保存します。Git の共有範囲にご注意ください。'
          : 'すべてのプロジェクトに適用されます。'}
        <br />
        AIR DEV MCP の接続が必要です。実行・公開の権限は追加しません。
      </p>
      {error && <p role="alert">{error}</p>}
      {msg && <p role="status">{msg}</p>}
      {release && (
        <small>
          <ShieldCheck size={16} /> 署名確認済み　リリース {release.revision}
        </small>
      )}
      {review ? (
        <div>
          <h3>
            {review.entry.agent.title.ja} を
            {review.action === 'remove'
              ? '解除'
              : review.action === 'update'
                ? '更新'
                : '登録'}
          </h3>
          <code>{review.entry.file}</code>
          <p>
            {review.action === 'remove'
              ? 'AIR BASE が管理するこの定義のみを削除します。'
              : '追加する指示'}
          </p>
          <pre>{review.entry.preview}</pre>
          <div className="row">
            <button disabled={busy} onClick={() => select(undefined)}>
              戻る
            </button>
            <button disabled={busy} onClick={() => run(true)}>
              {review.action === 'remove'
                ? '解除する'
                : review.action === 'update'
                  ? '更新する'
                  : '登録する'}
            </button>
          </div>
        </div>
      ) : (
        release?.rows.map((entry) => (
          <div className="agent-row" key={entry.agent.id}>
            <div>
              <strong>{entry.agent.title.ja}</strong>{' '}
              <span>v{entry.agent.version}</span>
              <p>{entry.agent.description.ja}</p>
            </div>
            {entry.state === 'conflict' ? (
              <b>既存ファイルを保護中</b>
            ) : (
              <>
                {entry.state === 'active' && <b className="ready">登録済み</b>}
                {entry.state === 'update' && (
                  <button
                    disabled={busy}
                    onClick={() => select({ entry, action: 'update' })}
                  >
                    更新
                  </button>
                )}
                <button
                  disabled={busy}
                  aria-label={
                    entry.agent.title.ja +
                    (entry.state === 'absent' ? 'を登録' : 'を解除')
                  }
                  onClick={() =>
                    select({
                      entry,
                      action: entry.state === 'absent' ? 'add' : 'remove',
                    })
                  }
                >
                  {entry.state === 'absent' ? '登録' : '解除'}
                </button>
              </>
            )}
          </div>
        ))
      )}
    </div>
  );
}
