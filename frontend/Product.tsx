import { useEffect, useMemo, useState, lazy, Suspense } from 'react';
import { SlidersHorizontal, ArrowUpRight } from 'lucide-react';
import {
  gather,
  world,
  assess,
  keys,
  labels,
  patterns,
  propose,
  targetFor,
  type Settings,
  type Input,
  type Issue,
  type XYZ,
} from './Design';
import './product.css';
const AssemblyView = lazy(() => import('./AssemblyView'));
export type Props = {
  peers?: Settings[];
  sourceStamp?: string;
  focusRequest?: { ref: string };
  files: string[];
  settings?: Settings;
  read: (file: string) => Promise<any>;
  configure: (c: Settings) => void;
  open: (path: string) => void;
  go: (i: number) => void;
};
const zero: XYZ = [0, 0, 0];
export default function Product({
  files,
  peers = [],
  focusRequest,
  sourceStamp,
  settings,
  read,
  configure,
  open,
  go,
}: Props) {
  const cfg = useMemo(() => settings || propose(files), [settings, files]);
  const [info, set] = useState<Input>(),
    [focus, select] = useState('J1'),
    [hits, report] = useState<Issue[]>([]),
    [setup, toggle] = useState(
      !settings?.files.board || !!settings.recognition?.unplaced,
    ),
    [confirm, ask] = useState(false),
    [filter, find] = useState(''),
    [category, choose] = useState('すべて');
  const authored = cfg.recognition?.source === 'air-design.json';
  useEffect(() => {
    if (focusRequest) {
      select(focusRequest.ref);
      find('');
    }
  }, [focusRequest]);
  const [error, fail] = useState('');
  useEffect(() => {
    let live = true;
    set(undefined);
    report([]);

    fail('');
    gather(read, cfg.files)
      .then((v) => {
        if (live) set(v);
      })
      .catch((e) => {
        if (live) fail(String(e));
      });
    return () => {
      live = false;
    };
  }, [JSON.stringify(cfg.files), files]);

  const auto = cfg.recognition;
  const inferred = Object.entries(cfg.rules).filter(([, r]) => r.feature);
  const result = useMemo(() => info && assess(info, cfg), [info, cfg]);
  const ref = result?.refs.includes(focus) ? focus : result?.refs[0] || '';
  const geo = result?.geo.get(ref),
    rule = Object.hasOwn(cfg.rules, ref) ? cfg.rules[ref] : undefined;
  const origin =
    info?.mech?.holes.find((h) => h.mounting && h.refdes === ref)?.center ||
    geo?.origin;
  const pick = (v: string) => {
    select(v);
    find('');
  };
  const list = [...hits, ...(result?.issues || [])];
  const peerKey = JSON.stringify(
    peers.map((x) => [
      x.recognition?.unplaced,
      x.id,
      x.name,
      x.files,
      x.rotation,
      x.offset,
    ]),
  );
  const [neighbors, setNeighbors] = useState<
    { id: string; cfg: Settings; input: Input }[]
  >([]);
  useEffect(() => {
    let live = true;
    setNeighbors([]);
    Promise.all(
      peers
        .filter(
          (b) =>
            !b.recognition?.unplaced &&
            (!auto || !b.recognition || b.files.cad === cfg.files.cad),
        )
        .map(async (board) => ({
          id: board.name || board.id || 'main',
          cfg: board,
          input: await gather(read, {
            board: '',
            mech: board.files.mech,
            bom: '',
            step: board.files.step,
            shell: '',
            cad: '',
          }),
        })),
    ).then((b) => {
      if (live) setNeighbors(b);
    });
    return () => {
      live = false;
    };
  }, [peerKey, files, cfg.files.cad, !!auto]);
  const group = (i: Issue) =>
    i.level === 'change'
      ? '設計差分'
      : i.title.includes('BOM')
        ? '部品表'
        : '機構・回路';
  const shown = list.filter(
    (i) => category === 'すべて' || group(i) === category,
  );
  const refs =
    result?.refs.filter((r) =>
      (r + ' ' + targetFor(r) + ' ' + (result.sch.get(r)?.value || ''))
        .toLowerCase()
        .includes(filter.toLowerCase()),
    ) || [];
  const value = result?.sch.get(ref)?.value;
  const putRule = (d: Partial<NonNullable<typeof rule>>) => {
    if (!origin) return;
    configure({
      ...cfg,
      rules: {
        ...cfg.rules,
        [ref]: {
          target: targetFor(ref),
          axis: 'xy',
          at: world(origin, cfg),
          tolerance: 0.2,
          ...rule,
          feature: authored ? rule?.feature : undefined,
          evidence: undefined,
          ...d,
        },
      },
    });
  };
  const axis = (v: XYZ, fn: (v: XYZ) => void) =>
    ['X', 'Y', 'Z'].map((s, i) => (
      <label key={i}>
        {s}
        <input
          type="number"
          step="0.1"
          value={v[i]}
          onChange={(e) => {
            const a: XYZ = [...v];
            a[i] = Number(e.target.value);
            fn(a);
          }}
        />
      </label>
    ));
  return (
    <div className="p11">
      <div className="p11bar">
        <h2>製品概要</h2>
        <span>{cfg.files.board.split('/').pop() || '基板未選択'}</span>
        <button aria-expanded={setup} onClick={() => toggle(!setup)}>
          <SlidersHorizontal />
          設計元と位置合わせ
        </button>
      </div>
      {auto && (
        <section className="auto20">
          <details>
            <summary>
              {auto.source}　/　
              {auto.unplaced
                ? '位置合わせが必要です'
                : '原点 ' +
                  cfg.offset.map((n) => Number(n.toFixed(3))).join(' , ') +
                  ' mm'}
              　/　{authored ? '記録した依存先' : '依存候補'} {inferred.length}{' '}
              件
            </summary>
            <p>
              登録時の照合結果　{auto.instance}
              　項目を選ぶと対応する部品を表示します。
              {authored
                ? '編集内容は PDM に保存します。元の宣言は変更しません。'
                : '許容ずれの初期値 0.2 mm は設計に合わせて調整してください。'}
            </p>
            <div>
              {inferred.map(([r, link]) => (
                <button
                  key={r}
                  onClick={() => pick(r)}
                  aria-pressed={ref === r}
                >
                  {r}　{link.feature}
                </button>
              ))}
            </div>
          </details>
          {cfg.overrides && (
            <p role="note">
              PDM で調整した値を表示中です。設計者の記録とは別に保存されます。
            </p>
          )}
          {Array.isArray(auto.notes) &&
            auto.notes.map((note, i) => (
              <p role="note" key={i}>
                {note}
              </p>
            ))}
        </section>
      )}
      {setup && (
        <section className="src11">
          <p>
            {settings
              ? '変更後は右上の保存で確定します。'
              : '自動検出した候補です。現行版を選び、基板原点を筐体座標で指定してください。'}
          </p>
          <div className="sel11">
            {keys.map((k) => (
              <label key={k}>
                {labels[k]}
                <select
                  value={cfg.files[k]}
                  onChange={(e) =>
                    configure({
                      ...cfg,
                      files: { ...cfg.files, [k]: e.target.value },
                    })
                  }
                >
                  <option value="">未設定</option>
                  {files
                    .filter((p) => patterns[k].test(p))
                    .map((p) => (
                      <option key={p}>{p}</option>
                    ))}
                </select>
              </label>
            ))}
          </div>
          <div className="axes11">
            基板原点 (mm)
            {axis(cfg.offset, (offset) => configure({ ...cfg, offset }))}
          </div>
          <div className="axes11">
            基板の回転 (度)
            {axis(cfg.rotation || zero, (rotation) =>
              configure({ ...cfg, rotation }),
            )}
            <button
              onClick={() => {
                configure(
                  auto?.unplaced ? { ...cfg, recognition: undefined } : cfg,
                );
                toggle(false);
              }}
            >
              この構成を使用
            </button>
          </div>
        </section>
      )}
      {!settings && !setup && (
        <p>現在は候補のプレビューです。設計元を指定してください。</p>
      )}
      {error && <p role="alert">{error}</p>}
      {!info && !error && <p>設計資料を読み込んでいます…</p>}
      {info && result && (
        <>
          <div className="workspace11">
            <div>
              {auto?.unplaced ? (
                <p>
                  配置未確定のため干渉判定を保留しています。「設計元と位置合わせ」で配置を指定し、「この構成を使用」を押してください。
                </p>
              ) : info.step || info.shell ? (
                <Suspense fallback={<p>形状を準備中…</p>}>
                  <AssemblyView
                    input={info}
                    offset={cfg.offset}
                    focus={ref}
                    pick={pick}
                    report={report}
                    rotation={cfg.rotation || zero}
                    peers={neighbors}
                  />
                </Suspense>
              ) : (
                <div className="empty11">
                  基板または筐体の STEP を選択すると、ここに表示されます。
                </div>
              )}
              <div className="facts11">
                <span>
                  基板{' '}
                  <b>
                    {result.size.every(Number.isFinite)
                      ? result.size.map((v) => +v.toFixed(2)).join(' × ') +
                        ' mm'
                      : '未設定'}
                  </b>
                </span>
                <span>
                  配置 <b>{result.pcb.size} 点</b>
                </span>
                <span>
                  BOM <b>{result.bom.size} 点</b>
                </span>
                <span>
                  取付穴{' '}
                  <b>
                    {info.mech?.holes.filter((h) => h.mounting).length ?? '—'}{' '}
                    箇所
                  </b>
                </span>
              </div>
              {info.cad && (
                <details className="cadInfo11">
                  <summary>
                    筐体の設計条件　{info.cad.params.W} × {info.cad.params.L}
                    　／　{info.cad.features.length} 工程
                  </summary>
                  <p>
                    {Object.entries(info.cad.params)
                      .map(([k, v]) => k + ' = ' + v)
                      .join('、')}
                  </p>
                  <p>{info.cad.features.join(' · ')}</p>
                </details>
              )}
              <div className="links11">
                <button
                  disabled={!cfg.files.board}
                  onClick={() => open(cfg.files.board)}
                >
                  AIR EDA <ArrowUpRight />
                </button>
                <button
                  disabled={!cfg.files.cad}
                  onClick={() => open(cfg.files.cad)}
                >
                  SolidCraft <ArrowUpRight />
                </button>
                <button onClick={() => go(1)}>調達用 BOM</button>
              </div>
            </div>
            <section className="inspect11">
              <div className="inspectHead11">
                <h3>部品と依存先</h3>
                <input
                  aria-label="部品を絞る"
                  placeholder="検索"
                  value={filter}
                  onChange={(e) => find(e.target.value)}
                />
              </div>
              <select
                aria-label="部品を選択"
                value={refs.includes(ref) ? ref : ''}
                onChange={(e) => pick(e.target.value)}
              >
                <option value="" disabled>
                  {refs.length} 件から選択
                </option>
                {refs.map((r) => (
                  <option key={r} value={r}>
                    {r}
                    {'　'}
                    {result.sch.get(r)?.value ||
                      result.geo.get(r)?.footprint ||
                      '基板未配置'}
                  </option>
                ))}
              </select>
              {ref && (
                <>
                  <h3>
                    {ref}　{value}
                  </h3>
                  <div className="rel11">
                    {rule?.target || targetFor(ref)}
                    <small>
                      {rule?.feature
                        ? authored
                          ? '設計者指定'
                          : '自動候補'
                        : rule
                          ? '設定済み'
                          : '推定'}
                    </small>
                  </div>
                  {rule?.feature && (
                    <p className="evidence20">
                      {rule.feature}
                      <br />
                      {rule.evidence}
                    </p>
                  )}
                  {!geo && result.bom.has(ref) && (
                    <p>設計BOM　{result.bom.get(ref)?.split('|')[0]}</p>
                  )}
                  {geo ? (
                    <p>
                      {origin &&
                        '基板上 ' + origin.slice(0, 2).join(', ') + ' mm　'}
                      　
                      {geo.height_mm != null && '高さ ' + geo.height_mm + ' mm'}
                    </p>
                  ) : (
                    <p>機構データに該当する部品がありません。</p>
                  )}
                  {rule && (
                    <p>
                      {rule.axis.toUpperCase()} 方向の許容ずれ {rule.tolerance}{' '}
                      mm{rule.width ? '　開口幅 ' + rule.width + ' mm' : ''}
                    </p>
                  )}
                  {authored && rule && sourceStamp && !auto?.unplaced && (
                    <button
                      aria-pressed={cfg.verified?.[ref] === sourceStamp}
                      onClick={() =>
                        configure({
                          ...cfg,
                          verified: {
                            ...cfg.verified,
                            [ref]:
                              cfg.verified?.[ref] === sourceStamp
                                ? ''
                                : sourceStamp,
                          },
                        })
                      }
                    >
                      {cfg.verified?.[ref] === sourceStamp
                        ? '位置確認済み · 取り消す'
                        : 'この部品の位置を確認済みにする'}
                    </button>
                  )}
                  {origin && (
                    <details key={ref}>
                      <summary>依存先と許容値を編集</summary>
                      <label>
                        確認先
                        <input
                          value={rule?.target ?? targetFor(ref)}
                          onChange={(e) => putRule({ target: e.target.value })}
                        />
                      </label>
                      <div className="axes11">
                        <label>
                          照合軸
                          <select
                            value={rule?.axis || 'xy'}
                            onChange={(e) =>
                              putRule({
                                axis: e.target.value as
                                  'x' | 'y' | 'xy' | 'z' | 'xyz',
                              })
                            }
                          >
                            <option value="xy">XY</option>
                            <option value="z">Z</option>
                            <option value="xyz">XYZ</option>
                            <option value="x">X</option>
                            <option value="y">Y</option>
                          </select>
                        </label>
                        <label>
                          許容 mm
                          <input
                            type="number"
                            min="0"
                            step=".05"
                            value={rule?.tolerance ?? 0.2}
                            onChange={(e) =>
                              putRule({
                                tolerance: Math.max(0, +e.target.value),
                              })
                            }
                          />
                        </label>
                      </div>
                      <div className="axes11">
                        {[0, 1, 2].map((i) => (
                          <label key={i}>
                            基準{'XYZ'[i]}
                            <input
                              type="number"
                              step=".1"
                              value={rule?.at[i] ?? world(origin, cfg)[i]}
                              onChange={(e) => {
                                const at =
                                  rule?.at.slice() || world(origin, cfg);
                                at[i] = +e.target.value;
                                putRule({ at });
                              }}
                            />
                          </label>
                        ))}
                      </div>
                      <button
                        onClick={() => {
                          const rules = { ...cfg.rules };
                          delete rules[ref];
                          rule ? configure({ ...cfg, rules }) : putRule({});
                        }}
                      >
                        {rule ? '依存設定を解除' : '現在位置を基準にする'}
                      </button>
                    </details>
                  )}
                  {geo?.lock_reason && <p>固定理由　{geo.lock_reason}</p>}
                  <p>
                    変更後に設計ファイルを再出力し、再読込すると比較基準との差が表示されます。
                  </p>
                </>
              )}
            </section>
          </div>
          <section className="issues11">
            <div className="p11bar">
              <h2>
                {'確認すること'}　{'（'}
                {list.length}件）
              </h2>
              <button
                disabled={!settings || !result.pcb.size || !!info.errors.length}
                onClick={() => ask(!confirm)}
              >
                {cfg.baseline ? '比較基準を更新' : '比較基準を作成'}
              </button>
            </div>
            {confirm && (
              <div className="notice">
                現状を次の差分比較に使います。問題の承認にはなりません。
                <button
                  disabled={!settings}
                  onClick={() => {
                    configure({ ...cfg, baseline: result.now });
                    ask(false);
                  }}
                >
                  基準に設定して保存待ちにする
                </button>
              </div>
            )}
            <p>
              {cfg.baseline
                ? '保存された基準との差分と現在の不整合を表示します。'
                : '比較基準を作ると次回から値・位置・形状などの変更を追跡できます。'}{' '}
              交差は近似メッシュによる候補です。製造可否の判定には使えません。
            </p>
            <div className="links11">
              {['すべて', '設計差分', '機構・回路', '部品表'].map((k) => (
                <button
                  key={k}
                  aria-pressed={category === k}
                  onClick={() => choose(k)}
                >
                  {k}{' '}
                  {k === 'すべて'
                    ? list.length
                    : list.filter((i) => group(i) === k).length}
                </button>
              ))}
            </div>
            {shown.slice(0, 200).map((i, n) => (
              <button
                key={n}
                className={'item11 ' + i.level}
                disabled={!result.refs.includes(i.ref)}
                onClick={() => {
                  pick(i.ref);
                  window.scrollTo({ top: 0, behavior: 'smooth' });
                }}
              >
                <b>{i.ref}</b>
                <strong>{i.title}</strong>
                <span>{i.detail}</span>
              </button>
            ))}
            {!shown.length && <p>この分類に該当する指摘はありません。</p>}
            {shown.length > 200 && <p>先頭200件を表示中です。</p>}
          </section>
        </>
      )}
    </div>
  );
}
