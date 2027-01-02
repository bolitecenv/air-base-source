import Papa from 'papaparse';
export type XYZ = [number, number, number];
type Atom = {
  refdes: string;
  value?: string;
  footprint_ref?: string;
  footprint?: string;
  x?: number;
  y?: number;
  rotation?: number;
  layer?: string;
  origin?: number[];
  height_mm?: number;
  body_bounds?: XYZ[];
  lock_reason?: string;
};
type Air = {
  parts: Atom[];
  components: Atom[];
  outline?: unknown;
  routing?: string;
  layers?: number;
};
type Mechanical = {
  schema: string;
  parts: Atom[];
  board: {
    thickness_mm: number;
    outline: { start: number[]; end: number[] }[];
  };
  holes: {
    refdes: string;
    center: number[];
    mounting: boolean;
    diameter_mm: number;
  }[];
  frame: { canvas_units_per_mm: number; units: string };
  step_sha256: string;
  mechanical_fingerprint: string;
};
export type Files = {
  board: string;
  mech: string;
  bom: string;
  step: string;
  shell: string;
  cad: string;
};
export type Rule = {
  feature?: string;
  evidence?: string;
  centerOffset?: number;
  target: string;
  axis: 'x' | 'y' | 'xy' | 'z' | 'xyz';
  at: number[];
  tolerance: number;
  width?: number;
  height?: number;
  z?: number;
};
export type Quote = {
  mpn?: string;
  supplier?: string;
  stock?: number;
  yen?: number;
  height?: number;
  footprint?: string;
  spare?: number;
  lead?: number;
};
export type Process = {
  assembly?: string;
  cpl?: string;
  excluded?: string;
  gerber?: string;
  print?: string;
  firmware?: string;
  scenario?: string;
  units?: number;
  quotes?: Record<string, Quote>;
  bindings?: { pin: string; net: string; symbol: string }[];
  stamp?: unknown;
};
export type Settings = {
  intentHash?: string;
  verified?: Record<string, string>;
  overrides?: boolean;
  recognition?: {
    source: string;
    instance?: string;
    notes: string[];
    unplaced?: boolean;
    cadHash?: string;
    mechanical?: string;
  };
  id?: string;
  name?: string;
  boards?: Settings[];
  rotation?: XYZ;
  plan?: Process;
  files: Files;
  offset: XYZ;
  rules: Record<string, Rule>;
  baseline?: Snapshot;
};
export type Issue = {
  ref: string;
  title: string;
  detail: string;
  level: 'check' | 'conflict' | 'change';
};
type Fields = Record<string, string | number | undefined>;
export type Snapshot = {
  parts: Record<string, Fields>;
  outline: string;
  route?: string;
  mechanical?: string;
  caseHash?: string;
  stepHash?: string;
  bom?: string;
  cad?: string;
  params?: Record<string, string>;
};
export type Input = {
  cad?: { hash: string; params: Record<string, string>; features: string[] };
  air?: Air;
  mech?: Mechanical;
  csv?: string;
  bomHash?: string;
  step?: Uint8Array;
  shell?: Uint8Array;
  stepHash?: string;
  caseHash?: string;
  errors: string[];
};
export const labels: Record<keyof Files, string> = {
  board: '回路・基板',
  mech: '機構データ',
  bom: '設計BOM',
  step: '実装基板 STEP',
  shell: '筐体 STEP',
  cad: '筐体の編集元',
};
export const patterns: Record<keyof Files, RegExp> = {
  board: /\.air-eda\.zip$/i,
  mech: /\.mech\.json$/i,
  bom: /\.csv$/i,
  step: /\.st(e)?p$/i,
  shell: /\.st(e)?p$/i,
  cad: /\.sc$/i,
};
export const keys = Object.keys(labels) as (keyof Files)[];
export function propose(paths: string[]): Settings {
  const pick = (k: keyof Files, preferred: RegExp) => {
    const items = paths
      .filter((p) => patterns[k].test(p))
      .sort((a, b) => b.localeCompare(a, 'en', { numeric: true }));
    return items.find((p) => preferred.test(p)) || items[0] || '';
  };
  const mech = pick('mech', /pcb/i),
    paired = mech.replace(/\.mech\.json$/i, '.step');
  const step = paths.includes(paired) ? paired : pick('step', /pcb|board/i);
  const shell =
    paths
      .filter((p) => p !== step && patterns.shell.test(p))
      .find((p) => /enclosure|case|housing/i.test(p)) || '';
  return {
    files: {
      board: pick('board', /[-_]v\d+\.air-eda/i),
      mech,
      bom: pick('bom', /(^|\/)bom\.csv$/i),
      step,
      shell,
      cad: pick('cad', /enclosure/i),
    },
    offset: [0, 0, 0],
    rules: {},
  };
}
export async function gather(
  read: (p: string) => Promise<any>,
  files: Files,
): Promise<Input> {
  const result: Input = { errors: [] };
  for (const k of keys) {
    if (!files[k]) continue;
    try {
      const data = await read(files[k]);
      if (k === 'board') result.air = data;
      if (k === 'cad') result.cad = data;
      if (k === 'mech') {
        if (
          data.schema !== 'air-eda.mechanical/1' ||
          data.frame.units !== 'mm' ||
          !Array.isArray(data.parts) ||
          !Array.isArray(data.holes) ||
          !Array.isArray(data.board.outline)
        )
          throw Error('未対応の機構データ');
        result.mech = data;
      }
      if (k === 'bom') {
        result.csv = data;
        const hash = await crypto.subtle.digest(
          'SHA-256',
          new TextEncoder().encode(data),
        );
        result.bomHash = Array.from(new Uint8Array(hash), (x) =>
          x.toString(16).padStart(2, '0'),
        ).join('');
      }
      if (k === 'step' || k === 'shell') {
        const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
        result[k] = bytes;
        const hash = await crypto.subtle.digest('SHA-256', bytes);
        result[k === 'step' ? 'stepHash' : 'caseHash'] = Array.from(
          new Uint8Array(hash),
          (x) => x.toString(16).padStart(2, '0'),
        ).join('');
      }
    } catch (e) {
      result.errors.push(labels[k] + '：' + String(e));
    }
  }
  return result;
}
const map = (a?: Atom[]) =>
  new Map(a?.filter((x) => x.refdes).map((x) => [x.refdes, x]));
export const targetFor = (r: string) =>
  /^H\d/.test(r)
    ? '取付ボス'
    : /^SW/.test(r)
      ? '操作穴'
      : /^J/.test(r)
        ? 'コネクタ開口'
        : /^D/.test(r)
          ? '導光穴の候補'
          : '筐体・周辺部品';
export function assess(input: Input, cfg: Settings) {
  const { air, mech, csv, errors } = input,
    issues: Issue[] = [];
  const add = (
    ref: string,
    title: string,
    detail: string,
    level: Issue['level'] = 'check',
  ) => issues.push({ ref, title, detail, level });
  errors.forEach((e) => add('資料', '読み込めない設計データ', e));
  const auto = cfg.recognition;
  if (auto) {
    if (
      (auto.cadHash && auto.cadHash !== input.cad?.hash) ||
      (auto.mechanical && auto.mechanical !== mech?.mechanical_fingerprint)
    )
      add(
        'CAD',
        '自動認識後に設計元が変更されています',
        '登録時の配置と依存先を再確認してください',
      );
  }
  const pcb = map(air?.parts),
    sch = map(air?.components),
    geo = map(mech?.parts),
    bom = new Map<string, string>();
  if (csv) {
    const parsed = Papa.parse<Record<string, string>>(csv, {
      header: true,
      skipEmptyLines: 'greedy',
    });
    if (parsed.errors.length)
      add('BOM', 'CSV の構造を確認', parsed.errors[0].message);
    for (const row of parsed.data) {
      const ids = (
        row.References ||
        row.Designator ||
        row.RefDes ||
        row['参照番号'] ||
        ''
      )
        .replace(/\([^)]*\)/g, '')
        .split(/[,;\s]+/)
        .filter(Boolean)
        .map((s) => s.split('/').pop()!);
      if (row.Quantity && ids.length && Number(row.Quantity) !== ids.length)
        add(ids[0], 'BOM 数量と参照番号の件数が不一致', ids.join(' '));
      for (const id of ids) {
        if (bom.has(id)) add(id, 'BOM 内で重複', '参照番号を確認');
        bom.set(id, [row.Value, row.Footprint].join('|'));
      }
    }
    if (!bom.size)
      add(
        'BOM',
        '部品番号を読み取れません',
        'References または Designator 列を指定してください',
      );
  }
  if (!air?.parts?.length)
    add(
      'PCB',
      '配置済みの基板を選択',
      '設計元で board.json を含む AIR EDA ファイルを選んでください',
    );
  if (!bom.size && !csv)
    add('BOM', '設計BOM が未設定', '設計元で部品表を選択してください');
  if (!input.shell)
    add('筐体', '筐体 STEP が未設定', '干渉の確認には筐体の STEP が必要です');
  if (cfg.files.shell && cfg.files.shell === cfg.files.step)
    add(
      '筐体',
      '同じ STEP が選択されています',
      '基板と筐体を別々に選択してください',
      'conflict',
    );
  for (const r of Object.keys(cfg.rules))
    if (!geo.has(r) && !pcb.has(r) && !sch.has(r) && !bom.has(r))
      add(r, '依存先の部品がありません', cfg.rules[r].target + ' の要否を確認');
  if (!mech)
    add('3D', '機構情報が未設定', 'AIR EDA の mech.json を選択してください');
  if (mech && (!input.stepHash || input.stepHash !== mech.step_sha256))
    add(
      'STEP',
      '基板 STEP と機構情報の対応を確認できません',
      '同じ版から再出力してください。形状検査は保留します。',
    );
  const dims = mech?.board.outline.flatMap((x) => [x.start, x.end]) || [];
  const size = [0, 1].map(
    (i) =>
      Math.max(...dims.map((p) => p[i])) - Math.min(...dims.map((p) => p[i])),
  );
  const params = input.cad?.params || {};
  const mm = (key: string) => {
    if (
      cfg.recognition &&
      (cfg.recognition.unplaced ||
        cfg.rotation?.some((v) => Math.abs(v) > 1e-6) ||
        cfg.boards?.length ||
        (cfg.id && cfg.id !== 'main'))
    )
      return NaN;
    const value = params[key];
    return /^-?[0-9.]+\s*mm$/.test(value) ? parseFloat(value) : NaN;
  };
  for (const [key, actual, label] of [
    ['pcb_w', size[0], '基板幅'],
    ['pcb_l', size[1], '基板長'],
    ['pcb_t', mech?.board.thickness_mm, '板厚'],
    ['pcb_z', cfg.offset[2], '基板高さ'],
  ] as const) {
    if (actual != null && Math.abs(mm(key) - actual) > 0.001)
      add(
        'PCB',
        label + ' が筐体設計と不一致',
        key + ' = ' + params[key] + ' ／ 基板側 ' + actual + ' mm',
        'conflict',
      );
  }
  if (
    mech &&
    Number.isFinite(mm('mount_x')) &&
    Number.isFinite(mm('mount_y'))
  ) {
    for (const hole of mech.holes.filter((h) => h.mounting)) {
      const r = hole.refdes,
        expected = cfg.rules[r];
      const delta = Math.hypot(
        Math.abs(world(hole.center, cfg)[0]) - mm('mount_x'),
        Math.abs(world(hole.center, cfg)[1]) - mm('mount_y'),
      );
      if (
        delta > (expected?.tolerance ?? 0) + 1e-6 &&
        (!expected ||
          Math.abs(expected.at[0]) !== mm('mount_x') ||
          Math.abs(expected.at[1]) !== mm('mount_y'))
      )
        add(
          r,
          '筐体のボス位置と不一致',
          delta.toFixed(2) +
            ' mm の位置差。SolidCraft の mount_x と mount_y を確認',
          'conflict',
        );
    }
  }
  const parts: Record<string, Fields> = Object.create(null);
  const refs = [
    ...new Set([...pcb.keys(), ...sch.keys(), ...geo.keys(), ...bom.keys()]),
  ].sort((a, b) => a.localeCompare(b, 'en', { numeric: true }));
  for (const r of refs) {
    const p = pcb.get(r),
      s = sch.get(r),
      g = geo.get(r);
    if (pcb.size) {
      if (bom.has(r) && !p)
        add(
          r,
          'BOM に残っています',
          '基板にない部品です。削除済みか、別途手配品かを確認してください。',
          'conflict',
        );
      if (p && bom.size && !bom.has(r))
        add(r, 'BOM に未掲載', '未実装指定・手配の要否を確認');
      if (sch.size && !!s !== !!p)
        add(
          r,
          '回路とPCBの部品構成が不一致',
          '回路から基板への反映を確認',
          'conflict',
        );
      if (s && p && s.footprint_ref && s.footprint_ref !== p.footprint_ref)
        add(
          r,
          '回路とPCBのフットプリントが不一致',
          'ランドと実装寸法を確認',
          'conflict',
        );
      if (mech && (!!g !== !!p || (p && g && g.footprint !== p.footprint_ref)))
        add(
          r,
          '機構データと基板の版を確認',
          '部品構成またはフットプリントが異なります',
        );
    }
    if (s && bom.has(r)) {
      const [v, f] = bom.get(r)!.split('|');
      if ((v && v !== s.value) || (f && f !== s.footprint_ref))
        add(
          r,
          'BOM の値・型番を確認',
          '回路図と部品表の値またはフットプリントに差があります',
        );
    }
    const hole = mech?.holes.find((x) => x.mounting && x.refdes === r);
    const origin = hole?.center || g?.origin;
    const rule = Object.hasOwn(cfg.rules, r) ? cfg.rules[r] : undefined;
    const x = origin && world(origin, cfg)[0],
      y = origin && world(origin, cfg)[1];
    if (rule) {
      if (x == null || y == null)
        add(
          r,
          rule.target + ' の照合元がありません',
          '部品の削除・名称変更を確認',
        );
      else {
        const d = Math.hypot(
          rule.axis.includes('x') ? x - rule.at[0] : 0,
          rule.axis.includes('y') ? y - rule.at[1] : 0,
          rule.axis.includes('z') && origin
            ? world(origin, cfg)[2] - rule.at[2]
            : 0,
        );
        if (d > rule.tolerance + 1e-6)
          add(
            r,
            rule.target + ' と ' + d.toFixed(2) + ' mm のずれ',
            '許容 ' +
              rule.tolerance +
              ' mm。取付位置または筐体寸法を見直してください。',
            'conflict',
          );
        const bounds = g?.body_bounds;
        const b =
          bounds?.length === 2
            ? Array.from({ length: 8 }, (_, i) =>
                world(
                  [
                    bounds[i & 1][0],
                    bounds[(i >> 1) & 1][1],
                    bounds[(i >> 2) & 1][2],
                  ],
                  cfg,
                ),
              )
            : undefined;
        if (b && rule.width && (rule.axis === 'x' || rule.axis === 'y')) {
          const i = rule.axis === 'x' ? 0 : 1;
          const margin =
            rule.width / 2 -
            Math.max(
              ...b.map((v) =>
                Math.abs(v[i] - rule.at[i] - (rule.centerOffset ?? 0)),
              ),
            );
          if (margin < 0)
            add(
              r,
              rule.target + ' の幅を超える候補',
              '部品包絡が片側 ' +
                (-margin).toFixed(2) +
                ' mm 超過。開口断面の形状を確認',
            );
          if (
            rule.height &&
            rule.z != null &&
            Math.max(...b.map((v) => v[2])) > rule.z + rule.height / 2
          )
            add(r, '開口上端を超える候補', '部品の上端と挿入口の断面を確認');
        }
      }
    }
    parts[r] = {
      value: s?.value,
      fp: p?.footprint_ref,
      sch: s?.footprint_ref,
      x: p?.x,
      y: p?.y,
      angle: p?.rotation,
      side: p?.layer,
      position: JSON.stringify(origin),
      height: g?.height_mm,
      diameter: hole?.diameter_mm,
      bom: bom.get(r),
    };
  }
  const now: Snapshot = {
    parts,
    outline: JSON.stringify([
      air?.outline,
      mech?.board,
      cfg.offset,
      ...(cfg.rotation ? [cfg.rotation] : []),
    ]),
    route: air?.routing,
    mechanical: mech?.mechanical_fingerprint,
    caseHash: input.caseHash,
    stepHash: input.stepHash,
    bom: input.bomHash,
    cad: input.cad?.hash,
    params,
  };
  const old = cfg.baseline;
  if (old) {
    const delta = (r: string, t: string, d: string) => add(r, t, d, 'change');
    if (now.outline !== old.outline)
      delta(
        'PCB',
        '外形・板厚または組付位置が変更',
        '内壁、固定ボス、上下の隙間と製造データを再確認',
      );
    if (now.route !== old.route)
      delta('配線', '配線・ビア・ゾーン変更', 'DRC と Gerber を再確認');
    if (old.cad && old.cad !== now.cad) {
      const changed = Object.keys({ ...old.params, ...params }).filter(
        (k) => old.params?.[k] !== params[k],
      );
      delta(
        '筐体',
        'SolidCraft 設計変更',
        changed
          .map((k) => k + ' ' + old.params?.[k] + ' → ' + params[k])
          .join('、') +
          (old.caseHash === now.caseHash
            ? '　筐体 STEP は未更新です。再出力を確認'
            : '　組付位置と開口を確認'),
      );
    }
    if (now.caseHash !== old.caseHash)
      delta('筐体', '筐体 STEP 変更', '開口、取付穴と造形データを再確認');
    if (now.stepHash !== old.stepHash || now.mechanical !== old.mechanical)
      delta('3D', '基板の機構出力が変更', '筐体との組み合わせを再検査');
    if (now.bom !== old.bom && old.bom !== csv)
      delta('BOM', '部品表の変更', '調達数量・型番を確認');
    for (const r of new Set([...Object.keys(old.parts), ...refs])) {
      const a = old.parts[r],
        b = parts[r],
        target = cfg.rules[r]?.target || targetFor(r);
      if (!a || !b || !!a.fp !== !!b.fp) {
        delta(
          r,
          b?.fp ? '実装部品を追加' : '部品を削除',
          target + ' と BOM を確認',
        );
        continue;
      }
      const diff = (...k: string[]) => k.some((i) => a[i] !== b[i]);
      if (diff('value'))
        delta(
          r,
          '定数変更 ' + a.value + ' → ' + b.value,
          '電気仕様・BOM を確認',
        );
      if (diff('fp', 'sch'))
        delta(
          r,
          'フットプリント変更',
          'ランド・配線・' + target + ' と BOM を確認',
        );
      if (diff('x', 'y', 'angle', 'side', 'position', 'diameter'))
        delta(
          r,
          '位置・向き・穴の変更',
          target +
            ' を照合。' +
            (a.position === b.position
              ? '機構データの再出力が必要か確認'
              : '旧 ' + a.position + ' → 新 ' + b.position),
        );
      if (diff('height'))
        delta(
          r,
          '高さ変更 ' + a.height + ' → ' + b.height + ' mm',
          '上蓋・底面との干渉を再確認',
        );
    }
  }
  return { now, issues, refs, geo, pcb, sch, bom, size };
}

// Fixed-axis, right-handed rotations about the board origin, in X,Y,Z order.
export function world(point: number[], cfg: Settings): XYZ {
  let [x, y, z = 0] = point;
  const [a, b, c] = (cfg.rotation || [0, 0, 0]).map((d) => (d * Math.PI) / 180);
  const rot = (u: number, v: number, t: number) => [
    u * Math.cos(t) - v * Math.sin(t),
    u * Math.sin(t) + v * Math.cos(t),
  ];
  [y, z] = rot(y, z, a);
  [z, x] = rot(z, x, b);
  [x, y] = rot(x, y, c);
  return [x + cfg.offset[0], y + cfg.offset[1], z + cfg.offset[2]];
}
