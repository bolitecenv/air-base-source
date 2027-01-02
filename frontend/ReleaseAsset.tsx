import { lazy, Suspense, useEffect, useState } from 'react';
import { digest } from '@air/sdk/publication';
const Model = lazy(() => import('@air/sdk/ModelViewer'));
export type Asset = {
  kind: 'asset';
  path: string;
  raw: string;
  hash: string;
  size: number;
};
export async function asset(file: File): Promise<Asset> {
  const path = file.name;
  if (
    !/^[a-zA-Z0-9_-]{1,64}\.(png|jpg|jpeg|webp|glb|md)$/.test(path) ||
    file.size > 8388608 ||
    !file.size
  )
    throw Error('ファイル名は半角英数字・下線・ハイフン、上限 8 MiB です');
  const buffer = await file.arrayBuffer(),
    b = new Uint8Array(buffer);
  const text = new TextDecoder().decode(b);
  if (
    /\/users\/|\/home\/|bearer |private key|github_pat_|gh[pousr]_|AKIA[A-Z0-9]{16}|[\w.-]+@[\w.-]+\.[a-z]{2,}|Exif\x00|eXIf|XMP Toolkit/i.test(
      text,
    )
  )
    throw Error('位置情報・メタデータ・機密情報を除去してください');
  if (path.endsWith('.glb')) {
    const header = new DataView(buffer);
    if (
      header.getUint32(0, true) !== 0x46546c67 ||
      header.getUint32(8, true) !== file.size
    )
      throw Error('GLB を確認してください');
    const json = JSON.parse(
      new TextDecoder().decode(b.slice(20, 20 + header.getUint32(12, true))),
    );
    if (/"uri"\s*:/.test(JSON.stringify(json)))
      throw Error('外部参照を含む GLB は送信できません');
  } else if (path.endsWith('.md')) {
    if (text.includes('\0') || /\b(password|secret|token)\s*[:=]/i.test(text))
      throw Error('Markdown を確認してください');
  } else {
    const img = await createImageBitmap(file);
    img.close();
  }
  let raw = '';
  for (let i = 0; i < b.length; i += 8192)
    raw += String.fromCharCode(...b.subarray(i, i + 8192));
  return {
    path,
    raw: btoa(raw),
    kind: 'asset',
    size: file.size,
    hash: await digest(buffer),
  };
}
export function Preview({ file }: { file: { raw: string; path: string } }) {
  const [src, show] = useState('');
  useEffect(() => {
    const bytes = Uint8Array.from(atob(file.raw), (c) => c.charCodeAt(0));
    if (file.path.endsWith('.md')) {
      show(new TextDecoder().decode(bytes));
      return;
    }
    const url = URL.createObjectURL(new Blob([bytes]));
    show(url);
    return () => URL.revokeObjectURL(url);
  }, [file]);
  if (!src) return null;
  if (file.path.endsWith('.md'))
    return (
      <article>
        {src
          .split('\n')
          .map((s, i) =>
            s.startsWith('#') ? (
              <h3 key={i}>{s.replace(/^#+/, '')}</h3>
            ) : (
              <div key={i}>{s}</div>
            ),
          )}
      </article>
    );
  if (file.path.endsWith('.glb'))
    return (
      <div style={{ position: 'relative' }}>
        <Suspense fallback="読込中">
          <Model url={src} format="glb" />
        </Suspense>
      </div>
    );
  return (
    <img
      alt={file.path}
      style={{ display: 'block', maxWidth: '100%', maxHeight: 340 }}
      src={src}
    />
  );
}
