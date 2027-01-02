import { AgentPanel, type AgentApi } from './AgentPanel';
import { ClientSetup, type Manage } from './ClientSetup';
import { useEffect, useState } from 'react';
import { Copy, RefreshCw, X } from 'lucide-react';

type Product = {
  product: string;
  executable?: string;
  detected?: boolean;
  ready?: boolean;
  transport?: string;
  message?: string;
  tool: string;
};
export type Connection = { command: string; products: Product[] };

export function McpPanel({
  list,
  current,
  close,
  manage,
  agentApi,
  discover,
}: {
  list: { title: string; path: string }[];
  current?: string;
  close: () => void;
  manage: Manage;
  agentApi: AgentApi;
  discover: (probe: boolean) => Promise<Connection>;
}) {
  const [setup, tab] = useState('clients');
  const [scope, select] = useState(
    list.find((x) => x.path === current)?.path ?? list[0]?.path ?? '--catalog',
  );
  const [config, setConfig] = useState<Connection>();
  const [format, setFormat] = useState('Codex');
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function update(probe: boolean) {
    setBusy(true);
    setError('');
    try {
      setConfig(await discover(probe));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void update(false);
  }, []);
  const args = ['--mcp', scope];
  const command = config?.command ?? '';
  const snippet =
    format === 'Codex'
      ? `[mcp_servers.airbase]\ncommand = ${JSON.stringify(command)}\nargs = ${JSON.stringify(args)}\ntool_timeout_sec = 150`
      : JSON.stringify({ mcpServers: { airbase: { command, args } } }, null, 2);
  return (
    <div className="overlay">
      <section
        className="panel connections"
        role="dialog"
        aria-modal="true"
        aria-label="MCP 連携"
      >
        <div className="row">
          <h2 className="grow">MCP 連携</h2>
          <button
            aria-pressed={setup === 'clients'}
            onClick={() => tab('clients')}
          >
            AI への登録
          </button>
          <button
            aria-pressed={setup === 'agents'}
            onClick={() => tab('agents')}
          >
            専門エージェント
          </button>
          <button
            aria-pressed={setup === 'manual'}
            onClick={() => tab('manual')}
          >
            製品連携・手動設定
          </button>
          <button aria-label="閉じる" onClick={close}>
            <X />
          </button>
        </div>
        {setup === 'agents' ? (
          <AgentPanel list={list} current={current} api={agentApi} />
        ) : setup === 'clients' ? (
          <ClientSetup manage={manage} list={list} current={current} />
        ) : (
          <>
            <div className="row">
              <button disabled={busy} onClick={() => update(true)}>
                <RefreshCw />
                {busy ? '確認中…' : '接続を確認'}
              </button>
            </div>
            {error && <p role="alert">{error}</p>}
            {config?.products.map((p) => (
              <div className="product" key={p.product}>
                <strong>{p.product}</strong>
                <span title={p.executable}>
                  {p.message || p.executable || p.tool}
                </span>
                <b className={p.ready ? 'ready' : ''}>
                  {p.transport === 'public_api'
                    ? '公開 API'
                    : p.ready
                      ? 'ツール確認済み'
                      : p.ready === false
                        ? '接続不可'
                        : p.detected
                          ? '検出済み'
                          : p.detected === false
                            ? '未検出'
                            : '未確認'}
                </b>
              </div>
            ))}
            <p>
              接続確認では各製品の MCP
              を起動し、必要なツールの有無を調べます。設計の読み込みは行いません。
            </p>
            <div className="row">
              <label>
                AI が参照できるプロジェクト
                <select
                  value={scope}
                  onChange={(e) => {
                    select(e.target.value);
                    setMessage('');
                  }}
                >
                  {list.map((x) => (
                    <option key={x.path} value={x.path}>
                      {x.title} · {x.path}
                    </option>
                  ))}
                  <option value="--catalog">
                    登録済みすべて（今後の登録を含む）
                  </option>
                </select>
              </label>
              <select
                aria-label="設定形式"
                value={format}
                onChange={(e) => {
                  setFormat(e.target.value);
                  setMessage('');
                }}
              >
                <option>Codex</option>
                <option>JSON</option>
              </select>
            </div>
            {scope === '--catalog' && (
              <p className="notice">
                非公開を含む全登録先が対象です。airbase_projects の project_key
                で操作対象を指定します。
              </p>
            )}
            <textarea
              aria-label="接続設定"
              readOnly
              rows={5}
              value={command ? snippet : ''}
              onFocus={(e) => e.target.select()}
            />
            <div className="row">
              <span className="grow">
                {message ||
                  (format === 'Codex'
                    ? '~/.codex/config.toml に追加し、Codex を再起動してください。'
                    : 'MCP クライアントの設定に追加してください。')}
              </span>
              <button
                className="primary"
                disabled={!command}
                onClick={async () => {
                  try {
                    await navigator.clipboard.writeText(snippet);
                    setMessage('コピーしました');
                  } catch {
                    setMessage('設定欄を選択して ⌘C でコピーしてください。');
                  }
                }}
              >
                <Copy />
                設定をコピー
              </button>
            </div>
          </>
        )}
      </section>
    </div>
  );
}
