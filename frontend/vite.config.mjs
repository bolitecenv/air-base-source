// occt-import-js 0.0.23 ships dynamic Emscripten bindings. Keep the desktop
// CSP strict by marshalling the two synchronous call paths with closures.
import { readFileSync } from 'node:fs';
import { defineConfig } from 'vite';
function invoke(
  humanName,
  argTypes,
  classType,
  cppInvokerFunc,
  cppTargetFunc,
  isAsync,
) {
  if (isAsync) throw Error('Unexpected async CAD binding');
  const first = classType != null && argTypes[1] != null ? 1 : 2;
  return function (...args) {
    if (args.length !== argTypes.length - 2)
      throw Error(humanName + ' argument count');
    const values = first === 1 ? [this, ...args] : args;
    const cleanup = [];
    try {
      const wire = values.map((v, i) =>
        argTypes[i + first].toWireType(cleanup, v),
      );
      const result = cppInvokerFunc(cppTargetFunc, ...wire);
      if (argTypes[0].name !== 'void') return argTypes[0].fromWireType(result);
    } finally {
      while (cleanup.length) {
        const v = cleanup.pop();
        cleanup.pop()(v);
      }
    }
  };
}
export default defineConfig({
  plugins: [
    {
      name: 'occt-licenses',
      generateBundle() {
        for (const fileName of [
          'license.occt-import-js.txt',
          'license.occt.txt',
        ])
          this.emitFile({
            type: 'asset',
            fileName,
            source: readFileSync(
              'node_modules/occt-import-js/dist/' + fileName,
            ),
          });
      },
    },
    {
      name: 'occt-static-bindings',
      enforce: 'pre',
      transform(code, id) {
        if (!id.endsWith('/occt-import-js/dist/occt-import-js.js')) return;
        const fn = invoke
          .toString()
          .replace(/^function invoke\(/, 'function craftInvokerFunction(');
        const out = code
          .replace(
            /function craftInvokerFunction\(.*?\}var ensureOverloadTable=/s,
            fn + 'var ensureOverloadTable=',
          )
          .replace(
            'newFunc(Function,params)(...args)',
            `function(obj,func,destructorsRef,ptr){
 const values=types.map(t=>{const x=t.readValueFromPointer(ptr);ptr+=t.argPackAdvance;return x});
 const result=kind===1?Reflect.construct(func,values):func.apply(obj,values);
 if(!retType.isVoid)return emval_returnValue(retType,destructorsRef,result);
 }`,
          );
        if (out.includes('newFunc(Function,') || out === code)
          throw Error('Review updated OCCT bindings');
        return out;
      },
    },
  ],
  optimizeDeps: { exclude: ['occt-import-js'] },
});
