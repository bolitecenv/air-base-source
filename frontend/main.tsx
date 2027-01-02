import {Community} from './Community';
import {Publication} from './Publication';
import type { Mod, Part, Manifest as Base } from '@air/sdk';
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
import Workspace from './Workspace';
import type { Intent } from './Intent';
import type { Settings } from './Design';
const Viewer = lazy(() => import('@air/sdk/ModelViewer'));
import {
  Assembly,
  ImportParts,
  ExportParts,
  changeSupplier,
  type Step,
} from './Build';
type Manifest = Base & {
  product?: Settings;
  hub_source?: string;
  assembly_steps?: Step[];
};
const sourceSlug = (s: string) =>
  s
    .trim()
    .replace(/^https:\/\/air-base-hub\.com\/p\//, '')
    .replace(/\/$/, '');
type Recent = { title: string; path: string; remote?: string };
type Project = Omit<Recent, "title"> & {
  intent?: Intent;
  sources?: string[];
  manifest: Manifest;
  revision: string;
  stamp: string;
  hashes: Record<string, string>;
  affected: string[];
  git?: { branch: string; changes: number; error?: string };
};
type Link = {
  approval?: string;
  projectId?:string;
  source?: string;
  repo?: string;
  folder?: string;
  localProject?: string;
  recent?: boolean;
};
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
  '組立記録',
  '製品概要',
];
function Desktop() {
  const [filter, filterBy] = useState(''),
    [keyword, find] = useState(''),
    [partQuery, findPart] = useState('');
  const [requestId,setRequestId]=useState<string>();
  const [draftLink, setDraftLink] = useState('');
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
  const [community,showCommunity] = useState(false);
  const [drawings, indexDrawings] = useState<Record<string, string[]>>({});
  useEffect(() => {
    let active = true;
    indexDrawings({});
    if (project?.revision)
      invoke<Record<string, string[]>>('cad_files', {
        path: project.path,
        revision: project.revision,
      })
        .then((files) => {
          if (active) indexDrawings(files || {});
        })
        .catch((e) => {
          if (active) fail(String(e));
        });
    return () => {
      active = false;
    };
  }, [project]);
  function accept(p: Project | null) {
    if (!p) return;
    if (p.path !== project?.path) {
      setRequestId(undefined);
      filterBy('');
      find('');
      findPart('');
      go(
        p.intent ||
          p.manifest.product ||
          p.sources?.some((x) => /\.mech\.json$|\.air-eda\.zip$/i.test(x))
          ? 6
          : 0,
      );
      batch(1);
      search('');
      setTag('');
    }
    if (p.path !== project?.path || title === project?.manifest.title)
      name(p.manifest.title);
    if (
      p.path !== project?.path ||
      description === (project?.manifest.description || '')
    ) {
      describe(p.manifest.description || '');
    }
    show(p);
    setEdit(p.manifest);
    preview(undefined);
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
      try {
        const next = await invoke<Link | null>('pending');
        if (next) queue(next);
      } catch (e) {
        fail(String(e));
      }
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
  useEffect(() => {
    if (!link?.approval && link?.localProject && !busy && !project) {
      const local = link.localProject;
      queue(undefined);
      void open(local);
    }
  }, [link, busy, project]);
  const path = project?.path;
  useEffect(
    () => setDraftLink(''),
    [path, title, description, edit?.hub_source],
  );
  const dirty =
    !!project &&
    (!project.revision ||
      JSON.stringify(edit) !== JSON.stringify(project.manifest));
  useEffect(()=>{
    if(!link?.approval)return;
    const nonce=link.approval;
    queue(undefined);
    const reject=(state:string)=>invoke('approval_receipt',{nonce,result:{state}});
    if(busy||dirty||confirm||model||connections){void reject('busy');return;}
    void run(async()=>{
      try{
        if(!link.localProject)throw Error('登録されたプロジェクトを確認してください');
        const p=await invoke<Project>('inspect',{path:link.localProject});
        if(p.manifest.id!==link.projectId || !p.revision)throw Error('プロジェクト ID または登録状態が変わりました');
        accept(p);
        setRequestId(nonce);
        go(4);
      }catch(e){await reject('error');throw e}
    });
  },[link]);
  useEffect(()=>{if(tab!==4)setRequestId(undefined)},[tab]);
  const [external, externalChange] = useState(false);
  useEffect(() => {
    externalChange(false);
    if (!project || tab !== 6 || busy) return;
    let live = true,
      checking = false;
    const timer = setInterval(async () => {
      if (checking || document.hidden) return;
      checking = true;
      try {
        const stamp = await invoke<string>('intent_watch', { path });
        if (!live || (stamp || '') === (project.intent?.watch || '')) return;
        if (dirty) {
          externalChange(true);
          return;
        }
        const fresh = await invoke<Project>('inspect', { path });
        if (live) accept(fresh);
      } catch (e) {
        if (live) fail(String(e));
      } finally {
        checking = false;
      }
    }, 3500);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [project, edit, dirty, busy, tab]);
  const open = (path: string) =>
    run(async () => accept(await invoke('inspect', { path })));
  const save = (review = false) =>
    run(async () => {
      const p = await invoke<Project>('save', {
        path,
        manifest: edit,
        intentDigest: project?.intent?.digest,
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
      action: async () => {
        const p = await invoke<Project | null>('clone', { repo });
        if (!p) return;
        accept(p);
        await refresh();
        notify('Clone 完了 · ' + p.path);
      },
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
  const group = (x: Mod): string[] =>
    Object.hasOwn(drawings, x.id) ? drawings[x.id] : [];
  const matchingDrawings = (x: Mod) =>
    group(x).filter(
      (file) =>
        file.toLowerCase().includes(keyword.toLowerCase()) ||
        x.id.toLowerCase().includes(keyword.toLowerCase()),
    );
  const visible = (x: Mod) => {
    const cad = group(x).length > 0;
    if (filter === 'solidcraft' && !(cad || x.provider === 'solidcraft'))
      return false;
    if (
      filter === 'source' &&
      (x.provider !== 'code' || /\.bin$/i.test(x.path) || cad)
    )
      return false;
    if (filter === 'model' && x.provider !== 'model') return false;
    return (
      (x.path + ' ' + x.id).toLowerCase().includes(keyword.toLowerCase()) ||
      matchingDrawings(x).length > 0
    );
  };
  const openDrawing = (x: Mod, file: string) =>
    ask({
      message: /\.dxf$/i.test(file)
        ? file + ' を Finder で表示します。'
        : file +
          ' を SolidCraft で開きます。信頼できる図面であることを確認してください。STEP の編集結果は別名で保存してください。',
      action: async () =>
        notify(
          await invoke<string>('open_cad', {
            path,
            revision: project?.revision,
            id: x.id,
            file,
          }),
        ),
    });
  const partVisible = (x: Part) =>
    [x.mpn, x.reference, x.supplier, x.original_supplier]
      .join(' ')
      .toLowerCase()
      .includes(partQuery.toLowerCase());
  const matching = list.find(
    (x) => x.remote && x.remote.toLowerCase() === link?.repo?.toLowerCase(),
  );
  return (
    <div className="shell">
      <aside>
        <strong>
          AIR BASE PDM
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
            {[6, 0, 1, 2, 5, 3, 4].map((i) => {
              const x = tabs[i];
              const Icon = [
                Boxes,
                Package,
                Workflow,
                GitBranch,
                CloudUpload,
                ShieldCheck,
                Layers3,
              ][i];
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
        <button disabled={busy} onClick={() => showCommunity(true)}>
          <ArrowUpRight /> 公開作品を探す
        </button>
        <small>LOCAL WORKSPACE</small>
        <button disabled={busy} onClick={() => showConnections(true)}>
          <Cable />
          MCP 連携
        </button>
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
        {community && <Community invoke={invoke} close={()=>showCommunity(false)} title={project?.manifest.title}/>}
        {link && !link.approval && (
          <div className="notice">
            外部アプリからのリクエスト　
            {link.source
              ? '元作品 /p/' +
                link.source +
                ' · 自分の作業コピーを選択してください。登録は保存時です。'
              : link.localProject || link.repo || link.folder || '最近のプロジェクト'}
            <button
              disabled={dirty || busy}
              onClick={() => {
                queue(undefined);
                if (link.source)
                  void run(async () => {
                    const next = await invoke<Project | null>('pick');
                    if (!next) return;
                    accept(next);
                    if (
                      next.manifest.hub_source &&
                      next.manifest.hub_source !== link.source
                    ) {
                      fail(
                        '別の元作品が登録されています。HUB に掲載で確認してください。',
                      );
                      return;
                    }
                    setEdit({ ...next.manifest, hub_source: link.source });
                  });
                else if (link.folder)
                  void run(async () =>
                    accept(await invoke('eda', { folder: link.folder })),
                  );
                else if (link.localProject) open(link.localProject);
                else if (matching) open(matching.path);
                else if (link.repo) clone(link.repo);
                else
                  void run(async () => {
                    const l = await invoke<Recent[]>('list');
                    setList(l);
                    show(undefined);
                    setEdit(undefined);
                    search('');
                  });
              }}
            >
              {link.localProject || matching ? '登録済みの設計を開く' : link.repo ? 'GitHubからクローン' : '確認して進む'}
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
            {external && (
              <p role="alert">
                設計ファイルの更新を検出しました。未保存の編集を保持しています。再読込で最新版を確認してください。
              </p>
            )}
            <fieldset disabled={busy}>
              {tab === 6 && (
                <Workspace
                  intent={project.intent}
                  dirty={dirty}
                  modules={edit.modules}
                  launch={launch}
                  connect={(modules) => patch({ modules })}
                  review={() => invoke('review', { path, manifest: edit })}
                  key={path}
                  files={project.sources || []}
                  settings={edit.product}
                  read={(file) => invoke('source', { path, file })}
                  configure={(product) => patch({ product })}
                  go={go}
                  open={(file) => {
                    const x = edit.modules.find((m) => m.path === file);
                    if (x && project.revision) launch(x);
                    else
                      fail('設計データで対象ファイルを登録・保存してください');
                  }}
                />
              )}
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
                  <div className="row filters">
                    <input
                      aria-label="ファイル検索"
                      placeholder="ファイル名・版・パスで絞り込み"
                      value={keyword}
                      onChange={(e) => find(e.target.value)}
                    />
                    {Object.entries({
                      '': 'すべて',
                      solidcraft: 'CAD',
                      model: '3D',
                      source: 'コード・FW',
                    }).map(([k, label]) => (
                      <button
                        key={k}
                        aria-pressed={filter === k}
                        onClick={() => filterBy(k)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <p>
                    {edit.modules.filter(visible).length} /{' '}
                    {edit.modules.length} モジュール　
                    {filter === 'solidcraft'
                      ? '図面を選択してください。STEP は SolidCraft、DXF は Finder で開きます。'
                      : filter === 'source'
                        ? 'ソースや設定ファイルを表示します。バイナリは対象外です。'
                        : '外部編集後は再読込し、変更の影響を確認してください。'}
                  </p>
                  {!edit.modules.some(visible) && (
                    <p className="notice">
                      一致するファイルがありません。配布元の資料を確認し、追加後に再スキャンしてください。
                    </p>
                  )}
                  {edit.modules.map(
                    (x, i) =>
                      visible(x) && (
                        <article className="panel" key={i}>
                          <div className="row">
                            <Box />
                            <div className="grow">
                              <b>{x.id}</b>
                              <p>{x.path}</p>
                            </div>
                            <small>
                              {group(x).length
                                ? 'CAD · ' + group(x).length + ' 点'
                                : providers[x.provider]}
                            </small>
                            {x.provider === 'air-eda' &&
                              x.path.endsWith('.zip') && (
                                <button
                                  disabled={dirty}
                                  onClick={() => launch(x, true)}
                                >
                                  回路を解析
                                </button>
                              )}
                            {!group(x).length && (
                              <button
                                disabled={dirty || /\.bin$/i.test(x.path)}
                                onClick={() => launch(x)}
                              >
                                {/\.bin$/i.test(x.path)
                                  ? 'バイナリ'
                                  : x.provider === 'solidcraft'
                                    ? 'SolidCraft で編集'
                                    : x.provider === 'code'
                                      ? 'VS Code で編集'
                                      : x.provider === 'model'
                                        ? '3D表示'
                                        : x.provider === 'air-sim'
                                          ? '実行'
                                          : '開く'}
                                <ArrowUpRight />
                              </button>
                            )}
                          </div>
                          {!!group(x).length && (
                            <div className="drawing-list">
                              {matchingDrawings(x).map((file) => (
                                <button
                                  key={file}
                                  className="drawing"
                                  title={file}
                                  disabled={dirty}
                                  onClick={() => openDrawing(x, file)}
                                >
                                  <span>{file.split('/').pop()}</span>
                                  <small>
                                    {/\.dxf$/i.test(file)
                                      ? 'Finder'
                                      : 'SolidCraft'}
                                  </small>
                                  <ArrowUpRight />
                                </button>
                              ))}
                            </div>
                          )}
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
                                onChange={(e) =>
                                  mod(i, { path: e.target.value })
                                }
                              />
                              <button
                                title="関連付けを解除"
                                onClick={() =>
                                  patch({
                                    modules: edit.modules.filter(
                                      (_, j) => i !== j,
                                    ),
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
                                          : x.depends_on.filter(
                                              (d) => d !== y.id,
                                            ),
                                      })
                                    }
                                  />
                                  {y.id}
                                </label>
                              ))}
                          </details>
                        </article>
                      ),
                  )}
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
                  {edit.modules.length > 0 && (
                    <ImportParts
                      modules={edit.modules}
                      parts={edit.parts}
                      apply={(parts) => patch({ parts })}
                    />
                  )}
                  <div className="row">
                    <input
                      aria-label="部品検索"
                      placeholder="型番・品名・調達先で検索"
                      value={partQuery}
                      onChange={(e) => findPart(e.target.value)}
                    />
                    <button
                      onClick={() =>
                        document.getElementById('mbom')?.scrollIntoView()
                      }
                    >
                      購入数を見る
                    </button>
                  </div>
                  <p>
                    {edit.parts.filter(partVisible).length} /{' '}
                    {edit.parts.length} 行
                  </p>
                  {edit.parts.map(
                    (x, i) =>
                      partVisible(x) && (
                        <div key={i} className="part">
                          <b>{x.reference}</b>
                          {x.original_supplier &&
                            x.original_supplier !== x.supplier && (
                              <p>
                                変更前の調達先　{x.original_supplier} ·
                                購入先と仕様を再確認
                              </p>
                            )}
                          <div className="row panel" key={i}>
                            <label>
                              所属
                              <select
                                value={x.module}
                                onChange={(e) =>
                                  part(i, { module: e.target.value })
                                }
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
                                onChange={(e) =>
                                  part(i, { mpn: e.target.value })
                                }
                              />
                            </label>
                            <label>
                              調達先
                              <input
                                value={x.supplier}
                                onChange={(e) =>
                                  part(i, changeSupplier(x, e.target.value))
                                }
                              />
                            </label>
                            <label>
                              数量/台
                              <input
                                type="number"
                                min={1}
                                value={x.qty}
                                onChange={(e) =>
                                  part(i, { qty: +e.target.value })
                                }
                              />
                            </label>
                            <label>
                              予備
                              <input
                                type="number"
                                min={0}
                                value={x.spare}
                                onChange={(e) =>
                                  part(i, { spare: +e.target.value })
                                }
                              />
                            </label>
                            <label>
                              単位
                              <input
                                value={x.unit || ''}
                                placeholder="個"
                                onChange={(e) =>
                                  part(i, { unit: e.target.value })
                                }
                              />
                            </label>
                            <button
                              aria-label="部品を削除"
                              onClick={() =>
                                patch({
                                  parts: edit.parts.filter((_, j) => i !== j),
                                })
                              }
                            >
                              <Trash2 />
                            </button>
                          </div>
                          <label>
                            購入URL
                            <input
                              type="url"
                              value={x.purchase_url || ''}
                              onChange={(e) =>
                                part(i, { purchase_url: e.target.value })
                              }
                            />
                          </label>
                        </div>
                      ),
                  )}
                  {!edit.parts.some(partVisible) && partQuery && (
                    <p>条件に一致する部品がありません。</p>
                  )}
                  <h2 id="mbom">製造部品表 · MBOM</h2>
                  <ExportParts rows={purchase} />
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
                    全行の参照・型番・単位・調達先・購入URLごとに、台数分の数量と行ごとの予備を合計します。
                  </p>
                  {purchase.map((x, i) => (
                    <div className="row panel" key={i}>
                      <b className="grow">
                        {x.reference && (
                          <small>
                            {x.reference}
                            <br />
                          </small>
                        )}
                        {x.mpn}
                      </b>
                      {x.supplier}
                      <strong>
                        {x.qty} {x.unit}
                      </strong>
                    </div>
                  ))}
                </>
              )}
              {tab === 2 && (
                <>
                  <h2>変更の影響</h2>
                  {edit.product && (
                    <div className="notice">
                      部品単位の差分と筐体への影響は製品概要で確認できます。
                      <button onClick={() => go(6)}>製品概要を開く</button>
                    </div>
                  )}
                  <h3>ファイルの更新状況</h3>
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
                    派生開発では Push 前に自分の Fork
                    が送信先になっていることを確認してください。
                  </p>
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
              {tab === 5 && (
                <Assembly
                  steps={
                    Array.isArray(edit.assembly_steps)
                      ? edit.assembly_steps
                      : []
                  }
                  stamp={
                    JSON.stringify(edit.parts) ===
                      JSON.stringify(project.manifest.parts) &&
                    JSON.stringify(edit.modules) ===
                      JSON.stringify(project.manifest.modules) &&
                    edit.primary_mcu === project.manifest.primary_mcu
                      ? project.stamp
                      : ''
                  }
                  apply={(assembly_steps) => patch({ assembly_steps })}
                />
              )}
              {tab === 4 && (
                <>
                  <Publication ticket={requestId} manual={()=>setRequestId(undefined)} parts={edit.parts} suggested={[project.manifest.id,...(project.intent?.proposal?.boards||edit.product?.boards||[]).map(b=>b.id||"")]} key={project.path+(requestId||"")} title={project.manifest.title} initialSlug={(project.manifest as Manifest & {slug?:string}).slug||''} remote={project.remote} invoke={invoke}/>
                  <details hidden={!!requestId} className="pub-legacy"><summary>紹介文だけを送る・派生版を作る</summary>
                  {edit.hub_source && (
                    <div className="origin-info">
                      <b>派生版　/ p / {edit.hub_source}</b>
                      <p>
                        別の作品として下書きを開きます。元作品は変更されません。
                      </p>
                    </div>
                  )}
                  <p>
                    元作品の識別子、作品名、紹介文のみブラウザに渡します。公開範囲と外部メディアは
                    HUB で設定します。
                  </p>
                  <label>
                    元作品の掲載 URL または slug（派生版のみ）
                    <input
                      placeholder="https://air-base-hub.com/p/…"
                      value={edit.hub_source || ''}
                      onChange={(e) =>
                        patch({ hub_source: sourceSlug(e.target.value) })
                      }
                    />
                  </label>
                  <p>
                    元作品は保存すると次回も引き継がれます。GitHub の Fork と
                    HUB の派生掲載は別の操作です。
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
                        await invoke('publish', {
                          title,
                          description,
                          source: edit.hub_source || '',
                        });
                        notify(
                          'ブラウザに下書きを送りました。掲載は HUB で確定します。',
                        );
                      })
                    }
                  >
                    {edit.hub_source
                      ? '派生版の下書きを開く'
                      : 'HUB で下書きを開く'}{' '}
                    <ArrowUpRight />
                  </button>
                  <button
                    disabled={!title || busy}
                    onClick={() =>
                      run(async () => {
                        setDraftLink(
                          await invoke<string>('draft_url', {
                            title,
                            description,
                            source: edit.hub_source || '',
                          }),
                        );
                      })
                    }
                  >
                    別のブラウザ用に下書きURLを表示
                  </button>
                  {draftLink && (
                    <label>
                      ログイン済みのブラウザにコピーしてください。紹介文を含むので共有には使わないでください。
                      <input
                        aria-label="下書きURL"
                        readOnly
                        value={draftLink}
                        onFocus={(e) => e.currentTarget.select()}
                      />
                    </label>
                  )}
                  </details>
                </>
              )}
            </fieldset>
          </>
        )}
      </main>
      {connections && (
        <McpPanel
          list={list}
          current={project?.path}
          close={() => showConnections(false)}
          agentApi={(op,args)=>invoke(op,args)}
          manage={(op,args)=>invoke(op,args)}
          discover={(probe) => invoke<Connection>('mcp', { probe })}
        />
      )}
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
