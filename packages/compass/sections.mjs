import {existsSync,readFileSync} from 'node:fs'
import {homedir} from 'node:os'
import {join} from 'node:path'
import {httpFailure} from '../shared/http-status.mjs'
import {origin,sections,dateMatches} from './section-routes.mjs'
import {summarizeSection,tableFor,videoOverviewCodes} from './section-values.mjs'
import {selectEndpoints} from './section-endpoints.mjs'
import {definitions,paramsFor} from './extra-routes.mjs'
import {reportParams} from './observe.mjs'
import {aBogusIsolated,DEFAULT_UA} from './compass-anti.mjs'
const rangeTypes={search:'compass_search_core_data'}
async function newestDate(api,def){
  const dataType=rangeTypes[def.key]
  if(!dataType)return null
  let res
  try{
    res=await api.get(origin+'/compass_api/config_center/data_range_v2',{params:{data_type:dataType,path:def.path},maxRedirects:0,maxRetries:0,timeout:16000,headers:{Accept:'application/json',Referer:origin+def.path}})
    if(!res.ok())return null
    const j=await res.json()
    const n=j?.data?.max_date
    return Number.isSafeInteger(n)?new Date((n+8*3600)*1000).toISOString().slice(0,10):null
  }catch{return null}
  finally{await res?.dispose?.().catch(()=>{})}
}
export function selectedSections({section,selection}){
 return sections.filter(x=>selection?.length
   ? selection.some(t=>t==='all'||t===x.key||x.endpoints.some(e=>t===e.id))
   : section==='all'||x.key===section)
}
const lid=()=>String(Math.floor(Math.random()*1e12)).padStart(12,'0')
const first={page_no:1,page_size:10}
export function sectionArgs(ep,date){
 const day=date.replaceAll('-','/')+' 00:00:00'
 const base={begin_date:day,end_date:day,date_type:'20'}
 const known=definitions.find(d=>d.path===ep.path)
 if(known)return paramsFor(known,date)
 switch(ep.id){
   case 'trade.overview':return reportParams('trade',date)
   case 'trade.trend':return {...base,activity_id:'',is_activity:false,operate_type:0,content_type:0,terminal_code:'all',index_selected:'income_amt',trend_type:'1',trend_benchmark_type:'1'}
   case 'live.rooms':return {...base,...first,a_type:-1,index_selected:'new_pay_amt,pay_amt,watch_cnt,pay_cnt,net_pay_cnt,ad_costed_amt,stat_cost,live_vv_boost_cnt,use_coupon_pay_amt,coupon_pay_amt_ratio'}
   case 'video.overview':return {...base,account_type:0,range_type:0,index_selected:videoOverviewCodes}
   case 'video.supply':return {...base,account_type:0}
   case 'video.list':return {...base,...first,account_type:1,range_type:0,cart_type:0,ad_type:0,
     sort_field:'watch_cnt',index_selected:'watch_cnt,pay_amt,refund_amt,live_pay_amt,search_pay_amt,lead_shop_pay_amt'}
   case 'video.products':return {...base,...first,account_type:0,index_selected:'product_show_cnt,product_click_cnt,pay_amt,refund_amt,pay_cnt,pay_ucnt,refund_order_cnt,show_click_cnt_rate,click_pay_cnt_rate,show_pay_cnt_rate,gpm'}
   case 'video.authors':return {...base,...first,account_type:1,page_size:5}
   case 'card.products':{
     // 页面自己的列表请求是近 7 天（date-6 .. date）、date_type=21，并带这些筛选默认值。
     // 用单日（date_type=20）时平台第 2 页会从第 1 页最后一条开始，导致 product_id 重复。
     const d=new Date(date+'T00:00:00Z'); d.setUTCDate(d.getUTCDate()-6)
     return {...first,date_type:'21',begin_date:d.toISOString().slice(0,10).replaceAll('-','/')+' 00:00:00',end_date:day,
       activity_id:'',is_activity:false,category_code:'',product_status:0,is_asc:false,channel:'all',product_tab:0,only_abnormal:false}
   }
    case 'search.overview':return {...base,content_type:0,operate_type:0}
    case 'search.trend':return {...base,content_type:0,operate_type:0,index_name:'pay_amt',version:'1',trend_type:'pay_amt'}
    case 'search.optimize':return {...base,...first,activity_id:'',is_activity:'false',tab_type:2,source_biz_type:1,sort_type:1}
   case 'product.list':return {...base,...first,sale_type:1,terminal_type:0,content_type:1,product_tab:0,
     sort_field:'trans_amt',index_selected:'receive_amt,trans_amt,pay_amt,pay_cnt,pay_refund_success_amt,net_trans_amt'}
   case 'marketing.participation':case 'marketing.totals':return {}
   case 'marketing.trend':return {index_name:'pay_amt'}
   case 'marketing.activities':return {...first,sort_field:'project_start_time',index_selected:'pay_amt,product_show_pv,gpm,refund_amt,product_click_ratio'}
   case 'experience.trend':return reportParams('experience',date)
   case 'audience.accounts':return {user_scope:'pay',date_type:2,begin_date:Date.parse(date+'T00:00:00Z')/1000}
   case 'market.ranking':case 'market.benchmark':case 'market.range':
     return {...base,page_no:1,page_size:20,rank_type:0,content_type:0,index_selected:'pay_amt,pay_cnt,product_show_ucnt,pay_user_unit_price,product_click_ucnt,pay_ucnt'}
   default:throw Error('route')
 }
}
// Map platform hints to fixed labels. Never emit free-text server messages.
function responseHint(j){
 const s=[j.BaseResp?.StatusMessage,j.status_msg,j.message,j.msg,j.err_msg,j.st_msg,j.error_msg]
   .filter(x=>typeof x==='string').join(' ')
 if(/登录过期|登录失效|重新登录|未登录|请先登录/.test(s))return 'login_required'
 if(/限频|频繁|请求过多/.test(s))return 'rate_limited'
 if(/安全验证|验证码|人机验证/.test(s))return 'verification_required'
 if(/无权限|没有权限|权限不足|无权访问|没有访问权限|暂无权限|未授权/.test(s))return 'permission_denied'
 if(/拒绝访问|访问受限|风险控制/.test(s))return 'platform_rejected'
 if(/未产出|未就绪|尚未更新|暂未更新|数据延迟|数据准备中|数据更新中|数据未生成/.test(s))return 'data_not_ready'
 if(/日期|时间范围|时间区间/.test(s))return 'date_range'
 if(/参数/.test(s))return 'parameter_error'
 if(/暂无数据|没有数据|数据为空/.test(s))return 'no_data'
 if(/系统异常|系统繁忙|服务异常|稍后再试|系统错误/.test(s))return 'service_error'
 return s.trim()?'other':'unspecified'
}
// Category settings belong to the verified shop and stay outside the repository.
function localCategories(){
 try{
  const file=join(homedir(),'.config','omnishop-cli-open','compass-market.json')
  return JSON.parse(readFileSync(file,'utf8').replace(/^\uFEFF/,''))
 }catch{return null}
}
function marketCategory(id,settings=localCategories()){
 if(!settings||!Object.hasOwn(settings,String(id)))return null
 const entry=settings[String(id)]
 const valid=value=>typeof value==='string'&&/^[1-9]\d{0,19}$/.test(value)
 if(!valid(entry?.industry_id)||!valid(entry?.category_id))return null
 return {industry_id:entry.industry_id,category_id:entry.category_id}
}
async function fetchSection(def,{date,id,selection,api,fingerprint,marketCategories}){
 const category=def.key==='market'?marketCategory(id,marketCategories):null
 const hits=[]
 const broad=!selection?.length||selection.includes('all')||selection.includes(def.key)
 const needed=new Set(selection??[])
 const overview={trade:[0],video:[0,2],search:[0],experience:[0,1],marketing:[0,1,2],market:[0,1]}
  if(broad)for(const i of overview[def.key]??[0])needed.add(def.endpoints[i].id)
  if(needed.has('market.ranking'))needed.add('market.benchmark')
  if(needed.has('marketing.trend')||needed.has('marketing.totals'))needed.add('marketing.participation')
  const newest=await newestDate(api,def)
  if(newest&&date>newest){
    const list=def.endpoints.filter(e=>needed.has(e.id))
    return {transport:'http',date,status:'unavailable',reason:'data_not_ready',maxDate:newest,sources:[],metrics:[],
      endpoints:list.map(e=>({...e,status:'unavailable',reason:'data_not_ready',maxDate:newest}))}
  }
  for(const ep of def.endpoints.filter(e=>needed.has(e.id))){
   const params=sectionArgs(ep,date)
   if(fingerprint&&ep.id==='trade.overview'){
     params._lid=lid()
     params.verifyFp=fingerprint.verifyFp
     params.fp=fingerprint.fp
   }
   if(def.key==='market'){
     if(!category)return {transport:'http',date,status:'unavailable',reason:'market_category_required',sources:[],metrics:[],endpoints:def.endpoints.filter(e=>needed.has(e.id)).map(e=>({...e,status:'unavailable',reason:'market_category_required'}))}
     Object.assign(params,category)
   }
   let pages=1
   for(let n=1;n<=Math.min(100,pages);n++){
     if(n>1)params.page_no=n
     const qs=new URLSearchParams(params)
     if(!dateMatches(def.key,qs,date))throw Error('wrong_scope')
     let res
     if(fingerprint?.cookie){
       if(!existsSync(new URL('./compass-anti-sdk.js',import.meta.url))){
         return {transport:'http',date,status:'unavailable',reason:'compass_sdk_unavailable',sources:[],metrics:[],endpoints:[]}
       }
       const signed=await aBogusIsolated(origin+ep.path+'?'+qs.toString(),{cookie:fingerprint.cookie})
       res=await api.get(signed,{maxRedirects:0,maxRetries:0,timeout:16000,headers:{Accept:'application/json',Referer:origin+def.path,'User-Agent':DEFAULT_UA,'x-e2e-platform':'compass'}})
     }else{
       res=await api.get(origin+ep.path,{params,maxRedirects:0,maxRetries:0,timeout:16000,headers:{Accept:'application/json',Referer:origin+def.path}})
     }
     try{
       const http=res.status()
       const stop=reason=>({transport:'http',date,status:'unavailable',reason,stoppedAt:ep.id,http,sources:[],metrics:[]})
       if(http===429)return stop('rate_limited')
       if([401,403].includes(http)||http>=300&&http<400)return stop(httpFailure(http))
       const j=res.ok()&&res.headers()['content-type']?.includes('json')?await res.json():{}
       if(j?.code==='10001010A')return stop('platform_risk')
       if(!j||typeof j!=='object')throw Error('not_json')
       const nested=j.BaseResp?.StatusCode
       const nestedError=nested!=null&&Number(nested)!==0
       if(nestedError||j.st!==0){
         const errorKind=responseHint(j)
         if(['login_required','permission_denied','verification_required','rate_limited','platform_rejected'].includes(errorKind))return stop(errorKind)
         const st=nestedError?Number(nested):j.st
         hits.push({route:ep.path,qs,http,errorKind,j:{st:Number.isSafeInteger(st)?st:null}})
         break
       }
       hits.push({route:ep.path,qs,http,j})
       const p=tableFor(def.key,j)?.page_result
       if(n===1&&p?.page_size>0&&Number.isSafeInteger(p.total))pages=Math.ceil(p.total/p.page_size)
     }finally{await res.dispose()}
   }
 }
 const result=summarizeSection(def,hits,date,id)
 return {...selectEndpoints(def,hits,result,selection,date),transport:'http'}
}
export async function collectSections(req){
 const targets=selectedSections(req)
 if(!targets.length)throw Error('route')
 const out=[]
 for(const def of targets){
   const row={name:def.name,key:def.key,path:def.path,shopId:req.id}
    Object.assign(row,await fetchSection(def,req))
    if(row.stoppedAt){
      // Only prior sections with a completed identity check can be retained.
      if(!req.verifySection)throw Error(row.reason)
      out.push(row)
      for(const skipped of targets.slice(out.length)){
        out.push({key:skipped.key,name:skipped.name,path:skipped.path,shopId:req.id,date:req.date,
          transport:'http',status:'unavailable',reason:'not_attempted',sources:[],metrics:[]})
      }
      break
    }
    await req.verifySection?.()
    out.push(row)
 }
 return out
}
