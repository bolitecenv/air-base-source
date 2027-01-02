import { asset, Preview, type Asset } from './ReleaseAsset';
import { useState, useEffect, useRef } from 'react';
import type { Part } from '@air/sdk';
import {
  boardData,
  digest,
  manifest,
  repository,
  validateView,
  systemBom,
  productBom,
  type Board,
  type Pin,
  type Row,
} from '@air/sdk/publication';
import { GitBranch, ShieldCheck, ArrowUpRight } from 'lucide-react';
type Source = { id: string; name: string };
type Target = {
  repo: string;
  login: string;
  head: string;
  branch: string;
  permission: string;
  entries: null | { name: string; mode: number }[];
};
type Candidate = {
  b: Board;
  raw?: string;
  view: any;
  enabled: boolean;
  include: boolean;
};
type Item = {
  path: string;
  kind: string;
  raw: string;
  hash: string;
  before?: string;
  size: number;
};
type Receipt = { pin: Pin; url: string };
type Props = {
  ticket?: string;
  initialSlug: string;
  remote?: string;
  projects: Source[];
  parts: Part[];
  suggested: string[];
  invoke: <T>(op: string, args?: Record<string, unknown>) => Promise<T>;
};
const encode = (s: string) => new TextEncoder().encode(s);
const hash = (s: string) => digest(encode(s).buffer);
const print = (data: unknown) => JSON.stringify(data, null, 2) + '\n';
const clean = (s: string) =>
  s
    .trim()
    .replace(/^https:\/\/github.com\//, '')
    .replace(/\/$/, '')
    .replace(/\.git$/, '');
async function read(repo: string, head: string, path: string, binary = false) {
  const r = await fetch(
    'https://raw.githubusercontent.com/' +
      repository(repo) +
      '/' +
      head +
      '/docs/air-base-hub/' +
      path,
    {
      credentials: 'omit',
      redirect: 'error',
      signal: AbortSignal.timeout(20000),
    },
  );
  if (!r.ok || !r.body)
    throw Error('GitHub から取得できません。少し待って再確認してください。');
  const reader = r.body.getReader(),
    decoder = new TextDecoder('utf-8', { fatal: true });
  let raw = '',
    n = 0;
  for (;;) {
    const part = await reader.read();
    if (part.done) break;
    n += part.value.length;
    if (n > 8388608) {
      await reader.cancel();
      throw Error('8 MiB を超えています');
    }
    if (binary) {
      for (let i = 0; i < part.value.length; i += 8192)
        raw += String.fromCharCode(...part.value.subarray(i, i + 8192));
    } else raw += decoder.decode(part.value, { stream: true });
  }
  return binary ? btoa(raw) : raw + decoder.decode();
}
async function existing(repo: string, head: string) {
  const raw = await read(repo, head, 'design.json');
  const boards = manifest(JSON.parse(raw)).boards;
  const pin = { repo, commit: head, digest: await hash(raw) };
  const result: Candidate[] = [];
  for (const b of boards)
    result.push({
      b,
      view: await boardData(pin, b),
      include: true,
      enabled: true,
    });
  return { raw, result, pin };
}
function groups(view: any) {
  const rows = new Map<string, Row>();
  for (const mod of Object.values<any>(view.modules))
    for (const c of mod.components) {
      const key = JSON.stringify([c.value, c.footprint_ref]);
      if (!rows.has(key))
        rows.set(key, {
          value: c.value,
          package: c.footprint_ref || '',
          refs: [],
        });
      rows.get(key)!.refs.push(c.refdes);
    }
  return [...rows.values()];
}
function caption(c: Candidate) {
  const x = c.view.board;
  return (
    c.b.sheets +
    ' シート · ' +
    x.parts.length +
    ' 部品 · ' +
    x.traces.length +
    ' 配線 · ' +
    x.vias.length +
    ' ビア · ' +
    c.b.bom.length +
    ' 品目'
  );
}
function LicenseReview({ view }: { view: any }) {
  const credits = Array.isArray(view.credits) ? view.credits : [];
  const labels = Array.from(
    new Set<string>(
      credits.map((c: any) => String(c?.license || 'ライセンス未記入')),
    ),
  );
  return (
    <p>
      出典 {credits.length} 件　
      {labels.join(' / ') || 'ライセンス記載なし。権利を確認してください。'}
    </p>
  );
}
function Changes({ file }: { file: Item }) {
  if (
    file.before === undefined ||
    file.raw === file.before ||
    file.kind === 'asset'
  )
    return null;
  try {
    const before = JSON.parse(file.before),
      after = JSON.parse(file.raw);
    const metrics = (x: any) =>
      file.kind === 'view'
        ? [
            ['部品', x.board.parts.length],
            ['配線', x.board.traces.length],
            ['ビア', x.board.vias.length],
          ]
        : file.kind === 'manifest'
          ? [
              ['基板', x.boards.map((b: Board) => b.id).join(', ')],
              [
                'BOM 品目',
                x.boards.reduce((n: number, b: Board) => n + b.bom.length, 0),
              ],
            ]
          : [
              ['品目', x.items.length],
              [
                '数量',
                x.items.reduce((n: number, row: any) => n + row.quantity, 0),
              ],
            ];
    const a = metrics(before),
      b = metrics(after);
    return (
      <p>
        変更前 → 変更後　
        {a
          .map(([key, value], i) => key + ' ' + value + ' → ' + b[i][1])
          .join('　')}
      </p>
    );
  } catch {
    return <p>旧版の形式を認識できません。変更前の内容を確認してください。</p>;
  }
}
export default function PublishGit({
  ticket,
  initialSlug,
  remote,
  projects,
  parts,
  suggested,
  invoke,
}: Props) {
  const [slug, setSlug] = useState(initialSlug),
    [repo, setRepo] = useState(clean(remote || '')),
    [create, setCreate] = useState(false);
  const [dest, setDest] = useState<Target>(),
    [old, original] = useState(''),
    [boards, update] = useState<Candidate[]>([]);
  const [id, choose] = useState(''),
    [key, identifier] = useState(''),
    [label, name] = useState('');
  const [columns, columnsTo] = useState({
      value: true,
      package: true,
      lcsc: false,
    }),
    [system, unify] = useState(true),
    [product, includeParts] = useState(false);
  const [files, stage] = useState<Item[]>(),
    [approved, accept] = useState<Record<string, string>>({}),
    [rights, agree] = useState(false),
    [index, pick] = useState(0);
  const [busy, working] = useState(false),
    [message, report] = useState(''),
    [done, receipt] = useState<Receipt>(),
    [commit, saved] = useState('');
  const [assets, setAssets] = useState<Asset[]>([]);
  const [edited, edit] = useState(false);
  const active = boards.filter((c) => c.enabled);
  function reset() {
    stage(undefined);
    accept({});
    agree(false);
    receipt(undefined);
    saved('');
    report('');
    pick(0);
  }
  function disconnect() {
    reset();
    setAssets([]);
    setDest(undefined);
    update([]);
    original('');
    edit(false);
    unify(true);
    includeParts(false);
  }
  const section = useRef<HTMLElement>(null);
  const started = useRef(false);
  const sent = useRef(false);
  const ack = (state: string) => {
    if (ticket && !sent.current) {
      sent.current = true;
      void invoke('approval_receipt', {
        nonce: ticket,
        result: {
          state,
          commit: dest?.head,
          changes: files?.filter((f) => f.before !== f.raw).length,
          boards: boards.length,
        },
      });
    }
  };
  useEffect(() => {
    if (!ticket || started.current) return;
    started.current = true;
    if (!initialSlug) {
      report(
        '掲載済み作品の ID が未設定です。手動で公開先を選択してください。',
      );
      ack('manual_selection');
      return;
    }
    void task(connect);
  }, []);
  useEffect(() => {
    if (!ticket || busy || sent.current) return;
    if (message) {
      ack('error');
      return;
    }
    if (dest && !files) {
      if (!boards.some((c) => c.b.bom.length)) {
        report('公開済みの基板別 BOM がありません。');
        ack('manual_selection');
        return;
      }
      void task(prepare);
    } else if (files && section.current) {
      section.current.scrollIntoView({ block: 'start' });
      ack('approval_ready');
    }
  }, [ticket, busy, dest, files, message]);
  async function task(f: () => Promise<void>) {
    working(true);
    report('');
    try {
      await f();
    } catch (e) {
      report(e instanceof Error ? e.message : String(e));
    } finally {
      working(false);
    }
  }
  async function connect() {
    disconnect();
    const address = repository(
      slug ? clean(await invoke<string>('review_repo', { slug })) : clean(repo),
    );
    const t = await invoke<Target>(create ? 'gh_create' : 'gh_inspect', {
      repo: address,
    });
    setRepo(t.repo);
    if (t.entries?.some((e) => e.name === 'design.json')) {
      const { raw, result } = await existing(t.repo, t.head);
      original(raw);
      update(result);
    } else edit(true);
    setDest(t);
    setCreate(false);
  }
  async function add() {
    if (!/^[\w-]{1,64}$/.test(key) || !label.trim())
      throw Error(
        '基板 ID（半角英数字・ハイフン・下線）と名称を指定してください',
      );
    const view = await invoke<any>('review_export', { id });
    view.name = label.trim();
    const raw = JSON.stringify(view) + '\n';
    const b = {
      id: key,
      file: key + '.view.json',
      name: view.name,
      sheets: view.hierarchy.modules.length,
      sha256: await hash(raw),
      bom: groups(view),
    };
    validateView(view, b);
    reset();
    edit(true);
    update([
      ...boards.filter((c) => c.b.id !== key),
      { b, raw, view, include: true, enabled: true },
    ]);
    choose('');
    identifier('');
    name('');
  }
  function change(i: number, v: Partial<Candidate>) {
    reset();
    edit(true);
    update(boards.map((c, j) => (j === i ? { ...c, ...v } : c)));
  }
  async function prepare() {
    if (!dest) return;
    reset();
    const list: Item[] = [];
    async function put(path: string, kind: string, raw: string) {
      if (list.some((f) => f.path.toLowerCase() === path.toLowerCase()))
        throw Error('重複ファイル ' + path);
      const entry = dest!.entries?.find(
        (e) => e.name.toLowerCase() === path.toLowerCase(),
      );
      if (entry && (entry.name !== path || entry.mode !== 33188))
        throw Error('既存パスと競合 ' + path);
      const before = entry
        ? await read(dest!.repo, dest!.head, path)
        : undefined;
      if (
        before !== raw &&
        /\/users\/|\/home\/|file:|bearer |private key|github_pat_|gh[pousr]_|AKIA|@[a-z0-9.-]*[a-z.]|"(token|password|secret|history|supplier|author|price|cost|stock|memo|unit_price)"\s*:/i.test(
          raw,
        )
      )
        throw Error('個人情報または秘密情報の疑い ' + path);
      const size = encode(raw).length;
      if (size > (kind === 'manifest' ? 524288 : 8388608))
        throw Error('サイズ上限 ' + path);
      list.push({ path, kind, raw, size, hash: await hash(raw), before });
    }
    const bs = active.map((c) => ({
      id: c.b.id,
      name: c.b.name,
      sheets: c.b.sheets,
      file: c.b.file,
      sha256: c.b.sha256,
      bom: !c.include
        ? []
        : !edited
          ? c.b.bom
          : c.b.bom.map((r) => ({
              value: columns.value ? r.value : '',
              package: columns.package ? r.package : '',
              refs: r.refs,
              ...(columns.lcsc && r.lcsc ? { lcsc: r.lcsc } : {}),
            })),
    }));
    manifest({ version: 2, boards: bs });
    if (new Set(bs.map((b) => b.file.toLowerCase())).size !== bs.length)
      throw Error('基板ファイルが重複しています');
    for (const [i, c] of active.entries()) {
      validateView(c.view, bs[i]);
      if (c.raw) await put(c.b.file, 'view', c.raw);
    }
    if (edited)
      await put('design.json', 'manifest', print({ version: 2, boards: bs }));
    if (system) {
      if (!columns.value || !columns.package)
        throw Error('統合には値・パッケージが必要です');
      const bom = systemBom(bs);
      if (!bom.items.length)
        throw Error('基板別 BOM を含めるか統合を解除してください');
      await put('system-bom.json', 'system', print(bom));
    }
    if (product)
      await put('product-bom.json', 'product', print(productBom(parts)));
    for (const x of assets) {
      const entry = dest.entries?.find(
        (e) => e.name.toLowerCase() === x.path.toLowerCase(),
      );
      if (entry && (entry.mode !== 33188 || entry.name !== x.path))
        throw Error('公開パスと競合 ' + x.path);
      list.push({
        ...x,
        before: entry
          ? await read(dest.repo, dest.head, x.path, true)
          : undefined,
      });
    }
    const modified = list.filter((x) => x.raw !== x.before);
    if (
      modified.length > 40 ||
      modified.reduce((n, x) => n + x.size, 0) > 24 * 1024 * 1024
    )
      throw Error('1回に40件・合計24 MiB までです');
    stage(list);
  }
  const pending = files?.filter((f) => f.before !== f.raw) || [];
  const ready = pending.every((f) => approved[f.path] === f.hash);
  async function finish() {
    if (ticket) return;
    if (!dest || !files || !ready) return;
    let head = commit || dest.head;
    if (pending.length && !commit) {
      if (!rights) return;
      head = await invoke<string>('gh_publish', {
        repo: dest.repo,
        target: dest,
        files: pending.map((f) => ({
          path: f.path,
          kind: f.kind,
          hash: f.hash,
          raw: f.raw,
          approved: approved[f.path],
        })),
      });
      saved(head);
    }
    for (const f of files)
      if ((await read(dest.repo, head, f.path, f.kind === 'asset')) !== f.raw)
        throw Error('反映後の照合に失敗 ' + f.path);
    const { pin } = await existing(dest.repo, head);
    const url = await invoke<string>('review_handoff', {
      ...pin,
      slug,
      open: false,
    });
    receipt({ pin, url });
  }
  const f = files?.[index];
  return (
    <div className="publication upload">
      <fieldset disabled={busy || !!ticket}>
        <section>
          <h3>1　GitHub の公開先</h3>
          <div className="pub-line">
            <select
              aria-label="掲載方法"
              value={slug ? 'edit' : create ? 'create' : 'new'}
              onChange={(e) => {
                disconnect();
                setSlug(e.target.value === 'edit' ? initialSlug || ' ' : '');
                setCreate(e.target.value === 'create');
                setRepo('');
              }}
            >
              <option value="edit">既存作品の改訂</option>
              <option value="new">新規作品</option>
              <option value="create">公開リポジトリを作成</option>
            </select>
            {slug ? (
              <input
                aria-label="作品 ID"
                value={slug.trim()}
                placeholder="作品 ID"
                onChange={(e) => {
                  disconnect();
                  setSlug(e.target.value || ' ');
                }}
              />
            ) : (
              <input
                aria-label="GitHub 公開先"
                value={repo}
                placeholder="owner/repo"
                onChange={(e) => {
                  disconnect();
                  setRepo(e.target.value);
                }}
              />
            )}
            <button onClick={() => task(connect)}>
              {create ? '作成を確認' : '接続を確認'}
            </button>
          </div>
          {dest ? (
            <div className="pub-ok">
              <GitBranch size={16} />@{dest.login} · {dest.permission}　{repo} /{' '}
              {dest.branch}　{dest.head.slice(0, 8)}　Public
            </div>
          ) : (
            <p>
              GitHub CLI
              の認証を使用します。公開先と開発リポジトリは分けられます。
            </p>
          )}
        </section>
        {dest && (
          <>
            <section>
              <h3>2　公開する設計資料</h3>
              {boards.map((c, i) => (
                <div className="candidate" key={c.b.id}>
                  <label>
                    <input
                      type="checkbox"
                      checked={c.enabled}
                      onChange={(e) => change(i, { enabled: e.target.checked })}
                    />
                    {c.b.name}　·　{c.b.id}
                  </label>
                  <label>
                    <input
                      type="checkbox"
                      checked={c.include}
                      disabled={!c.enabled}
                      onChange={(e) => change(i, { include: e.target.checked })}
                    />
                    基板別 BOM
                  </label>
                  <details>
                    <summary>
                      {c.raw ? '生成済み' : '公開済み'}　{caption(c)}
                    </summary>
                    <LicenseReview view={c.view} />
                    <table>
                      <tbody>
                        {c.b.bom.map((r, j) => (
                          <tr key={j}>
                            <td>{r.value}</td>
                            <td>{r.package}</td>
                            <td>{r.refs.join(', ')}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                    <textarea
                      readOnly
                      aria-label="閲覧データ"
                      value={print(c.view)}
                    />
                  </details>
                </div>
              ))}
              <details open={!old}>
                <summary>ローカルの AIR EDA から基板を追加・更新</summary>
                <p>
                  同じ基板 ID は置換します。自動生成 BOM
                  は回路部品から集計します。実装対象は確認してください。
                </p>
                <select
                  aria-label="追加する設計"
                  value={id}
                  onChange={(e) => {
                    const v = e.target.value;
                    choose(v);
                    identifier(v);
                    name(projects.find((p) => p.id === v)?.name || '');
                  }}
                >
                  <option value="">設計を選択</option>
                  {projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {suggested.includes(p.id) ? '候補 · ' : ''}
                      {p.id} · {p.name}
                    </option>
                  ))}
                </select>
                <div className="pub-line">
                  <input
                    placeholder="基板 ID"
                    value={key}
                    onChange={(e) => identifier(e.target.value)}
                  />
                  <input
                    placeholder="公開名"
                    value={label}
                    onChange={(e) => name(e.target.value)}
                  />
                  <button disabled={!id} onClick={() => task(add)}>
                    生成して追加
                  </button>
                </div>
              </details>
              <details>
                <summary>
                  3D モデル・写真・説明資料を追加（{assets.length}）
                </summary>
                <p>
                  GLB・PNG・JPEG・WebP・Markdown。非公開の形状やメタデータ、再配布条件も確認してください。
                </p>
                <input
                  aria-label="追加資料"
                  type="file"
                  multiple
                  accept=".png,.jpg,.jpeg,.webp,.glb,.md"
                  onChange={(e) => {
                    const files = Array.from(e.currentTarget.files || []);
                    e.currentTarget.value = '';
                    reset();
                    void task(async () => {
                      const next = [...assets];
                      for (const file of files) {
                        if (
                          next.some(
                            (v) =>
                              v.path.toLowerCase() === file.name.toLowerCase(),
                          )
                        )
                          throw Error('ファイル名が重複しています');
                        next.push(await asset(file));
                      }
                      setAssets(next);
                    });
                  }}
                />
                {assets.map((x) => (
                  <button
                    key={x.path}
                    onClick={() => {
                      reset();
                      setAssets(assets.filter((v) => v !== x));
                    }}
                  >
                    {x.path} を除外
                  </button>
                ))}
              </details>
              <div className="pub-line flags">
                <label>
                  <input
                    type="checkbox"
                    checked={system}
                    onChange={(e) => {
                      reset();
                      unify(e.target.checked);
                    }}
                  />
                  統合 BOM
                </label>
                <label>
                  <input
                    type="checkbox"
                    disabled={!parts.length}
                    checked={product}
                    onChange={(e) => {
                      reset();
                      includeParts(e.target.checked);
                    }}
                  />
                  製品 BOM（ローカル {parts.length} 行）
                </label>
                <details>
                  <summary>基板別 BOM の列を変更</summary>
                  {(['value', 'package', 'lcsc'] as const).map((k) => (
                    <label key={k}>
                      <input
                        type="checkbox"
                        checked={columns[k]}
                        onChange={(e) => {
                          reset();
                          edit(true);
                          columnsTo({ ...columns, [k]: e.target.checked });
                        }}
                      />
                      {k}
                    </label>
                  ))}
                  <p>
                    参照番号は必須。閲覧データ内の値と形状は残ります。価格・在庫・メモ・購入先は除外します。
                  </p>
                </details>
                <button disabled={!active.length} onClick={() => task(prepare)}>
                  公開ファイルを確認
                </button>
              </div>
              <small>
                {edited
                  ? '目録を再生成します。除外した既存ファイルや履歴は削除されません。'
                  : '公開済みの目録と基板を再利用します。新たに選んだ資料のみ送信します。'}
              </small>
            </section>
            {files && (
              <section ref={section}>
                <h3>3　変更内容の承認　·　{pending.length} 件</h3>
                {ticket && (
                  <div className="pub-ok">
                    承認前プレビュー · {dest.head.slice(0, 8)} · {boards.length}{' '}
                    基板 · 未承認・未送信
                  </div>
                )}
                <small>{repo} / docs/air-base-hub/</small>
                {files.map((x, i) => (
                  <button
                    key={x.path}
                    className={'diff ' + (index === i ? 'selected' : '')}
                    onClick={() => pick(i)}
                  >
                    {approved[x.path] ? '✓ ' : ''}
                    {x.before === x.raw
                      ? '変更なし'
                      : x.before === undefined
                        ? '追加'
                        : '更新'}
                    　{x.path}　{x.size.toLocaleString()} B
                  </button>
                ))}
                {f && (
                  <>
                    <Changes file={f} />
                    {f.kind === 'view' && (
                      <LicenseReview view={JSON.parse(f.raw)} />
                    )}
                    {f.kind === 'asset' && (
                      <p>
                        資料の権利情報は自動判定できません。出典と利用条件を確認してください。
                      </p>
                    )}
                    {(f.kind === 'system' || f.kind === 'product') && (
                      <div className="bom-preview">
                        <table>
                          <thead>
                            <tr>
                              <th>部品</th>
                              <th>規格</th>
                              <th>数量</th>
                              <th>基板・参照番号</th>
                            </tr>
                          </thead>
                          <tbody>
                            {JSON.parse(f.raw).items.map(
                              (row: any, i: number) => (
                                <tr key={i}>
                                  <td>{row.value || row.name}</td>
                                  <td>{row.package || row.unit}</td>
                                  <td>{row.quantity}</td>
                                  <td>
                                    {row.boards
                                      ?.map(
                                        (b: any) =>
                                          b.id + ' · ' + b.refs.join(', '),
                                      )
                                      .join(' / ')}
                                  </td>
                                </tr>
                              ),
                            )}
                          </tbody>
                        </table>
                      </div>
                    )}
                    <small>SHA-256　{f.hash}</small>
                    {f.kind === 'asset' ? (
                      <Preview key={f.hash} file={f} />
                    ) : (
                      <textarea
                        key={index}
                        aria-label="送信内容"
                        readOnly
                        value={f.raw}
                      />
                    )}
                    {f.before !== undefined && f.before !== f.raw && (
                      <details>
                        <summary>変更前を表示</summary>
                        {f.kind === 'asset' ? (
                          <Preview file={{ path: f.path, raw: f.before }} />
                        ) : (
                          <textarea readOnly value={f.before} />
                        )}
                      </details>
                    )}
                    {f.before !== f.raw && (
                      <label>
                        <input
                          type="checkbox"
                          disabled={!!commit}
                          checked={approved[f.path] === f.hash}
                          onChange={(e) => {
                            agree(false);
                            accept({
                              ...approved,
                              [f.path]: e.target.checked ? f.hash : '',
                            });
                          }}
                        />
                        {f.path} の内容を承認
                      </label>
                    )}
                  </>
                )}
                {pending.length > 0 && (
                  <>
                    <p>
                      GitHub への反映時点で一般公開され、履歴に残ります。HUB
                      は下書きまでです。
                    </p>
                    <label>
                      <input
                        type="checkbox"
                        disabled={!ready || !!commit}
                        checked={rights}
                        onChange={(e) => agree(e.target.checked)}
                      />
                      機密情報と再配布権を確認し、上記の公開を承認します
                    </label>
                  </>
                )}
                {commit && <p>GitHub 反映済み　{commit}</p>}
                {!ticket && !done && (
                  <button
                    className="submit"
                    disabled={
                      !ready ||
                      (!!pending.length &&
                        (!rights ||
                          !['ADMIN', 'WRITE', 'MAINTAIN'].includes(
                            dest.permission,
                          )))
                    }
                    onClick={() => task(finish)}
                  >
                    <ShieldCheck size={16} />
                    {commit || !pending.length
                      ? '公開版を確認'
                      : 'GitHub にアップロード'}
                  </button>
                )}
              </section>
            )}
            {done && (
              <section>
                <h3>4　AIR BASE HUB</h3>
                <p>
                  コミット {done.pin.commit.slice(0, 8)} を照合しました。HUB
                  で非公開の下書きを保存してください。
                </p>
                <button
                  onClick={() =>
                    task(async () => {
                      await invoke('review_handoff', {
                        ...done.pin,
                        slug,
                        open: true,
                      });
                    })
                  }
                >
                  HUB で下書きを確認 <ArrowUpRight size={14} />
                </button>
                <textarea aria-label="引き継ぎ URL" readOnly value={done.url} />
              </section>
            )}
          </>
        )}
      </fieldset>
      {busy && <p role="status">処理しています…</p>}
      {message && <p role="alert">{message}</p>}
    </div>
  );
}
