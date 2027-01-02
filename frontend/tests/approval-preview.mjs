import {chromium} from 'playwright-core'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
const browser=await chromium.launch({executablePath:'/usr/bin/chromium',args:['--no-sandbox']})
try{
 for(const same of [true,false]){
 const page=await browser.newPage()
 page.setDefaultTimeout(8000)
 const messages=[],ops=[]
 let ticket={approval:'example',localProject:'/sample',projectId:'one'}
 await page.exposeFunction('ipc',async(op,a)=>{
 ops.push(op)
 switch(op){
 case 'pending':{let current=ticket;ticket=null;return current}
 case 'list':return []
 case 'inspect':return {path:'/sample',manifest:{slug:'demo',id:'one',title:'Demo',modules:[],parts:[],primary_mcu:''},revision:'1',stamp:'initial',hashes:{},affected:[]}
 case 'review_repo':return 'https://github.com/demo/board'
 case 'gh_inspect':return {repo:a.repo,head:'a'.repeat(40),branch:'main',login:'user',permission:'ADMIN',entries:[{name:'design.json',mode:33188},...(same?[{name:'system-bom.json',mode:33188}]:[])]}
 case 'approval_receipt':messages.push(a);return null
 default:return null
 }})
 await page.addInitScript(()=>{window.__TAURI__={core:{invoke:(_,x)=>window.ipc(x.op,x.args)}}})
 await page.route('**/*',route=>{
 const url=new URL(route.request().url()),name=url.pathname.split('/').pop()
 if(url.hostname==='raw.githubusercontent.com')return route.fulfill({body:readFileSync('/sample/'+name),headers:{'access-control-allow-origin':'*'}})
 if(url.hostname!=='app.test')return route.abort()
 return route.fulfill({path:'/dist'+(url.pathname==='/'?'/index.html':url.pathname)})})
 await page.goto('https://app.test/')
 await page.getByText(/未承認・未送信/).waitFor()
 assert.equal(await page.getByRole('button',{name:'GitHub にアップロード'}).count(),0)
 assert.equal(await page.locator('input[type=checkbox]:enabled').count(),0)
 assert.equal(messages.length,1)
 assert.equal(messages[0].result.state,'approval_ready')
 assert.equal(messages[0].result.changes,same?0:1)
 assert.ok(!ops.some(x=>['gh_create','gh_publish','review_handoff','publish','save'].includes(x)))
 console.log('PASS approval preview, changes',messages[0].result.changes)
 await page.close()
 }
}finally{await browser.close()}
