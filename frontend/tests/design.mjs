import { test } from 'node:test';
import assert from 'node:assert/strict';
import { assess, propose } from './Design.ts';
function sample() {
  const cfg = propose([
    'pcb/a-v5.air-eda.zip',
    'pcb/a-v12.air-eda.zip',
    'eda/bom.csv',
    'enclosure/main.step',
    'pcb/p.step',
    'pcb/p.mech.json',
  ]);
  cfg.offset = [-29, -35, 3.8];
  cfg.rules.J1 = {
    axis: 'x',
    at: [0, -35],
    width: 10.4,
    tolerance: 0.2,
    target: 'USB-C',
  };
  const input = {
    air: {
      parts: [
        { refdes: 'J1', x: 100, y: 10, footprint_ref: 'USB' },
        { refdes: 'R1', footprint_ref: '0603' },
      ],
      components: [
        { refdes: 'R1', value: '5.1k', footprint_ref: '0603' },
        { refdes: 'J1', value: 'Type C', footprint_ref: 'USB' },
      ],
    },
    csv: 'References,Value,Footprint,Quantity\nPWR/J1 (/top/J1),Type C,USB,1\nR1,5.1k,0603,1\nJ3,SWD,ARM,1',
    mech: {
      parts: [
        {
          refdes: 'J1',
          origin: [29, 3.9],
          body_bounds: [
            [24.5, 0, 0],
            [33.5, 8, 4.7],
          ],
          footprint: 'USB',
        },
        { refdes: 'R1', footprint: '0603' },
      ],
      holes: [],
      board: { outline: [{ start: [0, 0], end: [58, 70] }] },
      step_sha256: 'abc',
    },
    stepHash: 'abc',
    shell: true,
    errors: [],
  };
  return { input, cfg };
}
test('separate schematic BOM and placement', () => {
  const { input, cfg } = sample();
  assert.equal(cfg.files.board, 'pcb/a-v12.air-eda.zip');
  const r = assess(input, cfg);
  assert.equal(r.issues.length, 1);
  assert.equal(r.issues[0].ref, 'J3');
  cfg.baseline = r.now;
  input.air.components[0].value = '33k';
  const changes = assess(input, cfg).issues.filter((i) => i.level === 'change');
  assert.deepEqual(
    changes.map((i) => i.ref),
    ['R1'],
  );
  assert.match(changes[0].title, /定数変更/);
});
test('mechanical dependency and stale machining data', () => {
  const { input, cfg } = sample();
  cfg.baseline = assess(input, cfg).now;
  input.mech.parts[0].origin = [37, 0.9];
  input.stepHash = 'changed';
  const issues = assess(input, cfg).issues;
  assert(issues.some((i) => i.ref === 'J1' && i.title.includes('8.00 mm')));
  assert(issues.some((i) => i.ref === 'STEP'));
  assert(issues.some((i) => i.ref === 'J1' && i.level === 'change'));
});
test('mismatching CAD board width and mounting hole', () => {
  const { input, cfg } = sample();
  input.cad = {
    params: { pcb_w: '60 mm', mount_x: '23.5 mm', mount_y: '29.5 mm' },
  };
  input.mech.holes = [{ mounting: true, refdes: 'H1', center: [6.5, 64.5] }];
  const r = assess(input, cfg);
  assert(r.issues.some((i) => i.title.includes('基板幅')));
  assert(r.issues.some((i) => i.ref === 'H1'));
});
