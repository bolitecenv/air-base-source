import {chromium} from 'playwright-core';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const browser=await chromium.launch({executablePath:'/usr/bin/chromium',args:['--no-sandbox']})
try{
 for(const fixture of ['sample','single','create']){
 const page=await browser.newPage({viewport:{width:1100,height:800}})
 page.setDefaultTimeout(5000)
 const writes=[],fresh=fixture==='create'
 const source=JSON.parse(readFileSync('/'+(fresh?'sample':fixture)+'/design.json'))
 await page.exposeFunction('ipc',async(op,a)=>{
 switch(op){
 case 'list':return []
 case 'review_projects':return source.boards
 case 'review_export':return JSON.parse(readFileSync('/sample/'+a.id+'.view.json'))
 case 'pick':return {path:'/work',manifest:{id:'demo',title:'Demo',modules:[],parts:[],primary_mcu:''},revision:'1',stamp:'initial',hashes:{},affected:[]}
 case 'gh_create':case 'gh_inspect':return {repo:a.repo,login:'me',permission:'ADMIN',branch:'main',head:'1'.repeat(40),entries:fresh?null:[{name:'design.json',mode:33188}]}
 case 'gh_publish':writes.push(a.files);return '2'.repeat(40)
 case 'review_handoff':return 'https://air-base-hub.com/prepare-design?commit='+a.commit
 case 'bom':return {mbom:[]}
 default:return null
 }})
 await page.addInitScript(()=>{window.__TAURI__={core:{invoke:(_,x)=>window.ipc(x.op,x.args)}}})
 await page.route('**/*',r=>{
 const u=new URL(r.request().url()),file=u.pathname.split('/').pop()
 if(u.hostname==='raw.githubusercontent.com'){
 const match=writes.flat().find(x=>x.path===file)
 return r.fulfill({headers:{'access-control-allow-origin':'*'},...(match?{body:match.raw}:{path:'/'+fixture+'/'+file})})}
 if(u.hostname!=='app.test')return r.abort()
 return r.fulfill({path:'/dist'+(u.pathname==='/'?'/index.html':u.pathname)})})
 const press=name=>page.getByRole('button',{name,exact:true}).click()
 await page.goto('https://app.test/')
 try{
 await press('フォルダを開く');await press('HUB に掲載')
 if(fresh)await page.getByLabel('掲載方法').selectOption('create')
 await page.getByLabel('GitHub 公開先').fill('me/control')
 await press(fresh?'作成を確認':'接続を確認')
 if(fresh){
 for(const b of source.boards){
 await page.getByLabel('追加する設計').selectOption(b.id)
 await press('生成して追加')
 await page.getByText(/生成済み/).first().waitFor()
 }
 await press('公開ファイルを確認')
 for(const file of ['main.view.json','io.view.json','design.json','system-bom.json']){
 await page.getByRole('button',{name:new RegExp('追加.*'+file)}).click()
 await page.getByLabel(file+' の内容を承認').check()
 }
 await page.getByLabel(/再配布権/).check()
 assert.equal(writes.length,0)
 await press('GitHub にアップロード')
 await page.getByLabel('引き継ぎ URL').waitFor()
 assert.equal(writes.length,1)
 assert.equal(writes[0].length,4)
 assert.ok(writes[0].every(x=>x.hash===x.approved))
 console.log('PASS simulated new repo and four approved files in one commit')
 await page.close()
 continue
 }
 await press('公開ファイルを確認')
 const approve=page.getByLabel('system-bom.json の内容を承認')
 const submit=page.getByRole('button',{name:'GitHub にアップロード'})
 assert.ok(await submit.isDisabled())
 await approve.check()
 assert.ok(await submit.isDisabled())
 await page.getByLabel('統合 BOM').uncheck()
 assert.equal(await submit.count(),0)
 await page.getByLabel('統合 BOM').check()
 await press('公開ファイルを確認')
 assert.ok(!await approve.isChecked())
 await approve.check()
 await page.getByLabel(/再配布権/).check()
 assert.equal(writes.length,0)
 await submit.click()
 await page.getByLabel('引き継ぎ URL').waitFor()
 assert.equal(writes.length,1)
 const [x]=writes[0]
 assert.equal(writes[0].length,1)
 assert.equal(x.approved,x.hash)
 assert.equal(x.path,'system-bom.json')
 const items=JSON.parse(x.raw).items
 assert.equal(items.length,fixture==='sample'?2:26)
 assert.equal(new Set(items.flatMap(t=>t.boards.map(b=>b.id))).size,source.boards.length)
 assert.ok(!/lcsc|price|supplier|cost/.test(x.raw))
 console.log('PASS',fixture,items.length,items.reduce((s,t)=>s+t.quantity,0),x.hash)
 }catch(e){console.error((await page.locator('body').innerText()).slice(-650));throw e}
 await page.close()
 }
}finally{await browser.close()}
