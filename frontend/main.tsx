import type { Mod, Part, Manifest } from '@air/sdk';
import { McpPanel, type Connection } from './McpPanel';
import { useEffect, useState, lazy, Suspense } from 'react';
import { createRoot } from 'react-dom/client';
import {
  Cable,
  Boxes,
  FolderOpen,
  GitBranch,
  CloudUpload,
  Layers3,
  Package,
  Workflow,
  Plus,
  RefreshCw,
  Trash2,
  ArrowUpRight,
  ArrowLeft,
  Search,
  ShieldCheck,
  Box,
} from 'lucide-react';
import './style.css';
const Viewer = lazy(() => import('@air/sdk/ModelViewer'));
type Recent = { title: string; path: string; remote?: string };
type Project = Recent & {
  manifest: Manifest;
  revision: string;
  hashes: Record<string, string>;
  affected: string[];
  git?: { branch: string; changes: number; error?: string };
};
type Link = { repo?: string; folder?: string; recent?: boolean };
type Confirm = { message: string; action: () => Promise<void> };
type Data = Record<string, unknown>;
const invoke = <T,>(op: string, args: Data = {}) =>
  (
    window as unknown as {
      __TAURI__: {
        core: { invoke: <R>(cmd: string, params: Data) => Promise<R> };
      };
    }
  ).__TAURI__.core.invoke<T>('pdm', { op, args });
const providers: Record<string, string> = {
  'air-eda': 'AIR EDA',
  solidcraft: 'SolidCraft',
  'air-sim': 'Virtual Platform',
  code: 'VS Code',
  model: '3D Preview',
};
const tabs = [
  '設計データ',
  '製品構成・BOM',
  '変更の影響',
  'Git・リリース',
  'HUB に掲載',
];
function Desktop() {
  const [connections, showConnections] = useState(false);
  const [list, setList] = useState<Recent[]>([]),
    [project, show] = useState<Project>(),
    [edit, setEdit] = useState<Manifest>(),
    [tab, go] = useState(0);
  const [busy, block] = useState(false),
    [error, fail] = useState(''),
    [message, notify] = useState(''),
    [confirm, ask] = useState<Confirm>(),
    [link, queue] = useState<Link>(),
    [repo, setRepo] = useState(''),
    [query, search] = useState(''),
    [tag, setTag] = useState(''),
    [units, batch] = useState(1),
    [purchase, summary] = useState<Part[]>([]);
  const [model, preview] = useState<{
      url: string;
      format: string;
      name: string;
    }>(),
    [description, describe] = useState(''),
    [title, name] = useState('');
  useEffect(
    () => () => {
      if (model) URL.revokeObjectURL(model.url);
    },
    [model],
  );
  function accept(p: Project | null) {
    if (!p) return;
    show(p);
    setEdit(p.manifest);
    go(0);
    search('');
    preview(undefined);
    name(p.manifest.title);
    describe(p.manifest.description || '');
    setTag('');
    batch(1);
    summary([]);
  }
  async function run(fn: () => Promise<void>) {
    if (busy) return;
    fail('');
    notify('');
    block(true);
    try {
      await fn();
    } catch (e) {
      fail(String(e));
    } finally {
      block(false);
    }
  }
  const refresh = async () => setList(await invoke<Recent[]>('list'));
  useEffect(() => {
    if (!('__TAURI__' in window)) {
      fail('AIR BASE デスクトップアプリから開いてください。');
      return;
    }
    void run(refresh);
    const timer = setInterval(async () => {
      const next = await invoke<Link | null>('pending');
      if (next) queue(next);
    }, 1100);
    return () => clearInterval(timer);
  }, []);
  useEffect(() => {
    if (!edit || tab !== 1) return;
    let active = true;
    summary([]);
    if (Number.isSafeInteger(units) && units > 0)
      invoke<{ mbom: Part[] }>('bom', {
        manifest: edit,
        units,
        path: project?.path,
      })
        .then((v) => {
          if (active) summary(v.mbom);
        })
        .catch((e) => {
          if (active) fail(String(e));
        });
    return () => {
      active = false;
    };
  }, [edit, units, tab]);
  const path = project?.path;
  const dirty =
    !!project &&
    (!project.revision ||
      JSON.stringify(edit) !== JSON.stringify(project.manifest));
  const open = (path: string) =>
    run(async () => accept(await invoke('inspect', { path })));
  const save = (review = false) =>
    run(async () => {
      const p = await invoke<Project>('save', {
        path,
        manifest: edit,
        revision: project?.revision,
        review,
      });
      const before = tab;
      accept(p);
      go(before);
      await refresh();
      notify(
        review
          ? '現在の構成を確認済みにしました'
          : 'プロジェクトを保存しました',
      );
    });
  function patch(delta: Partial<Manifest>) {
    setEdit({ ...edit!, ...delta });
  }
  function mod(i: number, delta: Partial<Mod>) {
    patch({
      modules: edit!.modules.map((x, j) => (j === i ? { ...x, ...delta } : x)),
    });
  }
  function part(i: number, delta: Partial<Part>) {
    patch({
      parts: edit!.parts.map((x, j) => (j === i ? { ...x, ...delta } : x)),
    });
  }
  const clone = (repo: string) =>
    ask({
      message: repo + ' を選択した親フォルダに Clone します。',
      action: async () => accept(await invoke('clone', { repo })),
    });
  function launch(x: Mod, simulate = false) {
    if (x.provider === 'model') {
      void run(async () => {
        const data = await invoke<string>('model', { path, id: x.id });
        const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
        preview({
          name: x.path,
          url: URL.createObjectURL(new Blob([bytes])),
          format: x.path.split('.').pop()!.toLowerCase(),
        });
      });
      return;
    }
    ask({
      message:
        (simulate ? 'Virtual Platform' : providers[x.provider]) +
        ' で ' +
        x.path +
        ' を開きます。信頼できる設計・実行データのみ使用してください。',
      action: async () =>
        notify(
          await invoke(simulate ? 'simulate' : 'launch', {
            path,
            id: x.id,
            revision: project?.revision,
          }),
        ),
    });
  }
  const matching = list.find(
    (x) => x.remote && x.remote.toLowerCase() === link?.repo?.toLowerCase(),
  );
  return (
    <div className="shell">
      <aside>
        <strong>
          <Layers3 /> AIR BASE
        </strong>
        <button
          disabled={dirty}
          onClick={() => {
            show(undefined);
            setEdit(undefined);
            search('');
            notify('');
            fail('');
          }}
        >
          <ArrowLeft />
          プロジェクト一覧
        </button>
        {project && (
          <>
            <h4>PROJECT</h4>
            {tabs.map((x, i) => {
              const Icon = [Boxes, Package, Workflow, GitBranch, CloudUpload][
                i
              ];
              return (
                <button key={i} aria-current={tab === i} onClick={() => go(i)}>
                  <Icon />
                  {x}
                </button>
              );
            })}
          </>
        )}
        <h4>RECENT</h4>
        {list.slice(0, 7).map((x) => (
          <button
            key={x.path}
            disabled={dirty || busy}
            title={x.path}
            onClick={() => open(x.path)}
          >
            {x.title}
          </button>
        ))}
        <small>LOCAL WORKSPACE</small>
        <button disabled={busy} onClick={() => showConnections(true)}><Cable />MCP 連携</button>
        <button
          disabled={busy}
          onClick={() =>
            run(async () => {
              await invoke('stop');
              notify('AIR BASE から起動した仮想環境は停止中です');
            })
          }
        >
          仮想環境を停止
        </button>
      </aside>
      <main>
        {link && (
          <div className="notice">
            外部アプリからのリクエスト　
            {link.repo || link.folder || '最近のプロジェクト'}
            <button
              disabled={dirty || busy}
              onClick={() => {
                queue(undefined);
                if (link.folder)
                  void run(async () =>
                    accept(await invoke('eda', { folder: link.folder })),
                  );
                else if (matching) open(matching.path);
                else if (link.repo) clone(link.repo);
                else
                  void run(async () => {
                    const l = await invoke<Recent[]>('list');
                    setList(l);
                    if (l.length)
                      accept(await invoke('inspect', { path: l[0].path }));
                  });
              }}
            >
              確認して進む
            </button>
            <button onClick={() => queue(undefined)}>閉じる</button>
          </div>
        )}
        {error && (
          <div role="alert">
            {error}
            <button onClick={() => fail('')}>閉じる</button>
          </div>
        )}
        {message && <pre>{message}</pre>}
        {busy && <div className="notice">処理中…</div>}
        {!project || !edit ? (
          <>
            <header>
              <div>
                <small>WORKSPACE</small>
                <h1>プロジェクト</h1>
              </div>
              <button
                className="primary"
                onClick={() => run(async () => accept(await invoke('pick')))}
              >
                <FolderOpen />
                フォルダを開く
              </button>
            </header>
            <div className="panel">
              <b>GitHub から取得</b>
              <div className="row">
                <input
                  value={repo}
                  placeholder="https://github.com/owner/repo"
                  onChange={(e) => setRepo(e.target.value)}
                />
                <button disabled={!repo || busy} onClick={() => clone(repo)}>
                  Clone
                </button>
              </div>
            </div>
            <div className="row">
              <Search />
              <input
                value={query}
                placeholder="プロジェクト名・パスで検索"
                onChange={(e) => search(e.target.value)}
              />
            </div>
            {!list.length && (
              <p>
                フォルダを開くと設計ファイルを検出します。登録するまで元のフォルダは変更しません。
              </p>
            )}
            {list
              .filter((x) =>
                (x.title + x.path).toLowerCase().includes(query.toLowerCase()),
              )
              .map((x) => (
                <div key={x.path} className="row panel">
                  <div className="grow">
                    <b>{x.title}</b>
                    <p>{x.path}</p>
                  </div>
                  <button onClick={() => open(x.path)}>開く</button>
                  <button
                    title="一覧から外す"
                    onClick={() =>
                      run(async () =>
                        setList(await invoke('forget', { path: x.path })),
                      )
                    }
                  >
                    <Trash2 />
                  </button>
                </div>
              ))}
          </>
        ) : (
          <>
            <header>
              <div>
                <small>
                  {project.git?.branch || 'LOCAL'} · {project.git?.changes || 0}{' '}
                  changes
                </small>
                <h1>{edit.title || '無題'}</h1>
                <p>{path}</p>
              </div>
              <button
                disabled={busy}
                title="再読込"
                onClick={() =>
                  dirty
                    ? ask({
                        message: '未保存の編集を破棄して再読込しますか？',
                        action: async () => {
                          if (project.revision)
                            accept(await invoke('inspect', { path }));
                          else {
                            show(undefined);
                            setEdit(undefined);
                          }
                        },
                      })
                    : open(project.path)
                }
              >
                <RefreshCw />
                {dirty ? '破棄' : ''}
              </button>
              <button
                className="primary"
                disabled={busy}
                onClick={() => save()}
              >
                {project.revision ? '保存' : '登録'}
              </button>
            </header>
            {dirty && (
              <div className="notice">
                未保存です。
                {project.revision
                  ? '保存すると変更の影響を再計算します。'
                  : '登録すると .airbase/project.json を作成します。'}
              </div>
            )}
            <fieldset disabled={busy}>
              {tab === 0 && (
                <>
                  <div className="metrics">
                    {[
                      ['設計データ', edit.modules.length],
                      ['部品行', edit.parts.length],
                      ['要確認', project.affected.length],
                    ].map(([k, v], i) => (
                      <button key={k} onClick={() => go(i)}>
                        {k}
                        <b>{v}</b>
                      </button>
                    ))}
                  </div>
                  <div className="row">
                    <label>
                      プロジェクト名
                      <input
                        value={edit.title}
                        onChange={(e) => patch({ title: e.target.value })}
                      />
                    </label>
                    <label>
                      MCU（任意）
                      <input
                        value={edit.primary_mcu}
                        onChange={(e) => patch({ primary_mcu: e.target.value })}
                      />
                    </label>
                  </div>
                  <div className="row">
                    <h2>設計データ</h2>
                    <button
                      onClick={() =>
                        run(async () => {
                          const found = await invoke<Mod[]>('detect', { path });
                          const extra = found.filter(
                            (x) => !edit.modules.some((y) => y.path === x.path),
                          );
                          patch({ modules: [...edit.modules, ...extra] });
                          notify(extra.length + ' 件を検出しました');
                        })
                      }
                    >
                      再スキャン
                    </button>
                    <button
                      onClick={() =>
                        patch({
                          modules: [
                            {
                              id: 'module-' + Date.now(),
                              path: '',
                              provider: 'code',
                              depends_on: [],
                            },
                            ...edit.modules,
                          ],
                        })
                      }
                    >
                      <Plus />
                      追加
                    </button>
                  </div>
                  {edit.modules.map((x, i) => (
                    <article className="panel" key={i}>
                      <div className="row">
                        <Box />
                        <div className="grow">
                          <b>{x.id}</b>
                          <p>{x.path}</p>
                        </div>
                        <small>{providers[x.provider]}</small>
                        {x.provider === 'air-eda' &&
                          x.path.endsWith('.zip') && (
                            <button
                              disabled={dirty}
                              onClick={() => launch(x, true)}
                            >
                              回路を解析
                            </button>
                          )}
                        <button disabled={dirty} onClick={() => launch(x)}>
                          {x.provider === 'model'
                            ? '3D表示'
                            : x.provider === 'air-sim'
                              ? '実行'
                              : '開く'}
                          <ArrowUpRight />
                        </button>
                      </div>
                      <details>
                        <summary>関連付け・依存先</summary>
                        <div className="row">
                          <select
                            value={x.provider}
                            onChange={(e) =>
                              mod(i, { provider: e.target.value })
                            }
                          >
                            {Object.entries(providers).map(([k, v]) => (
                              <option value={k} key={k}>
                                {v}
                              </option>
                            ))}
                          </select>
                          <input
                            aria-label="相対パス"
                            placeholder="リポジトリ内の相対パス"
                            value={x.path}
                            onChange={(e) => mod(i, { path: e.target.value })}
                          />
                          <button
                            title="関連付けを解除"
                            onClick={() =>
                              patch({
                                modules: edit.modules.filter((_, j) => i !== j),
                              })
                            }
                          >
                            <Trash2 />
                          </button>
                        </div>
                        <p>このモジュールが利用する入力</p>
                        {edit.modules
                          .filter((y) => y.id !== x.id)
                          .map((y) => (
                            <label key={y.id} className="dep">
                              <input
                                type="checkbox"
                                checked={x.depends_on.includes(y.id)}
                                onChange={(e) =>
                                  mod(i, {
                                    depends_on: e.target.checked
                                      ? [...x.depends_on, y.id]
                                      : x.depends_on.filter((d) => d !== y.id),
                                  })
                                }
                              />
                              {y.id}
                            </label>
                          ))}
                      </details>
                    </article>
                  ))}
                </>
              )}
              {tab === 1 && (
                <>
                  <div className="row">
                    <h2>設計部品表 · EBOM</h2>
                    <button
                      disabled={!edit.modules.length}
                      onClick={() =>
                        patch({
                          parts: [
                            ...edit.parts,
                            {
                              module: edit.modules[0].id,
                              mpn: '',
                              qty: 1,
                              spare: 0,
                              supplier: '',
                            },
                          ],
                        })
                      }
                    >
                      <Plus />
                      部品
                    </button>
                  </div>
                  {!edit.modules.length && (
                    <p>先に設計データを追加してください。</p>
                  )}
                  {edit.parts.map((x, i) => (
                    <div className="row panel" key={i}>
                      <label>
                        所属
                        <select
                          value={x.module}
                          onChange={(e) => part(i, { module: e.target.value })}
                        >
                          {edit.modules.map((y) => (
                            <option key={y.id}>{y.id}</option>
                          ))}
                        </select>
                      </label>
                      <label>
                        型番
                        <input
                          value={x.mpn}
                          onChange={(e) => part(i, { mpn: e.target.value })}
                        />
                      </label>
                      <label>
                        調達先
                        <input
                          value={x.supplier}
                          onChange={(e) =>
                            part(i, { supplier: e.target.value })
                          }
                        />
                      </label>
                      <label>
                        個/台
                        <input
                          type="number"
                          min={1}
                          value={x.qty}
                          onChange={(e) => part(i, { qty: +e.target.value })}
                        />
                      </label>
                      <label>
                        予備
                        <input
                          type="number"
                          min={0}
                          value={x.spare}
                          onChange={(e) => part(i, { spare: +e.target.value })}
                        />
                      </label>
                      <button
                        onClick={() =>
                          patch({ parts: edit.parts.filter((_, j) => i !== j) })
                        }
                      >
                        <Trash2 />
                      </button>
                    </div>
                  ))}
                  <h2>製造部品表 · MBOM</h2>
                  <label>
                    製造台数
                    <input
                      value={units}
                      type="number"
                      min={1}
                      onChange={(e) => batch(+e.target.value)}
                    />
                  </label>
                  <p>
                    型番と調達先ごとに、台数分の数量と行ごとの予備を合計します。
                  </p>
                  {purchase.map((x, i) => (
                    <div className="row panel" key={i}>
                      <b className="grow">{x.mpn}</b>
                      {x.supplier}
                      <strong>{x.qty} 個</strong>
                    </div>
                  ))}
                </>
              )}
              {tab === 2 && (
                <>
                  <h2>変更の影響</h2>
                  <p>
                    再読込で再計算します。「要確認」は初回、入力の変更、依存先の変更を含みます。
                  </p>
                  {edit.modules.map((x) => (
                    <div key={x.id} className="row panel">
                      <div className="grow">
                        <b>{x.id}</b>
                        <p>{x.depends_on.join(' · ') || '依存なし'}</p>
                      </div>
                      {dirty
                        ? '未保存'
                        : !project.hashes[x.id]
                          ? '入力不足'
                          : project.affected.includes(x.id)
                            ? '要確認'
                            : '確認済み'}
                    </div>
                  ))}
                  <button
                    disabled={dirty}
                    onClick={() =>
                      ask({
                        message:
                          '全モジュールの現在のハッシュを確認基準として記録します。検証結果や承認署名は生成しません。',
                        action: async () => {
                          const p = await invoke<Project>('save', {
                            path,
                            manifest: edit,
                            revision: project.revision,
                            review: true,
                          });
                          accept(p);
                          go(2);
                        },
                      })
                    }
                  >
                    <ShieldCheck />
                    確認基準を更新
                  </button>
                </>
              )}
              {tab === 3 && (
                <>
                  <h2>GitHub</h2>
                  <p>
                    {project.remote ||
                      project.git?.error ||
                      'GitHub の origin がありません'}
                  </p>
                  {project.remote && (
                    <div className="panel">
                      <label>
                        リリース用の既存タグ
                        <input
                          value={tag}
                          onChange={(e) => setTag(e.target.value)}
                          placeholder="v1.0.0"
                        />
                      </label>
                      <div className="row">
                        {['pull', 'push', 'release'].map((op) => (
                          <button
                            key={op}
                            disabled={dirty || (op === 'release' && !tag)}
                            onClick={() =>
                              ask({
                                message:
                                  op +
                                  ' · ' +
                                  project.remote +
                                  ' · ' +
                                  (op === 'release'
                                    ? tag + ' (Draft)'
                                    : project.git?.branch),
                                action: async () => {
                                  const result = await invoke<string>(op, {
                                    path,
                                    remote: project.remote,
                                    tag,
                                  });
                                  accept(await invoke('inspect', { path }));
                                  go(3);
                                  notify(result || '完了');
                                },
                              })
                            }
                          >
                            {op === 'release'
                              ? '下書きリリース作成'
                              : op === 'pull'
                                ? 'Pull · fast-forward'
                                : 'Push'}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </>
              )}
              {tab === 4 && (
                <>
                  <h2>AIR BASE HUB に掲載</h2>
                  <p>
                    下記の2項目だけをブラウザに渡します。公開範囲と外部メディアは
                    HUB で設定します。
                  </p>
                  <label>
                    作品名
                    <input
                      maxLength={120}
                      value={title}
                      onChange={(e) => name(e.target.value)}
                    />
                  </label>
                  <label>
                    紹介文
                    <textarea
                      rows={7}
                      maxLength={500}
                      value={description}
                      onChange={(e) => describe(e.target.value)}
                    />
                  </label>
                  <button
                    className="primary"
                    disabled={!title}
                    onClick={() =>
                      run(async () => {
                        await invoke('publish', { title, description });
                      })
                    }
                  >
                    HUB で下書きを開く <ArrowUpRight />
                  </button>
                </>
              )}
            </fieldset>
          </>
        )}
      </main>
      {connections && <McpPanel list={list} current={project?.path} close={() => showConnections(false)} discover={probe => invoke<Connection>('mcp', {probe})} />}
      {confirm && (
        <div className="overlay">
          <div className="panel">
            <h2>操作の確認</h2>
            <p>{confirm.message}</p>
            <div className="row">
              <button onClick={() => ask(undefined)}>キャンセル</button>
              <button
                className="primary"
                onClick={() => {
                  ask(undefined);
                  void run(confirm.action);
                }}
              >
                実行
              </button>
            </div>
          </div>
        </div>
      )}
      {model && (
        <div className="overlay">
          <div className="panel large">
            <div className="row">
              <b className="grow">{model.name}</b>
              <button onClick={() => preview(undefined)}>閉じる</button>
            </div>
            <div className="stage">
              <Suspense fallback="読み込み中…">
                <Viewer url={model.url} format={model.format} />
              </Suspense>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
createRoot(document.getElementById('root')!).render(<Desktop />);
