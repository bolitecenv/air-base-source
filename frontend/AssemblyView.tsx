import * as T from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { MeshBVH } from 'three-mesh-bvh';
// @ts-expect-error Upstream has no TypeScript bindings.
import init from 'occt-import-js';
// @ts-expect-error Vite emits the local wasm as an application asset.
import wasm from 'occt-import-js/dist/occt-import-js.wasm?url';
import { useEffect, useRef, useState } from 'react';
import type { Input, XYZ, Issue, Settings } from './Design';
type Node = { name: string; children: Node[]; meshes: number[] };
type Shape = {
  attributes: { position: { array: number[] } };
  index: { array: number[] };
  name: string;
};
type Result = { root: Node; meshes: Shape[]; success: boolean };
type Kernel = { ReadStepFile: (data: Uint8Array, options: null) => Result };
let ready: Promise<Kernel> | undefined;
async function parse(
  data: Input,
  offset: XYZ,
  rotation: XYZ,
  peers: Props['peers'],
) {
  ready ??= init({ locateFile: () => wasm });
  const oc = await ready!;
  const bodies: {
    ref: string;
    g: T.BufferGeometry;
    box: T.Box3;
    casePart: boolean;
    peer: string;
    translation: T.Vector3;
  }[] = [];
  for (const { isCase, bytes, peer, t, r } of [
    { isCase: true, bytes: data.shell, peer: '', t: offset, r: rotation },
    { isCase: false, bytes: data.step, peer: '', t: offset, r: rotation },
    ...peers.map((p) => ({
      isCase: false,
      bytes: p.input.step,
      peer: p.id,
      t: p.cfg.offset,
      r: p.cfg.rotation || [0, 0, 0],
    })),
  ]) {
    if (!bytes) continue;
    const res = oc.ReadStepFile(bytes, null);
    if (!res.success) throw Error('STEP を開けません');
    const visit = (node: Node) => {
      if (isCase && /^pcb([ _.-]|$)/i.test(node.name)) return;
      for (const i of node.meshes) {
        const m = res.meshes[i];
        if (isCase && /^pcb([ _.-]|$)/i.test(m.name)) continue;
        const g = new T.BufferGeometry();
        g.setAttribute(
          'position',
          new T.Float32BufferAttribute(m.attributes.position.array, 3),
        );
        g.setIndex(m.index.array);
        if (!isCase) {
          g.rotateX((r[0] * Math.PI) / 180);
          g.rotateY((r[1] * Math.PI) / 180);
          g.rotateZ((r[2] * Math.PI) / 180);
        }
        g.computeVertexNormals();
        g.computeBoundingBox();
        const translation = isCase ? new T.Vector3() : new T.Vector3(...t);
        const box = g.boundingBox!.clone().translate(translation);
        const ref = isCase
          ? m.name || '筐体 ' + (bodies.length + 1)
          : node.name || m.name || 'PCB';
        bodies.push({ ref, g, box, casePart: isCase, peer, translation });
      }
      node.children.forEach(visit);
    };
    visit(res.root);
  }
  return bodies;
}
type Bodies = Awaited<ReturnType<typeof parse>>;
type Props = {
  input: Input;
  offset: XYZ;
  focus: string;
  pick: (s: string) => void;
  report: (v: Issue[]) => void;
  rotation: XYZ;
  peers: { id: string; cfg: Settings; input: Input }[];
};
const trees = new WeakMap<T.BufferGeometry, MeshBVH>();
function collisions(bodies: Bodies) {
  const hits = new Map<string, Set<string>>();
  const cases = bodies.filter((b) => b.casePart || b.peer);
  for (const part of bodies) {
    if (part.casePart || part.peer) continue;
    const box = part.box;
    for (const shell of cases) {
      const overlap = box.clone().intersect(shell.box).getSize(new T.Vector3());
      if (Math.min(...overlap.toArray()) < 0.001) continue;
      if (!trees.has(shell.g)) trees.set(shell.g, new MeshBVH(shell.g));
      if (
        trees
          .get(shell.g)!
          .intersectsGeometry(
            part.g,
            new T.Matrix4().makeTranslation(
              part.translation.clone().sub(shell.translation),
            ),
          )
      ) {
        if (!hits.has(part.ref)) hits.set(part.ref, new Set());
        hits
          .get(part.ref)!
          .add(shell.peer ? shell.peer + ' / ' + shell.ref : shell.ref);
      }
    }
  }
  return hits;
}
export default function AssemblyView({
  input,
  offset,
  focus,
  pick,
  report,
  rotation,
  peers,
}: Props) {
  const el = useRef<HTMLDivElement>(null);
  const [bodies, set] = useState<Bodies>([]),
    [err, error] = useState(''),
    [mode, view] = useState('透過'),
    [home, reset] = useState(0);
  const [cut, setCut] = useState(0);
  const [shown, setShown] = useState('');
  const draw = useRef<() => void>(() => {}),
    meshes = useRef<T.Mesh<T.BufferGeometry, T.MeshStandardMaterial>[]>([]);
  useEffect(() => {
    let live = true,
      model: Bodies = [];
    set([]);
    error('');
    report([]);
    parse(input, offset, rotation, peers)
      .then((b) => {
        if (!live) {
          b.forEach((x) => x.g.dispose());
          return;
        }
        model = b;
        set(b);
        if (!b.length) error('STEP の形状がありません');
      })
      .catch((e) => {
        if (live) error(String(e));
      });
    return () => {
      live = false;
      model.forEach((x) => x.g.dispose());
    };
  }, [input, peers, offset.join(), rotation.join()]);
  useEffect(() => {
    if (!el.current || !bodies.length) return;
    const root = el.current,
      scene = new T.Scene(),
      camera = new T.PerspectiveCamera(32, 1, 0.1, 5000);
    let renderer: T.WebGLRenderer;
    try {
      renderer = new T.WebGLRenderer({ alpha: true, antialias: true });
    } catch {
      error('3D 表示には WebGL が必要です');
      return;
    }
    renderer.localClippingEnabled = true;
    renderer.setPixelRatio(Math.min(2, devicePixelRatio));
    root.append(renderer.domElement);
    camera.up.set(0, 0, 1);
    const box = new T.Box3();
    for (const b of bodies) box.union(b.box);
    const span = box.getSize(new T.Vector3()).length(),
      center = box.getCenter(new T.Vector3());
    camera.position
      .copy(center)
      .addScaledVector(new T.Vector3(0.49, -0.84, 0.92), span * 1.17);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.target.copy(center);
    controls.update();
    scene.add(new T.HemisphereLight(0xffffff, 0xb5c2da, 1.9));
    const lamp = new T.DirectionalLight(0xffffff, 2.25);
    lamp.position.set(-40, -85, 125);
    scene.add(lamp);
    meshes.current = bodies.map((b) => {
      const m = new T.Mesh(
        b.g,
        new T.MeshStandardMaterial({ side: T.DoubleSide, roughness: 0.57 }),
      );
      scene.add(m);
      return m;
    });
    draw.current = () => renderer.render(scene, camera);
    controls.addEventListener('change', draw.current);
    const resize = new ResizeObserver(() => {
      const { clientWidth: w, clientHeight: h } = root;
      if (!w || !h) return;
      renderer.setSize(w, h);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      draw.current();
    });
    resize.observe(root);
    let start = [0, 0];
    renderer.domElement.onpointerdown = (e) => {
      start = [e.clientX, e.clientY];
    };
    renderer.domElement.onclick = (e) => {
      if (Math.hypot(e.clientX - start[0], e.clientY - start[1]) > 5) return;
      const r = new T.Raycaster();
      r.setFromCamera(
        new T.Vector2(
          (2 * e.offsetX) / root.clientWidth - 1,
          1 - (2 * e.offsetY) / root.clientHeight,
        ),
        camera,
      );
      const hit = r.intersectObjects(
        meshes.current.filter(
          (m, i) => m.visible && !bodies[i].casePart && !bodies[i].peer,
        ),
        false,
      )[0];
      if (hit)
        pick(
          bodies[
            meshes.current.indexOf(
              hit.object as (typeof meshes.current)[number],
            )
          ].ref,
        );
    };
    return () => {
      resize.disconnect();
      controls.dispose();
      meshes.current.forEach((m) => m.material.dispose());
      renderer.dispose();
      renderer.domElement.remove();
      meshes.current = [];
      draw.current = () => {};
    };
  }, [bodies, home, offset.join()]);
  const [hits, mark] = useState(new Map<string, Set<string>>());
  useEffect(() => {
    if (!bodies.length) return;
    const valid = (i: Input) =>
      !!i.step && !!i.stepHash && i.stepHash === i.mech?.step_sha256;
    const checked = peers.filter((p) => valid(p.input)).map((p) => p.id);
    const ok =
      valid(input) &&
      bodies.some((b) => b.casePart || checked.includes(b.peer));
    const h = ok
      ? collisions(bodies.filter((b) => !b.peer || checked.includes(b.peer)))
      : new Map<string, Set<string>>();
    mark(h);
    setShown(
      ok
        ? '表面交差の候補 ' +
            h.size +
            ' 件' +
            (checked.length < peers.length ? '（一部基板を除外）' : '')
        : '交差検査は保留',
    );
    report(
      [...h].map(([ref, parts]) => ({
        ref,
        title: '部品の交差候補',
        detail:
          [...parts].join('、') +
          ' と三角形が交差。接触・意図した嵌合も含むため断面を確認してください。',
        level: 'check',
      })),
    );
  }, [bodies, peers, input]);
  useEffect(() => {
    const top = Math.max(
      ...bodies.filter((b) => b.casePart).map((b) => b.box.max.z),
    );
    meshes.current.forEach((m, i) => {
      const b = bodies[i],
        lid = b.casePart && b.box.max.z === top;
      m.visible =
        !b.casePart || !(mode === '基板のみ' || (mode === '蓋を外す' && lid));
      m.position.copy(b.translation);
      if (b.casePart && mode === '分解') m.position.z = lid ? 20 : -16;
      const mat = m.material;
      if (mode === '断面') {
        const selected = bodies.find(
          (body) => !body.casePart && !body.peer && body.ref === focus,
        );
        const center = selected?.box.getCenter(new T.Vector3()).x ?? 0;
        mat.clippingPlanes = [
          new T.Plane(new T.Vector3(-1, 0, 0), center + cut),
        ];
      } else mat.clippingPlanes = null;
      mat.needsUpdate = true;
      mat.transparent = b.casePart && mode === '透過';
      mat.opacity = mat.transparent ? 0.22 : 1;
      mat.depthWrite = !mat.transparent;
      mat.color.set(
        b.casePart
          ? '#829cb4'
          : b.peer
            ? '#607eac'
            : hits.has(b.ref)
              ? '#e34429'
              : focus === b.ref
                ? '#ffb029'
                : b.ref === 'PCB'
                  ? '#097360'
                  : /^J|^H/.test(b.ref)
                    ? '#bdc7d2'
                    : '#283543',
      );
      mat.emissive.set(!b.peer && focus === b.ref ? '#723400' : '#000000');
    });
    draw.current();
  }, [mode, cut, bodies, focus, hits, home, offset.join()]);
  return (
    <div className="scene11">
      <div ref={el} className="viewport11" />
      <div className="modes11">
        {['透過', '蓋を外す', '基板のみ', '分解', '断面'].map((v) => (
          <button key={v} aria-pressed={mode === v} onClick={() => view(v)}>
            {v}
          </button>
        ))}
        <button onClick={() => reset(home + 1)}>視点を戻す</button>
      </div>
      {mode === '断面' && (
        <label className="cut11">
          X 断面　{cut} mm
          <input
            type="range"
            step=".1"
            min="-40"
            max="40"
            value={cut}
            onChange={(e) => setCut(+e.target.value)}
          />
        </label>
      )}
      <div className="caption11">
        {err ||
          (!bodies.length
            ? 'STEP を解析中…'
            : shown + '　／　ドラッグで回転・スクロールで拡大')}
      </div>
    </div>
  );
}
