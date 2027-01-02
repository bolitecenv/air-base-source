import { useState, useEffect } from 'react';
import type { Mod } from '@air/sdk';
import Product, { type Props } from './Product';
import { propose, type Settings, type Process, type Quote } from './Design';
import { CircuitBoard, PackageSearch, Factory, Cpu, Plus } from 'lucide-react';
import './workspace.css';
import IntentPanel, { type Intent } from './Intent';
type BoardReview = {
  id: string;
  name: string;
  counts: Record<string, number>;
  parts: {
    ref: string;
    value: string;
    footprint: string;
    height?: number;
    dependency?: string;
  }[];
  orders: {
    id: string;
    qty: number;
    subtotal: number | null;
    stock: number | null;
    refs: string[];
  }[];
  stamp: { pins: Record<string, string>; files: Record<string, string> };
  findings: { kind: string; reference: string; message: string }[];
  scenarios: { id: string; file: string; valid: boolean }[];
};
type WorkspaceProps = Props & {
  modules: Mod[];
  dirty: boolean;
  intent?: Intent;
  review: () => Promise<{ boards: BoardReview[]; intent?: Intent }>;
  connect: (m: Mod[]) => void;
  launch: (m: Mod, simulate?: boolean) => void;
};
const panes = ['構成と変更', '調達・代替品', '製造準備', 'FW・仮想試験'];
const outputs = {
  gerber: ['Gerber ZIP', /\.zip$/i],
  assembly: ['実装 BOM', /\.csv$/i],
  cpl: ['実装座標 CPL', /\.csv$/i],
  excluded: ['実装除外表', /\.csv$/i],
  print: ['造形 3MF', /\.3mf$/i],
  firmware: ['ファームウェア', /\.bin$/i],
  scenario: ['VP シナリオ', /(?:scenario|air-sim|sync)\.json$/i],
} as const;
type Role = keyof typeof outputs;
const number = (str: string) => (str === '' ? undefined : Math.max(0, +str));
export default function Workspace(props: WorkspaceProps) {
  const { files, settings, configure, modules } = props;
  const [focusRequest, focusPart] = useState<{ ref: string }>();
  const [affected, impacts] = useState<string[]>();
  const primary = settings || propose(files),
    { boards = [], ...first } = primary;
  const all = [{ ...first, id: 'main' }, ...boards];
  const [id, select] = useState('main'),
    [tab, go] = useState(0),
    [response, set] = useState<BoardReview[]>([]),
    [error, fail] = useState(''),
    [busy, wait] = useState(false),
    [query, search] = useState(''),
    [pin, setPin] = useState(''),
    [symbol, setSymbol] = useState(''),
    [remove, confirm] = useState(false);
  const active = all.find((x) => x.id === id) || all[0],
    plan = active.plan || {},
    batch = response.find((x) => x.id === active.id);
  const change = (next: Settings) =>
    configure(
      active.id === 'main'
        ? { ...next, id: 'main', boards }
        : {
            ...primary,
            boards: boards.map((x) => (x.id === id ? { ...next, id } : x)),
          },
    );
  const update = (data: Partial<Process>) =>
    change({ ...active, plan: { ...plan, ...data } });
  const switchBoard = (key: string) => {
    focusPart(undefined);
    select(key);
    search('');
    setPin('');
    setSymbol('');
    confirm(false);
  };
  useEffect(() => {
    if (!settings) return;
    let alive = true;
    wait(true);
    fail('');
    const t = setTimeout(() => {
      props
        .review()
        .then((data) => {
          if (alive) {
            set(data?.boards || []);
            impacts(data?.intent?.affected);
          }
        })
        .catch((e) => {
          if (alive) {
            set([]);
            fail(String(e));
          }
        })
        .finally(() => {
          if (alive) wait(false);
        });
    }, 180);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [settings, files, modules]);
  const choose = (role: Role) => (
    <label key={role}>
      {outputs[role][0]}
      <select
        value={plan[role] || ''}
        onChange={(e) => update({ [role]: e.target.value })}
      >
        <option value="">未設定</option>
        {files
          .filter(
            (x) => outputs[role][1].test(x) && !x.endsWith('.air-eda.zip'),
          )
          .map((x) => (
            <option key={x}>{x}</option>
          ))}
      </select>
    </label>
  );
  const archive = modules.find(
    (m) => m.provider === 'air-eda' && m.path === active.files.board,
  );
  const quote = (r: string, q: Quote) =>
    update({ quotes: { ...plan.quotes, [r]: q } });
  function connect() {
    const items = modules.slice();
    const add = (path: string, provider: string, deps: string[]) => {
      const old = items.find(
        (x) =>
          x.path === path &&
          x.provider === provider &&
          (!deps.length ||
            JSON.stringify(x.depends_on) === JSON.stringify(deps)),
      );
      if (old) return old.id;
      const key = 'link-' + crypto.randomUUID().slice(0, 8);
      items.push({ id: key, path, provider, depends_on: deps });
      return key;
    };
    const deps = [add(active.files.board, 'air-eda', [])];
    if (plan.firmware) deps.push(add(plan.firmware, 'code', []));
    add(plan.scenario!, 'air-sim', deps);
    props.connect(items);
  }
  const flags = (kinds: string[]) =>
    batch?.findings
      .filter((i) => kinds.includes(i.kind))
      .map((x, n) => (
        <div key={n} className="flag15">
          <b>{x.reference || '確認'}</b>
          {x.message}
        </div>
      ));
  const pins = batch?.stamp.pins || {};
  const current = pin || Object.keys(pins)[0] || '';
  const other = all.filter((x) => x.id !== active.id);
  return (
    <div className="w15">
      <div className="switch15">
        <label>
          対象の基板
          <select
            value={active.id}
            onChange={(e) => switchBoard(e.target.value)}
          >
            {all.map((x, i) => (
              <option key={x.id} value={x.id}>
                {x.name || '基板 ' + (i + 1)}　/　{x.id}
              </option>
            ))}
          </select>
        </label>
        <button
          disabled={all.length >= 32}
          onClick={() => {
            const key = 'pcb-' + crypto.randomUUID().slice(0, 6);
            configure({
              ...primary,
              boards: [
                ...boards,
                {
                  id: key,
                  name: '基板 ' + (all.length + 1),
                  files: {
                    ...primary.files,
                    board: '',
                    step: '',
                    mech: '',
                    bom: '',
                  },
                  offset: [0, 0, 0],
                  rules: {},
                },
              ],
            });
            switchBoard(key);
            go(0);
          }}
        >
          <Plus />
          基板を追加
        </button>
        {active.id !== 'main' && (
          <button
            onClick={() => {
              if (!remove) {
                confirm(true);
                return;
              }
              configure({ ...primary, boards: other.slice(1) });
              switchBoard('main');
            }}
          >
            {remove ? '設定だけを削除する' : '構成から外す'}
          </button>
        )}
        <span>
          {busy
            ? '照合中…'
            : batch
              ? batch.counts.pcb + ' 点を照合'
              : '設計元を設定'}
        </span>
      </div>
      <nav>
        {panes.map((name, i) => {
          const Icon = [CircuitBoard, PackageSearch, Factory, Cpu][i];
          return (
            <button
              key={name}
              aria-pressed={i === tab}
              onClick={() => go(i)}
              disabled={!settings && i !== 0}
            >
              <Icon />
              {name}
            </button>
          );
        })}
      </nav>
      {props.intent && (
        <IntentPanel
          data={props.intent}
          applied={primary.intentHash}
          affected={affected}
          jump={(board, ref) => {
            switchBoard(board);
            go(0);
            focusPart({ ref });
          }}
          apply={() => {
            const proposal = props.intent!.proposal;
            const merge = (b: Settings) => {
              const old = all.find((x) => x.id === b.id);
              return { ...b, plan: old?.plan, baseline: old?.baseline };
            };
            configure({
              ...merge(proposal),
              boards: proposal.boards?.map(merge),
            });
            switchBoard('main');
            go(0);
          }}
        />
      )}
      {error && <p role="alert">{error}</p>}
      {tab === 0 && (
        <>
          {all.length > 1 && (
            <div className="board15">
              <label>
                基板名
                <input
                  value={active.name || ''}
                  placeholder={active.id}
                  onChange={(e) => change({ ...active, name: e.target.value })}
                />
              </label>
              <p>
                青は別の基板です。選択した基板と筐体・他の基板との交差を確認します。設定は保存後に共有できます。
              </p>
            </div>
          )}
          <Product
            {...props}
            key={active.id}
            focusRequest={focusRequest}
            sourceStamp={
              props.intent?.digest === primary.intentHash
                ? props.intent?.evidence
                : undefined
            }
            settings={settings ? active : undefined}
            configure={(next) => {
              const different = ['files', 'offset', 'rotation', 'rules'].some(
                (k) =>
                  JSON.stringify(next[k as keyof Settings]) !==
                  JSON.stringify(active[k as keyof Settings]),
              );
              change(
                different && props.intent
                  ? { ...next, verified: {}, overrides: true }
                  : next,
              );
            }}
            peers={other.map((x) => ({
              ...x,
              name: (x.name || '基板') + ' [' + x.id + ']',
            }))}
          />
        </>
      )}
      {batch && tab === 1 && (
        <>
          <h2>調達候補を比較</h2>
          <p>
            この基板の実装位置ごとに見積を入力します。同じ調達先・型番の必要数をまとめます。価格は円、在庫と納期は手入力の参考値です。
          </p>
          <div className="board15">
            <label>
              必要な基板数
              <input
                type="number"
                min="1"
                max="1000000"
                value={plan.units || 1}
                onChange={(e) =>
                  update({
                    units: Math.max(
                      1,
                      Math.min(1e6, Math.trunc(+e.target.value)),
                    ),
                  })
                }
              />
            </label>
            <label>
              部品を検索
              <input
                value={query}
                placeholder="J1、型番、定数"
                onChange={(e) => search(e.target.value)}
              />
            </label>
          </div>
          <div className="tot15">
            見積済み小計　¥
            {batch.orders
              .reduce((n, x) => n + (x.subtotal ?? 0), 0)
              .toLocaleString()}
            　／　単価未入力{' '}
            {
              batch.parts.filter((x) => plan.quotes?.[x.ref]?.yen == null)
                .length
            }{' '}
            点
          </div>
          {batch.orders.map((o) => (
            <p key={o.id}>
              {o.id}　{o.refs.join('、')}　必要 {o.qty} 個　
              {o.stock == null ? '在庫未確認' : '在庫 ' + o.stock}　
              {o.subtotal == null
                ? '金額未定'
                : '¥' + o.subtotal.toLocaleString()}
            </p>
          ))}
          {flags(['supply', 'bom'])}
          {batch.parts
            .filter((p) =>
              [p.ref, p.value, p.footprint, plan.quotes?.[p.ref]?.mpn]
                .join(' ')
                .toLowerCase()
                .includes(query.toLowerCase()),
            )
            .map((p) => {
              const q = plan.quotes?.[p.ref] || {};
              return (
                <details key={id + p.ref}>
                  <summary>
                    {p.ref}　{p.value}　{q.mpn || q.supplier || '候補を入力'}
                  </summary>
                  <p>
                    {p.footprint}　
                    {p.height != null ? '高さ ' + p.height + ' mm' : ''}　
                    {p.dependency}
                  </p>
                  <div className="form15">
                    {(
                      [
                        'supplier',
                        'mpn',
                        'footprint',
                        'height',
                        'yen',
                        'stock',
                        'lead',
                        'spare',
                      ] as const
                    ).map((k, i) => (
                      <label key={k}>
                        {
                          [
                            '調達先',
                            '代替型番',
                            '候補フットプリント',
                            '高さ mm',
                            '単価 円',
                            '在庫数',
                            '納期 日',
                            '予備数',
                          ][i]
                        }
                        <input
                          value={q[k] ?? ''}
                          type={i < 3 ? 'text' : 'number'}
                          min={0}
                          step={i === 3 ? 0.1 : 1}
                          onChange={(e) =>
                            quote(p.ref, {
                              ...q,
                              [k]:
                                i < 3
                                  ? e.target.value
                                  : i === 3
                                    ? number(e.target.value)
                                    : e.target.value === ''
                                      ? undefined
                                      : Math.max(
                                          0,
                                          Math.trunc(+e.target.value),
                                        ),
                            })
                          }
                        />
                      </label>
                    ))}
                  </div>
                  <button
                    onClick={() => {
                      const quotes = { ...plan.quotes };
                      delete quotes[p.ref];
                      update({ quotes });
                    }}
                  >
                    候補を解除
                  </button>
                </details>
              );
            })}
        </>
      )}
      {batch && tab === 2 && (
        <>
          <h2>製造用の出力を照合</h2>
          <p>
            設計との対応を基板ごとに確認します。登録したファイルを読み取るだけで、発注や製造承認は行いません。
          </p>
          <div className="form15">
            {(['gerber', 'assembly', 'cpl', 'excluded', 'print'] as Role[]).map(
              choose,
            )}
          </div>
          <button
            onClick={() => {
              const found: Partial<Process> = {};
              for (const [k, re] of Object.entries({
                gerber: /gerber.*\.zip$/i,
                assembly: /(jlcpcb|assembly).*bom.*csv$/i,
                cpl: /cpl.*csv$/i,
                excluded: /excluded.*csv$/i,
                print: /\.3mf$/i,
              })) {
                const candidates = files.filter((x) => re.test(x));
                if (candidates.length === 1 && !plan[k as Role])
                  found[k as Role] = candidates[0];
              }
              update(found);
            }}
          >
            候補が1つの項目を補完
          </button>
          <div className="tot15">
            基板 {batch.counts.pcb}　実装 BOM {batch.counts.assembly}　CPL{' '}
            {batch.counts.cpl}　除外 {batch.counts.excluded}
          </div>
          {flags(['production', 'baseline', 'change', 'mechanical', 'bom'])}
          {!busy &&
            !batch.findings.some((x) =>
              [
                'production',
                'bom',
                'change',
                'baseline',
                'mechanical',
              ].includes(x.kind),
            ) && (
              <p>
                設定した照合項目に差異はありません。DRC・実装方向・加工条件は別途確認してください。
              </p>
            )}
        </>
      )}
      {batch && tab === 3 && (
        <>
          <h2>信号と Virtual Platform</h2>
          <p>
            回路図の端子にファームウェアのシンボル名と期待する信号を紐づけます。コードやバイナリの自動解析は行いません。
          </p>
          <div className="form15">
            <label>
              端子
              <select value={current} onChange={(e) => setPin(e.target.value)}>
                {Object.entries(pins)
                  .sort()
                  .map(([k, v]) => (
                    <option key={k} value={k}>
                      {k}　{v}
                    </option>
                  ))}
              </select>
            </label>
            <label>
              FW シンボル
              <input
                value={symbol}
                onChange={(e) => setSymbol(e.target.value)}
                placeholder="例　UART_TX"
              />
            </label>
          </div>
          <button
            disabled={!current || !symbol.trim() || !pins[current] || busy}
            onClick={() => {
              update({
                bindings: [
                  ...(plan.bindings || []).filter(
                    (x) => x.symbol !== symbol.trim(),
                  ),
                  { pin: current, net: pins[current], symbol: symbol.trim() },
                ],
              });
              setSymbol('');
            }}
          >
            対応を登録
          </button>
          {plan.bindings?.map((b) => (
            <div className="switch15" key={b.symbol}>
              {b.symbol}　{b.pin}　期待 {b.net} ／ 現在{' '}
              {pins[b.pin] || '未検出'}
              <button
                onClick={() =>
                  update({ bindings: plan.bindings?.filter((x) => x !== b) })
                }
              >
                解除
              </button>
            </div>
          ))}
          <h3>シナリオの実行</h3>
          <div className="form15">
            {archive && (
              <button
                disabled={props.dirty}
                onClick={() => props.launch(archive, true)}
              >
                基板を VP で解析
              </button>
            )}
            {choose('firmware')}
            {choose('scenario')}
          </div>
          {!plan.scenario && (
            <p>
              シナリオ未設定。設計データに対応する VP シナリオと、必要に応じて
              .bin を用意してください。
            </p>
          )}
          <button
            disabled={!plan.scenario || !active.files.board}
            onClick={connect}
          >
            この基板に入力を紐づける
          </button>
          {batch.scenarios.map((v) => (
            <div key={v.id} className="switch15">
              {v.file}　{v.valid ? '入力あり' : '入力不足'}
              <button
                disabled={props.dirty || !v.valid}
                onClick={() =>
                  props.launch(modules.find((m) => m.id === v.id)!)
                }
              >
                VP で実行
              </button>
            </div>
          ))}
          {flags(['firmware', 'baseline'])}
        </>
      )}
      {batch && tab >= 2 && (
        <div className="stamp15">
          <p>
            現在の設計と出力を差分比較の基準にします。確認事項は解決扱いになりません。更新後は右上で保存してください。
          </p>
          <button
            disabled={busy || !batch.counts.pcb}
            onClick={() => update({ stamp: batch.stamp })}
          >
            製造・信号の比較基準を設定
          </button>
        </div>
      )}
    </div>
  );
}
