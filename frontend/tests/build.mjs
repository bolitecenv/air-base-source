import {chromium} from 'playwright-core';
import assert from 'node:assert/strict';
import {existsSync} from 'node:fs';
const browser=await chromium.launch({executablePath:'/usr/bin/chromium',args:['--no-sandbox','--disable-dev-shm-usage']});
const p=await browser.newPage({viewport:{width:1050,height:800}});
p.setDefaultTimeout(7000);
p.on('pageerror',e=>console.error(e.message));
await p.addInitScript(()=>{
 let pending={source:'sample'};
 const project={path:'/tmp/test',manifest:{id:'demo',title:'Demo',primary_mcu:'',modules:[{id:'design',path:'edit.sc',provider:'solidcraft',depends_on:[]},{id:'code',path:'firmware/main.cpp',provider:'code',depends_on:[]}],parts:[]},revision:'',stamp:'initial',hashes:{},affected:[]};
 window.calls=[];
 window.__TAURI__={core:{invoke:async(_, {op,args})=>{
   window.calls.push({op,args});
   switch(op){
   case 'pending':{const next=pending;pending=null;return next}
   case 'review_projects':case 'list':return [];
   case 'pick':case 'inspect':return project;
   case 'save':project.manifest=args.manifest;project.revision='saved';return project;
   case 'bom':return {mbom:args.manifest.parts};
   case 'launch':return args.id;
   }
 }}};
});
await p.route('**/*',route=>{const path=new URL(route.request().url()).pathname;return route.fulfill({path:'/dist'+(path==='/'?'/index.html':path)})});
const button=name=>p.getByRole('button',{name,exact:true}).click();
try{
 await p.goto('https://pdm.test/');
 await button('確認して進む');await button('登録');
 for(const [filter,edit] of [['CAD','SolidCraft で編集'],['コード・FW','VS Code で編集']]){
 await button(filter);await button(edit);await button('実行');
 }
 await button('製品構成・BOM');
 const input=p.locator('input[type=file]');
 await input.setInputFiles({name:'bad.csv',mimeType:'text/csv',buffer:Buffer.from('型番,数量\nX,0')});
 await p.getByRole('alert').waitFor();
 const real=existsSync('/bom.csv');
 await input.setInputFiles(real?'/bom.csv':{name:'sample.csv',mimeType:'text/csv',buffer:Buffer.from('型番,数量,単位,調達先,購入URL\n"ABC,1",2,袋,ABC,https://example.com')});
 const n=real?120:1;
 await p.getByLabel('所属する設計データ').selectOption('design');
 await button(n+' 行を追加');
 const row=p.locator('.part').first();
 await row.getByLabel('調達先',{exact:true}).fill('New supplier');
 assert.equal(await row.getByLabel('購入URL').inputValue(),'');
 assert.ok(await row.getByText(/変更前/).count());
 assert.ok(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
 await button('保存');await button('組立記録');
 await p.getByLabel('確認項目').fill('Review drawing');await button('手順に追加');
 await p.getByLabel('Review drawing').check();await button('保存');
 await button('HUB に掲載');await p.getByText('紹介文だけを送る・派生版を作る',{exact:true}).click();await button('派生版の下書きを開く');
 const result=await p.evaluate(()=>{const calls=window.calls;const m=calls.filter(c=>c.op==='save').at(-1).args.manifest;return [calls.filter(x=>x.op==='launch').map(x=>x.args.id),m.parts.length,m.assembly_steps[0].checked,calls.find(x=>x.op==='publish').args]});
 assert.deepEqual(result,[['design','code'],n,'initial',{title:'Demo',description:'',source:'sample'}]);
 console.log('PASS working copy, CAD and firmware launch requests, invalid BOM, '+n+' rows, replacement, checklist and publish payload');
} catch(e){console.log((await p.locator('body').innerText()).slice(0,350));throw e}finally{await browser.close()}
