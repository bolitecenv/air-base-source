import { useState } from 'react';
import type { Mod, Part } from '@air/sdk';
import Papa from 'papaparse';

function readCSV(text: string) {
  const result = Papa.parse<string[]>(text, {
    skipEmptyLines: 'greedy',
    delimiter: ',',
  });
  if (result.errors.length) throw Error(result.errors[0].message);
  const [header, ...rows] = result.data;
  if (!header || !rows.length || rows.length > 3000 || text.includes('�'))
    throw Error('UTF-8 の購入用 CSV（1〜3000 行）を選んでください');
  const col = (...names: string[]) =>
    header.findIndex((h) => names.includes(h.trim().toLowerCase()));
  const qty = col('数量', 'qty', 'quantity'),
    mpn = col('型番・仕様・寸法', '型番', 'mpn'),
    supplier = col('調達先', 'supplier'),
    unit = col('単位', 'unit'),
    url = col('購入url', 'purchase_url'),
    ref = col('no', 'reference'),
    name = col('品名', 'name'),
    spare = col('予備', 'spare');
  if (qty < 0 || mpn < 0)
    throw Error('型番 (mpn) と数量 (qty) が必要です。寸法表は取り込めません。');
  return rows.map((row, i): Part => {
    const cell = (j: number) => row[j]?.trim() || '';
    const count = cell(qty),
      extra = cell(spare) || '0';
    if (
      row.length !== header.length ||
      !cell(mpn) ||
      !/^\d+$/.test(count) ||
      !+count ||
      +count > 4294967295 ||
      !/^\d+$/.test(extra) ||
      +extra > 4294967295 ||
      (cell(url) && !/^https?:\/\//i.test(cell(url)))
    )
      throw Error(
        i + 2 + ' 行目の列数・型番・整数数量・購入URLを確認してください',
      );
    return {
      module: '',
      mpn: cell(mpn),
      qty: +count,
      spare: +extra,
      supplier: cell(supplier),
      unit: cell(unit) || '個',
      reference: [cell(ref), cell(name)].filter(Boolean).join(' · '),
      purchase_url: cell(url),
    };
  });
}
export function changeSupplier(x: Part, supplier: string) {
  return supplier === x.supplier
    ? x
    : {
        ...x,
        original_supplier: x.original_supplier || x.supplier,
        supplier,
        purchase_url: '',
      };
}
export function ImportParts({
  modules,
  parts,
  apply,
}: {
  modules: Mod[];
  parts: Part[];
  apply: (rows: Part[]) => void;
}) {
  const [rows, preview] = useState<Part[]>([]),
    [error, fail] = useState(''),
    [target, select] = useState(''),
    [old, choose] = useState(''),
    [replacement, set] = useState('');
  const selected = parts.filter((x) => x.supplier === old);
  const hasDuplicates = rows.some((x) =>
    parts.some(
      (y) =>
        y.module === target && y.mpn === x.mpn && y.reference === x.reference,
    ),
  );
  return (
    <section className="panel">
      <b>購入用 CSV を取り込む</b>
      <p>
        UTF-8 ・
        型番、数量は必須。品名・No・単位・調達先・購入URL・予備も取り込みます。金額、備考などは元の
        CSV で確認してください。
      </p>
      <input
        type="file"
        accept=".csv"
        aria-label="購入用 CSV"
        onChange={async (e) => {
          const file = e.target.files?.[0];
          e.target.value = '';
          fail('');
          preview([]);
          select('');
          if (!file) return;
          try {
            if (file.size > 2000000)
              throw Error('2 MB 以下のファイルを選択してください');
            preview(readCSV(await file.text()));
          } catch (e) {
            fail(String(e));
          }
        }}
      />
      {error && <p role="alert">{error}</p>}
      {!!rows.length && (
        <>
          <p>
            {rows.length} 行 · 先頭 {Math.min(rows.length, 3)} 件
          </p>
          {rows.slice(0, 3).map((x, i) => (
            <p key={i}>
              {x.reference}　{x.mpn}　{x.qty}
              {x.unit}　{x.supplier}
            </p>
          ))}
          <label>
            所属する設計データ
            <select value={target} onChange={(e) => select(e.target.value)}>
              <option value="">選択してください</option>
              {modules.map((x) => (
                <option key={x.id} value={x.id}>
                  {x.path}
                </option>
              ))}
            </select>
          </label>
          {hasDuplicates && (
            <p>
              同じ所属・型番・参照の行があります。二重取り込みを防ぐため追加できません。
            </p>
          )}
          <button
            disabled={!target || hasDuplicates}
            onClick={() => {
              apply([...parts, ...rows.map((x) => ({ ...x, module: target }))]);
              preview([]);
            }}
          >
            {rows.length} 行を追加
          </button>
          <button onClick={() => preview([])}>取り消す</button>
        </>
      )}
      {!!parts.length && (
        <details>
          <summary>調達先を一括変更</summary>
          <div className="row">
            <label>
              現在の調達先
              <select value={old} onChange={(e) => choose(e.target.value)}>
                <option value="">未指定</option>
                {Array.from(new Set(parts.map((x) => x.supplier)))
                  .filter(Boolean)
                  .map((x) => (
                    <option key={x}>{x}</option>
                  ))}
              </select>
            </label>
            <label>
              新しい調達先
              <input
                value={replacement}
                onChange={(e) => set(e.target.value)}
              />
            </label>
          </div>
          <p>
            対象の購入URLを解除します。代替品の仕様と販売単位を確認し、保存してください。
          </p>
          <button
            disabled={
              !selected.length ||
              !replacement.trim() ||
              old === replacement.trim()
            }
            onClick={() => {
              apply(
                parts.map((x) =>
                  x.supplier === old
                    ? changeSupplier(x, replacement.trim())
                    : x,
                ),
              );
              choose('');
              set('');
            }}
          >
            {selected.length} 行の調達先を変更
          </button>
        </details>
      )}
    </section>
  );
}
export function ExportParts({ rows }: { rows: Part[] }) {
  const [message, set] = useState('');
  return (
    <div className="row">
      <button
        disabled={
          !rows.length ||
          rows.some((x) => !x.mpn.trim() || !Number.isSafeInteger(x.qty))
        }
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(
              Papa.unparse(
                [
                  ['reference', '型番', '数量', '単位', '調達先', '購入URL'],
                  ...rows.map((x) => [
                    x.reference || '',
                    x.mpn,
                    x.qty,
                    x.unit,
                    x.supplier,
                    x.purchase_url || '',
                  ]),
                ],
                { escapeFormulae: /^\s*[=+@\-\t\r]/ },
              ),
            );
            set('コピーしました。発注前に仕様と数量を確認してください。');
          } catch {
            set('クリップボードへのアクセスが拒否されました');
          }
        }}
      >
        購入用 CSV をコピー
      </button>
      {message}
    </div>
  );
}
export type Step = { text: string; checked?: string };
export function Assembly({
  steps,
  stamp,
  apply,
}: {
  steps: Step[];
  stamp: string;
  apply: (s: Step[]) => void;
}) {
  const [text, set] = useState('');
  const done = steps.filter((s) => stamp && s.checked === stamp).length;
  return (
    <>
      <h2>
        組立記録　{done} / {steps.length}
      </h2>
      <p>
        作業は承認済みの手順書に従ってください。この記録は安全性を保証しません。設計や部品の変更後は再読込して確認し直してください。
      </p>
      {!stamp && (
        <p>
          確認にはプロジェクトを保存し、不足しているファイルを解消してください。
        </p>
      )}
      {!steps.length && (
        <p>
          手順は未登録です。資料の参照先や確認項目を作業順に追加してください。
        </p>
      )}
      {steps.map((s, i) => (
        <div className="panel row" key={i}>
          <input
            type="checkbox"
            aria-label={s.text}
            disabled={!stamp}
            checked={!!stamp && s.checked === stamp}
            onChange={(e) =>
              apply(
                steps.map((x, j) =>
                  i === j
                    ? {
                        text: x.text,
                        checked: e.target.checked ? stamp : undefined,
                      }
                    : x,
                ),
              )
            }
          />
          <div className="grow">
            {i + 1}. {s.text}
            {s.checked && s.checked !== stamp && ' · 要再確認'}
          </div>
          <button onClick={() => apply(steps.filter((_, j) => i !== j))}>
            削除
          </button>
        </div>
      ))}
      <label>
        確認項目
        <input
          maxLength={500}
          value={text}
          onChange={(e) => set(e.target.value)}
        />
      </label>
      <button
        disabled={!text.trim()}
        onClick={() => {
          apply([...steps, { text: text.trim() }]);
          set('');
        }}
      >
        手順に追加
      </button>
    </>
  );
}
