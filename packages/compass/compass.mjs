import {httpFailure} from '../shared/http-status.mjs'
// Standalone HTTPS with a verified store session.
import { request } from 'playwright-core'
import { gunzipSync } from 'node:zlib'
const origin='https://compass.jinritemai.com'
const details='/governance/compass/getSubScoreMetricsV10'
const account='/ecomauth/loginv1/get_account_info'
const catalog='/compass_api/config_center/shop/index_config'
const trade='/compass_api/shop/common/homepage/core_index_v3'
const common={module_id:'500229',page_id:'20906',exp_version:'v10'}
const fields=['income_amt','pay_cnt','net_income_amt','net_pay_cnt','rfndsuc_amt_pay_time','refund_order_cnt_pay_time','refund_amt_rate','received_return_good_amt_rate_pay_time']
const fail=reason=>{throw new Error(reason)}
function decode(value){
  const parsed=value.startsWith('v2.')?JSON.parse(gunzipSync(Buffer.from(value.slice(3),'base64'),{maxOutputLength:12*1024*1024})):JSON.parse(value)
  const cookies=(Array.isArray(parsed)?parsed:parsed.cookies).filter(c=>
    ['.jinritemai.com','compass.jinritemai.com','.compass.jinritemai.com'].includes(c.domain)
    && (c.expires===-1||c.expires>Date.now()/1000))
  return {cookies,origins:[]}
}
export function metrics(groups){
  const byCode=new Map()
  function visit(g){
    for(const m of g.index_list||[]){
      if(!/^[a-zA-Z]\w{0,127}$/.test(m.index_code))continue
      if(fields.includes(m.index_code)){
        if(byCode.has(m.index_code))fail('duplicate_metric')
        byCode.set(m.index_code,{name:m.index_name,unit:m.index_unit})
      }
    }
    for(const child of g.index_group_list||[])visit(child)
  }
  for(const g of groups)visit(g)
  return byCode
}
function dayString(date){return date.replaceAll('-','/')+' 00:00:00'}
export function parseCard(data,selected){
  const card=data.module_data?.homepage_core_index?.compass_general_multi_index_card_value
  if(card?.data?.length!==1)fail('missing_card')
  const row=card.data[0]
  const result=[]
  for(const [code,meta] of selected){
    const v=row[code]?.index_value?.value
    const unit=({3:'price',4:'ratio',5:'number'})[v?.unit]??v?.unit
    const valid=unit===meta.unit && ['price','number','ratio'].includes(unit) && Number.isFinite(v?.value) && (unit!=='number'||Number.isSafeInteger(v.value))
    result.push({code,name:meta.name,unit:meta.unit,sourceUnit:v?.unit??null,
      raw:valid?v.value:null,display:!valid?null:unit==='price'?(v.value/100).toFixed(2):unit==='ratio'?(v.value*100).toFixed(2)+'%':String(v.value)})
  }
  return result
}
export async function probe(req,make=opts=>request.newContext(opts)){
  const {shop,date}=req
  const out={target:shop,date,mode:'saved_cookie_http',transport:'http',verified:false,checks:[]}
  let api
  async function get(path,params,step){
    if(![details,account,catalog,trade,'/compass_api/shop/common/trade/core_trend_v3','/compass_api/shop/common/trade/core_index_v3','/governance/compass/getTrendByVersion'].includes(path))fail('route')
    const check={step}
    out.checks.push(check)
    const ref=path.startsWith('/governance/')?'/shop/ecology/experience-score':path.includes('/common/trade/')?'/shop/business-part':'/shop'
    const res=await api.get(origin+path,{params,maxRedirects:0,timeout:18000,headers:{Accept:'application/json',Referer:origin+ref}})
    check.http=res.status()
    if(!res.ok())fail(httpFailure(check.http))
    if(!res.headers()['content-type']?.includes('json'))fail('not_json')
    const obj=await res.json()
    check.st=Number.isSafeInteger(obj.st)?obj.st:null
    if(check.st!==0 || !obj.data){
      if(/^[A-Za-z0-9_-]{1,20}$/.test(String(obj.code??'')))check.code=obj.code
      if(obj.code==='10001010A')fail('platform_risk')
      fail('platform_rejected')
    }
    return obj.data
  }
  async function identity(step){
    const acct=await get(account,{login_source:'compass'},step+'_account')
    const name=acct.account_name?.trim()
    if(!name)fail('missing_identity')
    if(name!==shop)fail('wrong_shop')
    if(req.identityOnly){
      const id=String(acct.account_id??'')
      if(!/^[1-9]\d{0,19}$/.test(id))fail('missing_identity')
      out[step]={name,id}
      return id
    }
    const data=await get(details,common,step+'_shop')
    const id=typeof data.shop_id==='string'&&/^\d+$/.test(data.shop_id)?data.shop_id:Number.isSafeInteger(data.shop_id)?String(data.shop_id):null
    if(!id || id==='0' || String(acct.account_id)!==id || (data.shop_name&&data.shop_name!==shop))fail('wrong_shop')
    out[step]={name,id}
    return id
  }
  try {
    const storageState=decode(req.cookies)
    if(!storageState.cookies.length)fail('no_compass_cookie')
    const webId=storageState.cookies.find(c=>c.name==='s_v_web_id')?.value
    const cookieHeader=storageState.cookies.map(c=>c.name+'='+c.value).join('; ')
    const fingerprint=webId?{verifyFp:webId,fp:webId,cookie:cookieHeader}:null
    api=await make({storageState,ignoreHTTPSErrors:false})
    const first=await identity('before')
    if(req.shopId&&req.shopId!==first)fail('wrong_shop')
    if(req.identityOnly)return {...out,verified:true,after:out.before}
    if(req.section||!req.report){
      const {collectSections}=await import('./sections.mjs')
      const verifySection=async()=>{
        if(await identity('after')!==first)fail('identity_changed')
      }
      const result=await collectSections({shop,id:first,date,section:req.section||'all',selection:req.selection,api,verifySection,fingerprint})
      out.mode='compass_sections'
      out.sections=result
      out.complete=result.length>0&&result.every(x=>['ok','empty'].includes(x.status)&&!x.note?.includes('all_zero'))
      out.verified=result.some(x=>['ok','partial','empty'].includes(x.status))
      const stopped=result.find(row=>row.stoppedAt)
      if(stopped)out.reason=stopped.reason
      else if(!out.verified)out.reason='no_verified_sections'
      return out
    }
    const extensions=await import('./extra25.mjs')
    if(req.report&&extensions.isExtra(req.report)){
      const row=await extensions.readExtra(api,date,req.report)
      if(await identity('after')!==first)fail('identity_changed')
      out.report=req.report
      out.extra=row
      out.verified=row.status==='ok' && (!row.empty||['live-rooms','bubble','page-metric'].includes(row.name))
      if(!out.verified)out.reason=row.status==='ok'?'empty_response':row.status
      return out
    }
    if(req.report){
      const {routes,reportParams,project}=await import('./observe.mjs')
      if(!['experience','trend','trade'].includes(req.report))fail('route')
      const params=reportParams(req.report,date)
      const reply=await get(routes[req.report],params,'direct_'+req.report)
      const value=project(req.report,reply,date)
      if(value===null)fail('no_metrics')
      if(await identity('after')!==first)fail('identity_changed')
      out.report=req.report
      out.params=params
      if(req.report==='trend'){
        if(value.label!=='今日成交金额'||value.comparison!=='昨日成交金额'||!value.rows.some(r=>r[2]!==null))fail('wrong_scope')
        out.series=value
      }else if(req.report==='experience')out.score=value
      else out.amountFen=value
      out.verified=true
      return out
    }
    fail('route')
  }catch(e){
    out.reason=['login_required','permission_denied','network_error','duplicate_metric','route','http_status','rate_limited','not_json','platform_rejected','platform_risk','missing_identity','wrong_shop','no_compass_cookie','missing_catalog','missing_card','identity_changed','page_identity','date_control','wrong_scope','no_metrics'].includes(e.message)?e.message:e.name==='TimeoutError'?'timeout':'request_failed'
  }finally{await api?.dispose().catch(()=>{})}
  return out
}
if(!process.argv[1]&&!process.stdin.isTTY&&!process.stdout.isTTY){
  let line=''
  process.stdin.setEncoding('utf8')
  for await(const chunk of process.stdin)line+=chunk
  const result=await probe(JSON.parse(line))
  process.stdout.write(JSON.stringify(result))
}
