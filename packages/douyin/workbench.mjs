import {httpFailure} from '../shared/http-status.mjs'
import {readFileSync} from 'node:fs'
import {request} from 'playwright-core'
import {unpack} from './douyin-session.mjs'
import {readMetrics,windowFor,dailyScope,validBody} from './workbench-values.mjs'
import {readParcels} from './parcels.mjs'
const site='https://fxg.jinritemai.com'
const qualification='/center/qualification/shop/info'
const tabs=JSON.parse(readFileSync(new URL('./workbench-catalog.json',import.meta.url),'utf8'))
const fail=msg=>{throw Error(msg)}
const err=reason=>({status:'unavailable',reason})
const allowedQuery=new Set(['page','pageSize','create_time_start','create_time_end','invoice_status_desc','comment_time_from','comment_time_to','status_filter','order','order_by','source','tab','tabcnt_version','fields','aftersale_platform_source'])
function clean(args){
 return Object.fromEntries(Object.entries(args).filter(([k,v])=>allowedQuery.has(k)&&/^[\w,.-]{0,1300}$/.test(v)))
}
async function direct(ctx,tab,ep,params,date,ids){
 if(!tabs.includes(tab)||!tab.endpoints.includes(ep))fail('invalid_request')
 const opts={maxRedirects:0,timeout:14000,headers:{Referer:site+tab.path,Accept:'application/json'}}
 const search=ep.path==='/after_sale/pc/list'
 if(search&&!dailyScope(ep.id,params,date))fail('invalid_request')
 // This fixed POST only searches the after-sale list, with no action or order identifiers.
 const res=search?await ctx.request.post(site+ep.path,{...opts,data:params}):
   await ctx.request.get(site+ep.path,{...opts,params:clean(params)})
 try{
   if([401,403,429].includes(res.status()))fail(httpFailure(res.status()))
   if(!res.ok())return err('http_'+res.status())
   const j=await res.json()
   if(search&&validBody(j))recordOwners(j,ids)
   return {...readMetrics(ep.id,params,j,date),transport:'http',http:res.status(),st:j.st??null}
 }finally{await res.dispose()}
}
function recordOwners(j,ids){
 for(const x of j.data?.items??[]){
  const code=String(x.after_sale_info?.shop_id??'')
  if(/^[1-9]\d{3,19}$/.test(code))ids.add(code)
 }
}

async function verify(api,shop,ids){
 // The merchant page always sends these query parameters; without them the
 // endpoint answers code 1000004 ("参数解析错误") even with a valid session.
 const res=await api.get(site+qualification,{headers:{Accept:'application/json',Referer:site+'/'},
   params:{appid:'1',_bid:'1',version:'1'},maxRedirects:0,timeout:14000})
 try{
   if(!res.ok())fail(httpFailure(res.status?.()))
   if(!res.headers()['content-type']?.includes('json'))fail('identity_unverified')
   const j=await res.json()
   if(!validBody(j)){
     const code=[j.code,j.st,j.errno].find(x=>Number.isInteger(x)&&x!==0)
     fail(code==null?'identity_unverified':'identity_code_'+code)
   }
   if(!j.data?.shop_name)fail('identity_unverified')
   if(j.data.shop_name.trim()!==shop)fail('wrong_shop')
   const id=String(j.data.shop_id??'')
   // Some successful qualification replies only identify the shop by name.
   // Never use a cached ID as proof, or continue after a rejected request.
   if(id===''){
     const {checkIdentity}=await import('../feige/feige.mjs')
     await checkIdentity({request:api},{shop},ids)
     return 'qualification+feige_currentuser'
   }
   if(!/^[1-9]\d{3,19}$/.test(id))fail('identity_unverified')
   ids.add(id)
   if(ids.size>1)fail('wrong_shop')
 }finally{await res.dispose()}
}
function input(key,date){
 const {start,end}=windowFor(date)
 switch(key){
   case 'orders.daily':case 'invoices.daily':return {page:0,pageSize:20,create_time_start:start,create_time_end:end}
   case 'reviews.daily':return {page:0,pageSize:20,status_filter:0,comment_time_from:start,comment_time_to:end}
   case 'aftersales.daily':case 'aftersales.returns':return {page:1,pageSize:20,apply_time_start:start,apply_time_end:end,
     after_sale_status:'',after_sale_type:key.endsWith('.returns')?'return':''}
   case 'invoices.list':return {page:0,pageSize:20,invoice_status_desc:'wait_blue',create_time_start:start-28*86400,create_time_end:end+86400}
   default:return {}
 }
}
async function inspect(ctx,tab,job,ids){
 const endpoints=[]
 for(const ep of tab.endpoints.filter(e=>job.selection.some(t=>t==='all'||t===tab.key||t===e.id))){
   const value=tab.key==='parcels'?await readParcels(ctx.request,ep.id,job.date,ids):
      await direct(ctx,tab,ep,input(ep.id,job.date),job.date,ids)
   if(ids.size>1)fail('wrong_shop')
   if(ep.id==='invoices.list'&&value.metrics)value.period='http_30_days'
   endpoints.push({...ep,asAt:new Date().toISOString(),...value})
 }
 const status=endpoints.every(e=>e.status==='unavailable')?'unavailable':
   endpoints.every(e=>['ok','empty'].includes(e.status))?'ok':'partial'
 return {key:tab.key,name:tab.name,path:tab.path,status,endpoints,transport:'http'}
}
export async function run(job,make=opts=>request.newContext(opts)){
 const selected=tabs.filter(t=>job.selection.some(x=>x==='all'||x===t.key||t.endpoints.some(e=>x===e.id)))
 if(!selected.length&&!job.identityOnly)fail('invalid_request')
 const {cookies}=unpack(job.cookies)
 if(!cookies.length)fail('expired')
 const ctx={request:await make({storageState:{cookies,origins:[]},ignoreHTTPSErrors:false})}
 const ids=new Set(job.shopId?[job.shopId]:[]),sections=[]
 const merchant=selected.some(t=>t.key!=='feige')
 try{
   if(job.identityOnly){
     await verify(ctx.request,job.shop,ids)
     if(ids.size!==1)fail('identity_unverified')
     const owner={name:job.shop,id:[...ids][0]}
     return {verified:true,before:owner,after:owner}
   }
   if(job.chat){
     if(merchant)fail('invalid_request')
     return await (await import('../feige/feige.mjs')).readFeige(ctx,selected[0],job,ids)
   }
   const source=merchant?await verify(ctx.request,job.shop,ids):'feige_currentuser'
   for(const tab of selected){
     if(tab.key==='feige')sections.push(await (await import('../feige/feige.mjs')).readFeige(ctx,tab,job,ids))
     else sections.push(await inspect(ctx,tab,job,ids))
   }
   if(merchant)await verify(ctx.request,job.shop,ids)
   if(ids.size>1)fail('wrong_shop')
   const owner={name:job.shop,id:[...ids][0]??null}
   const verified=sections.some(r=>r.status!=='unavailable')
   return {mode:'douyin_workbench',transport:'http',verified,complete:sections.every(r=>r.status==='ok'),
     before:owner,after:owner,identitySource:source??'qualification',
     ...(verified?{sections}:{reason:'no_verified_sections'})}
 }finally{await ctx.request.dispose()}
}
