import {useEffect,useRef,useState} from 'react'
type Item={title:string;id:string;type:string;provider:string;dependsOn:string[];pin?:{commit:string}}
type Catalog={items:Item[];unavailable:string[]}
const types:Record<string,string>={project:'作品',design:'回路・基板',tool:'ツール',device:'仮想デバイス',simulation:'シミュレーション'}
export function Community({invoke,close,title}:{invoke:<T>(op:string,args?:Record<string,unknown>)=>Promise<T>;close:()=>void;title?:string}){
 const modal=useRef<HTMLDialogElement>(null)
 const [data,set]=useState<Catalog>(),[error,fail]=useState(''),[q,search]=useState(title||''),[reload,refresh]=useState(0)
 useEffect(()=>{modal.current?.showModal()},[])
 useEffect(()=>{
   let alive=true
   fail('');set(undefined)
   invoke<Catalog>('public_catalog').then(v=>{if(alive)set(v)}).catch(e=>{if(alive)fail(String(e))})
   return ()=>{alive=false}
 },[reload])
 const matches=data?.items.filter(r=>[r.title,r.id,r.provider].join(' ').toLowerCase().includes(q.trim().toLowerCase()))
 const rows=matches?.filter(r=>!r.pin||!matches.some(parent=>parent.type==='project'&&r.dependsOn.includes(parent.id)))
 const open=(id='')=>void invoke('community',{id}).catch(e=>fail(String(e)))
 return <dialog className="air-community" ref={modal} onCancel={close} aria-label="公開作品を探す">
   <div className="row"><h2 className="grow">公開作品を探す</h2><button onClick={()=>open()}>HUBを開く ↗</button><button onClick={close}>閉じる</button></div>
   <div className="row"><input className="grow" type="search" autoFocus value={q} aria-label="公開作品を検索" placeholder="作品名・公開ID" onChange={e=>search(e.target.value)}/><button onClick={()=>search('')}>すべて表示</button><button onClick={()=>refresh(reload+1)}>再取得</button></div>
   <p role="status">{error||(data?(rows?.length+' 件'+(data.unavailable.length?' · 一部を取得できませんでした':'')):'取得中…')}　検索語はこのMac内だけで使用します。</p>
   {rows?.map(r=><article key={r.id}>
    <small>{types[r.type]} · {r.provider.toUpperCase()} {r.pin?.commit.slice(0,8)}</small>
    <div className="row"><strong className="grow">{r.title}</strong><button onClick={()=>open(r.id)}>公開ページを開く ↗</button></div>
    {data?.items.filter(x=>x.dependsOn.includes(r.id)||r.dependsOn.includes(x.id)).map(x=><button key={x.id} onClick={()=>r.type==="project"&&x.pin?open(x.id):search(x.id)}>↳ {types[x.type]} · {x.pin?x.pin.commit.slice(0,8)+' ↗':x.title}</button>)}
   </article>)}
 </dialog>
}
