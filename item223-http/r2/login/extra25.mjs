import {definitions,paramsFor} from './extra-routes.mjs'

const origin='https://compass.jinritemai.com'
const pages={homepage:'/shop',business:'/shop/business-part',experience:'/shop/ecology/experience-score'}
const byName=new Map(definitions.map(d=>[d.name,d]))
const keys=val=>Object.keys(val).sort()
const number=x=>Number.isFinite(x)?x:null
const dateText=x=>typeof x==='string'&&/^\d{4}[-/]?\d{2}[-/]?\d{2}$/.test(x)?x:null
const bool=x=>typeof x==='boolean'?x:null
function requireShape(valid){if(!valid)throw Error('unexpected_schema')}
function array(a){requireShape(Array.isArray(a));return a}
function object(a){requireShape(a&&typeof a==='object'&&!Array.isArray(a));return a}
function scalar(v){return typeof v==='boolean'||Number.isFinite(v)?v:null}
function metric(cell){
  const v=cell?.value
  return {unit:number(cell?.unit),value:number(v)}
}
function card(data,module){
  const rows=array(data.module_data?.[module]?.compass_general_multi_index_card_value?.data)
  requireShape(rows.length<=1)
  return rows.length?object(rows[0]):{}
}
function cardNumbers(data,module,codes){
  const row=card(data,module)
  const values={}
  for(const k of codes)if(Object.hasOwn(row,k))values[k]=metric(row[k]?.index_value?.value)
  requireShape(!keys(row).length||keys(values).length)
  return values
}
function groups(data,module){
  const row=card(data,module)
  return keys(row).map(key=>{
    const part=object(row[key]?.index_value)
    const label=part.extra_value?.group_name?.value_str
    const category=typeof label==='string'&&/^[\u4e00-\u9fa5、（）()\[\]A-Za-z0-9 +_.#|/,:-]{1,48}$/.test(label)?label:null
    const dimension=/^[a-zA-Z_\d:,.#|-]{1,96}$/.test(key)&&!/[0-9]{7,}/.test(key)?key:null
    return {category,dimension,
      amount:metric(part.value),ratio:metric(part.value_ratio)}
  })
}
function table(data,module,project){
  const table=object(data.module_data?.[module]?.compass_general_table_value)
  const rows=array(table.data)
  return {total:number(table.page_result?.total),rows:rows.map(r=>project(object(r.cell_info)))}
}
function tableNumbers(info,codes){
  return Object.fromEntries(codes.map(k=>[k,metric(info[k]?.index_values?.value)]))
}
export function reconcileTerminals(rows){
  const whole=rows.filter(r=>r.terminal==='整体')
  const parts=rows.filter(r=>r.terminal!=='整体')
  if(whole.length!==1 || !parts.length || parts.some(r=>!r.terminal) ||
    new Set(parts.map(r=>r.terminal)).size!==parts.length)return {verified:false,reason:'missing_or_duplicate_channel'}
  if(rows.some(r=>r.income_amt?.unit!==3||r.pay_cnt?.unit!==5||
    !Number.isSafeInteger(r.income_amt.value)||!Number.isSafeInteger(r.pay_cnt.value)))return {verified:false,reason:'missing_or_invalid_metric'}
  const fen=parts.reduce((s,r)=>s+r.income_amt.value,0)
  const orders=parts.reduce((s,r)=>s+r.pay_cnt.value,0)
  if(fen!==whole[0].income_amt.value||orders!==whole[0].pay_cnt.value)return {verified:false,reason:'total_mismatch'}
  return {verified:true,channels:parts.length,fen,orders}
}
const codes=a=>array(a).filter(s=>typeof s==='string'&&/^[A-Za-z0-9_-]{1,100}$/.test(s)).sort()
function payload(name,j){
  if(name==='libra'){requireShape(Object.hasOwn(j,'value'));return j.value}
  if(name==='portrait-tags'){
    requireShape(Object.hasOwn(j,'has_prodsale')||Object.hasOwn(j,'has_first_pay_order_pay'))
    return {has_prodsale:j.has_prodsale,has_first_pay_order_pay:j.has_first_pay_order_pay}
  }
  requireShape(Object.hasOwn(j,'data'))
  return j.data
}
// Each projection exposes only operational fields. No author identifiers, links,
// credentials or arbitrary customer/merchant records leave the worker.
const readers={
  'common-config':d=>({apis:array(d.api_configs).length,intervalRules:array(d.interval_config?.config).length,interval:number(d.interval_config.self_interval)}),
  'data-range':d=>({current:number(d.current_date),max:number(d.max_date),ranges:keys(object(d.data_range_map)).length,activities:array(d.activity_info??[]).length}),
  'dimensions':d=>{const a=array(d.dimension_config_list);return {dimensions:a.length,visible:a.filter(x=>x.is_display===true).length,codes:codes(a.map(x=>x.dimension_code))}},
  'page-metric':d=>({entries:keys(object(d)).length}),
  'libra':d=>{
    let parsed=d
    if(typeof d==='string'){
      try{parsed=JSON.parse(d)}catch{/* Some variants return a short label. */}
    }
    const flags={}
    function visit(v,path,level){
      if(level>4 || keys(flags).length>=20)return
      if(v && typeof v==='object'){
        for(const k of keys(v)){
          if(/^[a-zA-Z][a-zA-Z_-]{0,55}$/.test(k)&&!/token|secret|cookie|uid|password/i.test(k))visit(v[k],path?path+'.'+k:k,level+1)
        }
      }else if(typeof v==='boolean'||(Number.isSafeInteger(v)&&Math.abs(v)<10000)||/^(true|false|on|off|enabled|disabled|[0-9]{1,4})$/.test(v))flags[path||'enabled']=v
    }
    visit(parsed,'',0)
    return {type:typeof parsed,entries:parsed&&typeof parsed==='object'?keys(parsed).length:null,flags,value:scalar(parsed)}
  },
  'scene-metric':d=>({metrics:keys(object(d)).length,available:['income_amt','pay_cnt','net_income_amt','rfndsuc_amt_pay_time'].filter(k=>Object.hasOwn(d,k))}),
  'metric-config':d=>({groups:array(d.metric_group_list).length,default:bool(d.is_default),selected:codes(array(d.selected_metric_list).map(x=>x.metric_code))}),
  'bubble':d=>({entries:keys(object(d)).length}),
  'content-detail':d=>cardNumbers(d,'homepage_core_index',['live','video','artc_video','product_card','other_content']),
  'home-trend':d=>{
    const g=object(d.module_data?.homepage_core_index_trend?.unify_chart_info)
    const a=array(g.axis_data?.income_amt)
    return {unit:number(g.unit_type?.income_amt),points:a.map(p=>[typeof p.x_str==='string'&&/^[0-9/:.-]{1,16}$/.test(p.x_str)?p.x_str:null,number(p.y)])}
  },
  'profile-score':d=>array(d).map(r=>{
    const s=object(r.cell_info?.exp_score)
    return metric((s.exp_score_index_value??s.exp_score_index_values)?.index_values?.value)
  }),
  'live-rooms':d=>({count:array(d).length}),
  'module-list':d=>({groups:array(d.index_group_list).length,selected:codes(array(d.selected_index_list).map(x=>x.index_code)),default:bool(d.is_default)}),
  'shop-rank':d=>cardNumbers(d,'shop_rank',['pay_index_rank','artc_video_pay_index_rank','live_pay_index_rank','product_card_pay_index_rank','video_pay_index_rank']),
  'home-summary':d=>cardNumbers(d,'homepage_core_index',['income_amt','pay_amt','settlement_amt_pay_time','refund_amt_pay_time','refund_amt_rate','cost_amt','ad_costed_amt','real_commission','shop_serv_amt','subsidy_amt']),
  'category-mask':d=>({categories:array(d.cate_list).length,enabled:bool(d.switch)}),
  'portrait-tags':d=>({firstPayment:scalar(d.has_first_pay_order_pay),productSale:scalar(d.has_prodsale)}),
  'content-list':d=>table(d,'trade_content_account_analysis_content_list_v3',row=>tableNumbers(row,['income_amt','pay_amt','settlement_amt_pay_time','refund_amt_pay_time','rfndsuc_amt_pay_time','ad_costed_amt'])),
  'content-card':d=>groups(d,'get_trade_content_account_analysis_index_card_v3'),
  'operate-accounts':d=>table(d,'author_list',r=>({authors:array(r.author_info?.author_list).length})),
  'trade-pie':d=>groups(d,'trade_core_index_pie_and_bar'),
  'terminals':d=>{
    const out=table(d,'trade_terminal_list_v2',row=>{
    const label=row.terminal_name?.value?.value_str
    return {terminal:typeof label==='string'&&/^[\u4e00-\u9fa5、（）A-Za-z0-9+]{1,30}$/.test(label)?label:null,...tableNumbers(row,['income_amt','pay_cnt','income_amt_terminal_ratio','settlement_amt_pay_time','refund_amt_pay_time'])}
    })
    return {...out,reconciliation:reconcileTerminals(out.rows)}
  },
  'rights':d=>{
    const ord=object(d.ecologyOrder),rights=object(d.ecologyRights)
    return {start:dateText(ord.statsBeginDate),end:dateText(ord.statsEndDate),orders:number(ord.orderCount),paid:number(ord.payOrderCount),abnormal:number(ord.abnormalOrderCount),score:number(rights.experienceScore),rights:array(rights.rights).length}
  },
  'score-overview':d=>{
    const out={date:dateText(d.done_info?.done_date),available:bool(d.has_data)}
    if(d.has_data!==false){
      const s=object(d.formal_score_info)
      for(const k of ['experience_score','goods_score','logistics_score','service_score'])out[k]=number(s[k]?.score)
    }
    return out
  },
  'score-version':d=>({version:/^v[0-9.]+$/.test(d.switch_key)?d.switch_key:null,enabled:bool(d.switch),preview:bool(d.preview),switchDate:dateText(d.switch_date)})
}
export function summarize(name,body){
  const data=payload(name,body)
  requireShape(byName.has(name))
  if(data===null || data==='' || (typeof data==='object'&&!keys(data).length))return {empty:true,value:null}
  const value=readers[name](data)
  const empty=Array.isArray(value)?!value.length:!keys(value).length||value.rows?.length===0||value.points?.length===0||value.available===false
  return {empty:Boolean(empty),value}
}
function classify(j,http){
  if(http!==200)return 'http_'+http
  if(j?.code==='10001010A')return 'platform_risk'
  if(!j||j.st!==0)return 'business_error'
  return 'ok'
}
export async function readExtra(api,date,name){
  const def=byName.get(name)
  if(!def)throw Error('route')
  const params=paramsFor(def,date)
  const row={name,title:def.title,path:def.path,page:def.page,params}
  let res
  try{
    res=await api.get(origin+def.path,{params,maxRedirects:0,timeout:16000,
      headers:{Accept:'application/json',Referer:origin+pages[def.page]}})
    row.http=res.status()
    const body=res.headers()['content-type']?.includes('json')?await res.json():null
    row.status=classify(body,row.http)
    row.st=Number.isInteger(body?.st)?body.st:null
    if(row.status!=='ok'){
      if(/^[A-Za-z0-9_-]{1,20}$/.test(String(body?.code??'')))row.code=body.code
      return row
    }
    const projected=summarize(name,body)
    Object.assign(row,projected)
    return row
  }catch(e){
    row.status=e.message==='unexpected_schema'?'unexpected_schema':e.name==='TimeoutError'?'timeout':'request_failed'
    return row
  }finally{await res?.dispose().catch(()=>{})}
}
export function isExtra(name){return byName.has(name)}
