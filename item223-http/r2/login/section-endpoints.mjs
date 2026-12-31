// Read only the requested, allowlisted responses from the verified merchant tab.
// Table summaries deliberately exclude names, account IDs, images and external links.
import {summarize} from './extra25.mjs'
import {audienceCounts} from './section-values.mjs'
import {trend} from './observe.mjs'
import {scoreTrend,scoreOverview} from './compass-score.mjs'

const tables={
 'video.supply':['core_data_0',['published_item_cnt','watch_cnt','watched_item_cnt','bind_product_cnt']],
 'video.list':['core_data_0',['watch_cnt','pay_amt','live_pay_amt','search_pay_amt','refund_amt','lead_shop_pay_amt']],
 'video.products':['video_product_rank',['pay_amt','pay_cnt','pay_ucnt','product_show_cnt','product_click_cnt']],
 'video.authors':['video_author_rank',['pay_amt','pay_cnt','pay_ucnt','watch_cnt','product_show_cnt']],
 'marketing.activities':[null,['pay_amt','product_show_pv','refund_amt','gpm','product_click_ratio']],
}
const aggregates={
 'live.rooms':null,'product.list':null,'card.products':null,
 'trade.overview':null,'search.overview':null,
 'video.overview':m=>m.code!=='video_list_total',
 'marketing.participation':m=>m.code.startsWith('apply_'),
 'marketing.totals':m=>!m.code.startsWith('apply_'),
 'market.benchmark':m=>m.code==='self_rank'
}
const ok=value=>({status:'ok',value})
const unavailable=reason=>({status:'unavailable',reason})
const empty=()=>({status:'empty',value:[]})
const count=n=>Number.isSafeInteger(n)&&n>=0?n:null
function numeric(v){
 if(!v||!Number.isFinite(v.value)||![2,3,4,5,'number','price','ratio'].includes(v.unit))return null
 if([3,'price'].includes(v.unit))return {unit:'元',value:v.value/100}
 if([4,'ratio'].includes(v.unit))return {unit:'%',value:Number((v.value*100).toFixed(4))}
 return {unit:v.unit===2?'秒':'数值',value:v.value}
}
function readRows(data,codes){
 const page=data?.page_result
 const total=count(page?.total)
 const items=data?.data??data?.list
 if(total===0&&items==null)return empty()
 if(!Array.isArray(items))return unavailable('unknown_list')
 if(total!==null&&(items.length>total||total>0&&!items.length))return unavailable('count_unverified')
 if(!items.length)return total===0?empty():unavailable('missing_total')
 const rows=items.slice(0,50).map(x=>{
   const cells=x.cell_info??x
   const row={}
   for(const key of codes){
     const col=cells[key]?.[key+'_index_values']??cells[key]
     const val=numeric(col?.index_values?.value??col?.index_value?.value??col?.value)
     if(val)row[key]=val
   }
   return row
 })
 const informative=rows.some(row=>Object.keys(row).length>0)
 return {status:informative?'ok':'partial',value:{total,page:count(page?.page_no),returned:items.length,rows:informative?rows:[]},
   ...(informative?{}:{reason:'counts_only'})}
}
function readEndpoint(ep,body,result,date,hits){
 const key=ep.id
 if(Object.hasOwn(aggregates,key)){
   const metrics=result.metrics.filter(aggregates[key]??(()=>true))
   if(!metrics.length)return unavailable(result.reason??'no_values')
   let status=result.status
   if(key==='marketing.participation'||key==='marketing.totals'){
     const present=metrics.filter(m=>Number.isFinite(m.value)).length
     if(!present)return unavailable('no_verified_values')
     status=present===3?'ok':'partial'
   }
   return {status,metrics,...(result.pagination?{pagination:result.pagination}:{}),...(result.note?{note:result.note}:{})}
 }
 const modules=body.data?.module_data
 if(Object.hasOwn(tables,key)){
   const [module,codes]=tables[key]
   const data=module?modules?.[module]?.compass_general_table_value:body
   return readRows(data,codes)
 }
 switch(key){
   case 'search.optimize':{
     const d=body.data
     const total=count(d?.page_result?.total)
     if(!d||(!Array.isArray(d.product_list)&&!(d.product_list==null&&total===0)))return unavailable('unknown_list')
     const returned=d.product_list?.length??0
     const page=count(d.page_result?.page_no)
     const size=count(d.page_result?.page_size)
     if(total===null)return unavailable('missing_total')
     if(returned>total||(!returned&&total>0))return unavailable('count_unverified')
     if(size!==null&&size>0&&returned!==Math.min(size,total))return unavailable('count_unverified')
     if(!total)return empty()
     if(page!==1)return unavailable('wrong_page')
     return ok({total,returned,page,pageSize:size,range:{begin:date,end:date},recommendations:count(d.optimize_list?.length)})
   }
   case 'trade.terminals':
   case 'trade.mix':
   case 'experience.rights':{
     const which={'trade.terminals':'terminals','trade.mix':'trade-pie','experience.rights':'rights'}[key]
     const data=summarize(which,body)
     if(data.empty)return key==='experience.rights'?unavailable('empty_response'):empty()
     if(which==='terminals'&&!data.value.reconciliation.verified)return unavailable('total_mismatch')
     return ok(data.value)
   }
   case 'trade.trend':{
     const chart=trend(body.data)
     return chart?.label==='昨日成交金额'?ok(chart):unavailable('no_dated_series')
   }
   case 'search.trend':{
     if(result.reason==='search_amount_conflict')return unavailable('search_amount_conflict')
     const g=modules?.mall_search_core_data_trend?.unify_chart_info
     const points=g?.axis_data?.pay_amt
     if(!Array.isArray(points)||g.unit_type?.pay_amt!==3)return unavailable('no_dated_series')
     if(!points.length)return empty()
     const day=date.replaceAll('-','/')
     if(points.length!==1||![day,day.slice(5),date].includes(points[0]?.x_str))return unavailable('no_dated_series')
     if(!Number.isSafeInteger(points[0].y))return unavailable('invalid_amount')
     return ok({date,unit:'元',series:[[points[0].x_str,points[0].y/100]]})
   }
   case 'marketing.trend':return result.dailyPayment?.date===date?ok(result.dailyPayment):unavailable('no_dated_series')
   case 'experience.trend':{
     if(result.reason==='score_conflict')return unavailable('score_conflict')
     const entry=scoreTrend(body.data,date)
     return entry.reason?{status:'unavailable',...entry}:ok({date,score:entry.score})
   }
   case 'experience.overview':{
     if(result.reason==='score_conflict')return unavailable('score_conflict')
     const entry=scoreOverview(body.data,date)
     if(entry.reason)return {status:'unavailable',...entry}
     const d=summarize('score-overview',body)
     return ok({...d.value,date:entry.reportedDate.replaceAll('-','')})
   }
   case 'audience.accounts':{
     const options=audienceCounts(body)
     if(!options)return unavailable('invalid_account_list')
     return options.choices?ok(options):empty()
   }
   case 'market.ranking':{
     const table=modules?.search_shop_rank?.compass_general_table_value
     const scalar=c=>(c?.index_values?.value??c?.index_value?.value??c?.value)?.value
     const own=table?.data?.filter(x=>scalar(x.cell_info?.is_self)===1)
     if(own?.length!==1)return unavailable('no_self_row')
     const rank=scalar(own[0].cell_info?.rank)
     const values=result.metrics.filter(m=>m.code!=='self_rank')
     return rank>0&&values.length?ok({rank,metrics:values}):unavailable('no_self_row')
   }
   case 'market.range':{
     const bins=body.range_list?.pay_amt
     if(!Array.isArray(bins))return unavailable('unknown_range')
     if(!bins.length)return empty()
     const bound=c=>Number.isFinite(c?.value)&&Number.isInteger(c.unit)?{raw:c.value,sourceUnit:c.unit}:null
     const bands=bins.map(b=>({lower:bound(b.index_values?.extra_value?.lower),upper:bound(b.index_values?.extra_value?.upper)}))
     if(bands.some(b=>!b.lower||!b.upper||b.lower.sourceUnit!==b.upper.sourceUnit||b.lower.raw>b.upper.raw))return unavailable('unknown_range')
     return ok({code:'pay_amt',bands})
   }
   default:return unavailable('unknown_endpoint')
 }
}
export function selectEndpoints(def,hits,result,selection,date){
 const requested=def.endpoints.filter(e=>selection?.includes(e.id))
 if(!requested.length)return result
 const endpoints=requested.map(e=>{
   const found=hits.filter(h=>h.route===e.path)
   const successful=found.filter(h=>h.http===200&&h.j.st===0)
   const base={id:e.id,title:e.title,path:e.path}
   if(!successful.length){
     const hit=found[0]
     return {...base,...unavailable(hit?'platform_error':'not_observed'),st:Number.isSafeInteger(hit?.j?.st)?hit.j.st:null,
       ...(hit?{http:hit.http}:{}),...(hit?.errorKind?{errorKind:hit.errorKind}:{})}
   }
   try{
     const row=readEndpoint(e,successful[0]?.j,result,date,successful)
     return {...base,...row}
   }
   catch{return {...base,...unavailable('unexpected_schema')}}
 })
 const includeSection=selection.includes(def.key)
 const allowed=new Set(requested.map(e=>e.path))
 const selected=includeSection?{...result}:{date:result.date,sources:result.sources.filter(s=>allowed.has(s.path))}
 const states=endpoints.map(e=>e.status)
 if(includeSection)states.push(result.status)
 const status=states.every(s=>s==='unavailable')?'unavailable':states.some(s=>s==='partial'||s==='unavailable')?'partial':states.every(s=>s==='empty')?'empty':'ok'
 if(!includeSection && result.direct && result.direct.checks?.some(c=>allowed.has(c.path)))selected.direct=result.direct
 if(!includeSection && result.note)selected.note=result.note
 return {...selected,status,endpoints}
}
