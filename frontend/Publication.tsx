import PublishGit from './PublishGit';
import type { Part } from '@air/sdk';
import { useEffect, useState } from 'react';
import {
  boardData,
  resolve,
  manifest,
  validateView,
  digest,
  type Board,
  type Pin,
} from '@air/sdk/publication';
import {
  ArrowUpRight,
  Download,
  RefreshCw,
  LockKeyhole,
  Check,
} from 'lucide-react';
import './publication.css';
type Invoke = <T>(op: string, args?: Record<string, unknown>) => Promise<T>;
type Source = { id: string; name: string };
type Snapshot = {
  board: { parts: unknown[]; traces: unknown[]; vias: unknown[] };
  hierarchy: { modules: unknown[] };
  [key: string]: unknown;
};
type Local = { view: Snapshot; raw: string; index: string; b: Board };
type Match = { pin: Pin; b: Board; href: string; differences: string[] };
const clean = (s: string) =>
  s
    .trim()
    .replace(/^https:\/\/github.com\//, '')
    .replace(/\.git$/, '')
    .replace(/\/$/, '');
// Placement-lock explanations are editing notes, never export them or compare them as geometry.
function comparable(view: Snapshot, k: string) {
  if (k !== 'board') return view[k];
  return {
    ...view.board,
    parts: view.board.parts.map((v) => {
      const copy = { ...(v as Record<string, unknown>) };
      delete copy.lock;
      return copy;
    }),
  };
}
function canonical(x: unknown): string {
  if (typeof x === 'number') return String(Math.round(x * 1e7) / 1e7);
  if (!x || typeof x !== 'object') return JSON.stringify(x);
  if (Array.isArray(x)) return '[' + x.map(canonical).join(',') + ']';
  return (
    '{' +
    Object.entries(x)
      .filter(([k]) => k !== 'description')
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([k, v]) => JSON.stringify(k) + ':' + canonical(v))
      .join(',') +
    '}'
  );
}
export function Publication({
  title,
  ticket,
  manual,
  parts,
  suggested,
  initialSlug,
  remote,
  invoke,
}: {
  title: string;
  ticket?: string;
  manual: () => void;
  parts: Part[];
  suggested: string[];
  initialSlug: string;
  remote?: string;
  invoke: Invoke;
}) {
  const [projects, list] = useState<Source[]>([]),
    [id, select] = useState(''),
    [slug, setSlug] = useState(initialSlug),
    [repo, setRepo] = useState(clean(remote || '')),
    [revision, rev] = useState(!!initialSlug),
    [local, setLocal] = useState<Local>(),
    [match, verified] = useState<Match>(),
    [busy, setBusy] = useState(false),
    [error, fail] = useState(''),
    [status, tell] = useState(''),
    [show, link] = useState(false);
  function reset() {
    verified(undefined);
    link(false);
    fail('');
    tell('');
  }
  async function task(fn: () => Promise<void>) {
    setBusy(true);
    fail('');
    tell('');
    try {
      await fn();
    } catch (e) {
      fail(
        e instanceof Error && e.message === 'Invalid public design'
          ? 'データの形式を確認してください。シート・部品番号・BOM の対応、サイズ、ハッシュを検査できませんでした。'
          : e instanceof Error
            ? e.message
            : String(e),
      );
    } finally {
      setBusy(false);
    }
  }
  async function load() {
    const items = await invoke<Source[]>('review_projects');
    list(items);
    select(items.find((p) => p.id === initialSlug)?.id || '');
  }
  useEffect(() => {
    if (!ticket) void task(load);
  }, []);
  async function generate() {
    reset();
    setLocal(undefined);
    const view = await invoke<Snapshot>('review_export', { id });
    const raw = JSON.stringify({ ...view, name: title }) + '\n';
    const bytes = new TextEncoder().encode(raw);
    if (bytes.length > 8388608)
      throw Error('閲覧用データが8 MiBを超えています');
    const b = {
      id: 'main',
      name: title,
      file: 'main.view.json',
      sheets: view.hierarchy.modules.length,
      sha256: await digest(bytes.buffer),
      bom: [],
    };
    const index =
      JSON.stringify(manifest({ version: 2, boards: [b] }), null, 2) + '\n';
    validateView(view, b);
    setLocal({ view, raw, index, b });
  }
  async function check() {
    reset();
    if (!local) return;
    const s = revision ? slug.trim() : '';
    const repository = clean(
      revision
        ? (await invoke<string>('review_repo', { slug: s })) || ''
        : repo,
    );
    if (!repository) throw Error('公開 GitHub リポジトリがありません');
    setRepo(repository);
    const { pin, boards } = await resolve(repository).catch(() => {
      throw Error(
        'GitHub の公開目録を確認できません。docs/air-base-hub/ に v2 の資料が必要です。',
      );
    });
    const results: Match[] = [];
    for (const b of boards) {
      const published = await boardData(pin, b);
      const differences = Object.entries({
        board: '基板',
        modules: '回路',
        sheets: 'シート',
        hierarchy: '階層',
        pads: 'パッド',
        render: '描画',
        connectivity: '接続',
        symbols: 'シンボル',
        footprints: 'フットプリント',
      })
        .filter(
          ([k]) =>
            canonical(comparable(local.view, k)) !==
            canonical(comparable(published, k)),
        )
        .map(([, label]) => label);
      results.push({ b, pin, differences, href: '' });
    }
    const hit = results.find((r) => !r.differences.length) ?? results[0];
    if (!hit.differences.length)
      hit.href = await invoke<string>('review_handoff', {
        ...pin,
        slug: s,
        open: false,
      });
    verified(hit);
  }
  const [upload, mode] = useState(true);
  const pcb = local?.view.board;
  return (
    <section className="publication">
      <div className="pub-heading">
        <h2>公開準備</h2>
        <span>
          <LockKeyhole size={14} /> HUB は下書きまで
        </span>
      </div>
      {ticket ? (
        <p>
          承認前プレビュー · GitHub の公開版から統合 BOM
          を再集計します。ローカルの設計変更は含みません。{' '}
          <button onClick={manual}>手動の公開準備に戻る</button>
        </p>
      ) : (
        <p>
          <button aria-pressed={upload} onClick={() => mode(true)}>
            GitHub に公開
          </button>{' '}
          <button aria-pressed={!upload} onClick={() => mode(false)}>
            閲覧データの生成・照合
          </button>
        </p>
      )}
      {upload ? (
        <PublishGit
          {...{
            ticket,
            initialSlug,
            remote,
            projects,
            parts,
            suggested,
            invoke,
          }}
        />
      ) : (
        <>
          <fieldset disabled={busy}>
            <section>
              <h3>1　AIR EDA から生成</h3>
              <div className="pub-line">
                <select
                  aria-label="AIR EDA の設計"
                  value={id}
                  onChange={(e) => {
                    reset();
                    setLocal(undefined);
                    select(e.target.value);
                  }}
                >
                  <option value="">ローカルの設計を選択</option>
                  {projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.id}　·　{p.name}
                    </option>
                  ))}
                </select>
                <button
                  aria-label="設計一覧を更新"
                  onClick={() => {
                    reset();
                    setLocal(undefined);
                    if (!ticket) void task(load);
                  }}
                >
                  <RefreshCw size={15} />
                </button>
                <button
                  className="primary"
                  disabled={!id}
                  onClick={() => task(generate)}
                >
                  閲覧データを生成
                </button>
              </div>
              <small>
                起動中の AIR EDA から読み取ります。作業フォルダの ZIP
                は変更しません。
              </small>
              {local && pcb && (
                <>
                  <div className="pub-metrics">
                    {[
                      [local.b.sheets, 'シート'],
                      [pcb.parts.length, '部品'],
                      [pcb.traces.length, '配線'],
                      [pcb.vias.length, 'ビア'],
                    ].map(([n, k]) => (
                      <span key={k}>
                        <b>{n}</b> {k}
                      </span>
                    ))}
                  </div>
                  <details>
                    <summary>新しく GitHub に置く場合</summary>
                    <p>
                      目録と1基板の閲覧用 JSON を保存します。BOM
                      は含みません。ネット、ピン、配線、層別形状は第三者が保存できます。権利・機密情報を確認後、公開するファイルだけを
                      GitHub の docs/air-base-hub/ に配置してください。
                    </p>
                    <button
                      onClick={() =>
                        task(async () => {
                          const path = await invoke<string | null>(
                            'review_save',
                            {
                              raw: local.raw,
                              index: local.index,
                            },
                          );
                          if (path) tell('保存先　' + path);
                        })
                      }
                    >
                      <Download size={15} />
                      フォルダに保存
                    </button>
                  </details>
                </>
              )}
            </section>
            {local && (
              <section>
                <h3>2　公開資料との照合</h3>
                <div className="pub-line">
                  <select
                    aria-label="掲載方法"
                    value={revision ? 'edit' : 'new'}
                    onChange={(e) => {
                      reset();
                      rev(e.target.value === 'edit');
                      setRepo(clean(remote || ''));
                    }}
                  >
                    <option value="edit">既存作品の改訂</option>
                    <option value="new">新規作品</option>
                  </select>
                  {revision ? (
                    <input
                      aria-label="HUB の作品 ID"
                      value={slug}
                      placeholder="作品 ID"
                      onChange={(e) => {
                        reset();
                        setSlug(e.target.value);
                      }}
                    />
                  ) : (
                    <input
                      aria-label="公開 GitHub"
                      placeholder="owner/repository"
                      value={repo}
                      onChange={(e) => {
                        reset();
                        setRepo(e.target.value);
                      }}
                    />
                  )}
                  <button onClick={() => task(check)}>公開版と照合</button>
                </div>
                <small>
                  {revision
                    ? '作品 ID で HUB を検索し、掲載先の GitHub から読み込みます。'
                    : '指定した GitHub から公開資料を読み込みます。'}{' '}
                  ローカルファイルは送信しません。
                </small>
                {match &&
                  (match.differences.length ? (
                    <p role="alert">
                      一致する基板がありません。{match.b.name} の差分　
                      {match.differences.join('、')}
                      。生成した資料を確認してください。
                    </p>
                  ) : (
                    <div className="pub-ok">
                      <Check size={17} /> 設計形状・接続が一致　{match.pin.repo}
                      　·　{match.pin.commit.slice(0, 8)}　·　BOM{' '}
                      {match.b.bom.length}品目
                    </div>
                  ))}
              </section>
            )}
            {match?.href && (
              <section>
                <h3>3　HUB に引き継ぐ</h3>
                <p>
                  GitHub の公開版を使います。HUB
                  で確認し「非公開の下書きを保存」を押してください。公開中の作品は変わりません。
                </p>
                <div className="pub-line">
                  <button
                    className="primary"
                    onClick={() =>
                      task(async () => {
                        await invoke('review_handoff', {
                          ...match.pin,
                          slug: revision ? slug.trim() : '',
                          open: true,
                        });
                        tell('ブラウザの HUB で保存を完了してください。');
                      })
                    }
                  >
                    HUB で下書きを確認 <ArrowUpRight size={16} />
                  </button>
                  <button onClick={() => link(!show)}>引き継ぎ URL</button>
                </div>
                {show && (
                  <textarea
                    readOnly
                    aria-label="引き継ぎ URL"
                    onFocus={(e) => e.target.select()}
                    value={match.href}
                  />
                )}
              </section>
            )}
          </fieldset>
        </>
      )}
      {busy && <p role="status">処理中…</p>}
      {error && <p role="alert">{error}</p>}
      {status && <p role="status">{status}</p>}
    </section>
  );
}
