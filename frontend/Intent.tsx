import { useState } from 'react';
import type { Settings } from './Design';

type End = { board: string; pin: string; net: string };
export type Intent = {
  error?: string;
  guidance?: { uri: string };
  watch: string;
  evidence: string;
  digest: string;
  proposal: Settings;
  issues: { item: string; message: string }[];
  pending: string[];
  affected: string[];
  links: { id: string; kind: string; from: End; to: End; errors: string[] }[];
  removed: string[];
};
type Props = {
  data: Intent;
  applied?: string;
  apply: () => void;
  jump: (board: string, ref: string) => void;
  affected?: string[];
};
export default function IntentPanel({
  data,
  applied,
  apply,
  jump,
  affected,
}: Props) {
  const [confirm, setConfirm] = useState(false);
  const guide = data.guidance && <p>AIR DEV MCP の関連ガイド　<code>{data.guidance.uri}</code></p>;
  if (data.error)
    return (
      <section role="alert" className="intent24">
        {data.error}{guide}
      </section>
    );
  const needs = applied !== data.digest;
  const issueCount =
    data.issues.length +
    data.pending.length +
    data.links.filter((l) => l.errors.length).length;
  const end = (e: End) => (
    <button disabled={needs} onClick={() => jump(e.board, e.pin.split('.')[0])}>
      {e.board} / {e.pin}　{e.net}
    </button>
  );
  return (
    <section className="intent24">
      <div>
        <strong>設計者の記録</strong>
        <span>
          接続 {data.links.length} 件　要確認 {issueCount} 件
        </span>
        {needs && (
          <button
            onClick={() => {
              if (!confirm) {
                setConfirm(true);
                return;
              }
              apply();
              setConfirm(false);
            }}
          >
            {confirm ? '編集案に取り込む' : '配置と依存先を更新'}
          </button>
        )}
      </div>
      {needs && (
        <p>
          air-design.json
          と現在の設定が異なります。以下は取り込み前の設計情報です。
        </p>
      )}
      {needs && confirm && (
        <p>
          同じ基板 ID
          の調達設定・比較基準を保持し、設計元、配置、依存先を置き換えます。
          {data.removed.length > 0 &&
            '構成から外れる基板　' + data.removed.join('、')}
          　保存前は再読込で戻せます。
          <button onClick={() => setConfirm(false)}>取消</button>
        </p>
      )}
      <details open={issueCount > 0 || needs}>
        <summary>照合結果と接続先</summary>
        {issueCount > 0 && guide}
        {needs &&
          [data.proposal, ...(data.proposal.boards || [])].map((b) => (
            <p key={b.id}>
              {b.id}　{b.name}　
              {b.recognition?.unplaced
                ? '配置未定'
                : b.offset.join(' , ') + ' mm'}
              　{Object.keys(b.rules).length} 件の依存先
            </p>
          ))}
        {data.issues.map((x, i) => (
          <p key={i}>
            <button
              disabled={needs || !x.item.includes(':')}
              onClick={() => jump(...(x.item.split(':') as [string, string]))}
            >
              {x.item}
            </button>
            　{x.message}
          </p>
        ))}
        {data.pending.map((x, i) => (
          <p key={i}>未決定　{x}</p>
        ))}
        {(affected || data.affected).length > 0 && (
          <p>影響を確認する範囲　{(affected || data.affected).join('、')}</p>
        )}
        {data.links.map((l) => (
          <div key={l.id}>
            <span>
              {l.id} · {l.kind}
            </span>
            {end(l.from)} ↔ {end(l.to)}
            <span>
              {l.errors.length ? l.errors.join(' / ') : '両端の信号名が一致'}
            </span>
          </div>
        ))}
        <p>
          信号名は各端子の期待値と照合します。ケーブルの導通や電気定格は別途確認してください。
        </p>
      </details>
    </section>
  );
}
