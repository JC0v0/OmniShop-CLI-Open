// Only the CLI's own verified shop session is accepted. No profile access,
// redirects, header replay, retries or browser fallback on a business read.
import {request} from 'playwright-core'
import {catalog,reports} from './pdd.mjs'
import {origin,fail,parse,platformStatus,identity,verifyOwner,fatal} from './pdd-protocol.mjs'
import {daily,staff,overviewPath,shopConversion} from './pdd-reports.mjs'
import {readPage,listResult,returnCount,invoiceDetail} from './pdd-lists.mjs'
import {historyTotal,readChat} from './pdd-chat.mjs'
import {windowFor} from '../douyin/workbench-values.mjs'
import {calendarDay,dayArgs} from './pdd-controls.mjs'
import {antiContent,DEFAULT_UA} from './pdd-anti.mjs'

const ownerPath='/earth/api/mallInfo/querySimpleCredential'
const definitions=new Map(catalog.map(item=>[item.key,item]))
const allowed=new Set([...catalog.map(t=>t.path),ownerPath,overviewPath,
  '/latitude/message/getHistoryMessage','/latitude/search/message/getMessages',
  '/sydney/api/customer/queryServiceTrend','/sydney/api/saleQuality/querySaleQualityList'])
const listKeys=new Set(['products','reviews','orders','aftersales','returns','parcels','invoices','pending'])
const today=()=>calendarDay(Date.now()/1000)
const add=(date,n)=>calendarDay(windowFor(date).start+n*86400)
// Page URLs only supply Referer/Location context to the risk SDK.
const pages={
  '/vodka/v2/mms/query/display/mall/goodsList':'https://mms.pinduoduo.com/goods/goods_list?msfrom=mms_sidenav&activeKeyNew=key_2',
  '/mangkhut/mms/recentOrderList':'https://mms.pinduoduo.com/orders/list?tab=0',
  '/latitude/search/message/getMessagesUsers':'https://mms.pinduoduo.com/mms-chat/search',
  '/latitude/search/message/getMessages':'https://mms.pinduoduo.com/mms-chat/search',
  '/latitude/message/getHistoryMessage':'https://mms.pinduoduo.com/mms-chat/search'
}
const pageFor=path=>pages[path]??'https://mms.pinduoduo.com/'
function browserHeaders(path){
  return {accept:'application/json','accept-language':'zh-CN,zh;q=0.9',origin,referer:pageFor(path),
    'sec-ch-ua':'"Google Chrome";v="159", "Not/A)Brand";v="8", "Chromium";v="159"','sec-ch-ua-mobile':'?0',
    'sec-ch-ua-platform':'"Windows"','sec-fetch-dest':'empty','sec-fetch-mode':'cors','sec-fetch-site':'same-origin',
    'user-agent':DEFAULT_UA}
}

export function listArgs(key,date,n,asOf){
  const {start,end}=windowFor(date)
  switch(key){
    case 'orders':return {orderType:0,afterSaleType:0,remarkStatus:-1,urgeShippingStatus:-1,
      groupStartTime:start,groupEndTime:end,pageNumber:n,pageSize:20,hideRegionBlackDelayShipping:false,mobile:''}
    case 'aftersales':return {pageSize:10,pageNumber:n,orderByCreatedAtDesc:true,startCreatedTime:start,endCreatedTime:end}
    case 'products':return {out_goods_sn_gray_flag:true,pre_sale_type:4,page:n,
      shipment_time_type:3,is_onsale:1,sold_out:0,size:10}
    case 'reviews':return {startTime:start,endTime:end,pageNo:n,pageSize:10}
    case 'parcels':return {shippingTimeStart:start,shippingTimeEnd:end,pageNumber:n,pageSize:20,
      packStatus:0,processStatus:0,exceptionStatus:0,electricTrack:0,queryType:0}
    case 'pending':
    case 'invoices':return {page_no:n,page_size:10,invoice_display_status:0,subsidy_type:0,
      apply_time_start:key==='pending'?windowFor(asOf).start-179*86400:start,
      apply_time_end:key==='pending'?windowFor(asOf).end:end}
    default:fail('invalid_request')
  }
}

async function collectPages(w,item,job,key){
  const hits=[],asOf=today()
  const full=key==='parcels'||job.action==='invoice-detail'||key==='aftersales'&&job.selection.includes('returns')
  let required=1,initial
  for(let n=1;n<=required&&n<=50;n++){
    const args=listArgs(key,job.date,n,asOf)
    const hit=await w.send(item.path,args)
    const part=readPage(key,hit,n,job.date,w.owner())
    if(initial&&(part.total!==initial.total||part.capacity!==initial.capacity))fail('page_changed')
    initial??={total:part.total,capacity:part.capacity}
    hits.push(hit)
    required=Math.ceil((full?part.total:Math.min(part.total,job.limit))/part.capacity)
  }
  return {hits,limited:hits.length<required}
}

async function readList(w,item,job){
  const key=item.key==='returns'?'aftersales':item.key
  // Both projections must use the same snapshot, including a failed read.
  const {hits,limited}=await (key==='aftersales'
    ?(w.afterSalesPages??=collectPages(w,item,job,key)):collectPages(w,item,job,key))
  if(limited&&(job.action==='invoice-detail'||item.key==='returns'))fail('page_limit')
  if(job.action==='invoice-detail')return invoiceDetail(hits,job,w.owner())
  if(item.key==='returns')return returnCount(hits,job.date,w.owner())
  const result=listResult(key,hits,job,w.owner())
  if(limited)result.reason='page_limit'
  return result
}

async function readReport(w,item,job){
  const {key,path}=item,{date}=job
  if(listKeys.has(key))return readList(w,item,job)
  if(key==='history')return historyTotal(w,item,job)
  const {start}=windowFor(date)
  if(key==='staff')return staff(await w.send(path,{starttime:start,endtime:start},'GET'),date,w.owner())
  const inputs={
    trade:{queryType:0,queryDate:date},quality:{queryDate:date},service:{queryDate:date},
    score:{},stars:{beginDate:add(date,-29),endDate:date},dsr:{queryDate:date},overview:{}
  }
  if(!Object.hasOwn(inputs,key))fail('invalid_request')
  const hit=await w.send(path,inputs[key],key==='overview'?'GET':'POST')
  let extra
  const summary=()=>w.daySummary??=w.send(overviewPath,{startDate:date,endDate:date})
  const aux={
    quality:['/sydney/api/saleQuality/querySaleQualityList',6],
    service:['/sydney/api/customer/queryServiceTrend',30],
    overview:[overviewPath,0]
  }[key]
  if(aux){
    try{extra=key==='overview'?await summary():await w.send(aux[0],{startDate:add(date,-aux[1]),endDate:date})}
    catch(e){if(e.message!=='platform_error')throw e}
  }
  const row=daily(key,hit,extra,date,w.owner())
  if(key==='service'&&row.missing.includes('inqorUsrCnt1dRatio')){
    // The shop overview and service quality reports use distinct definitions.
    try{row.shopConversion=shopConversion(await summary(),date,w.owner())}
    catch(e){
      if(!['platform_error','network_error','invalid_response','date_unverified'].includes(e.message))throw e
      row.shopConversion=null
      row.shopConversionError=e.message
    }
  }
  if(key==='service'&&row.missing.includes('inqorUsrCnt1dRatio')&&row.shopConversion==null){
    // 当天没有询单人数时平台不给询单转化率（null）；用同店同日的客服绩效合计确认是“不适用”而不是缺值。
    try{
      const staffHit=await w.send('/chats/csReportDetail',{starttime:start,endtime:start},'GET')
      const list=staffHit.data?.data??staffHit.data
      verifyOwner(list,w.owner())
      if(Array.isArray(list)&&list.length){
        const people=list.filter(r=>Number(r?.uid)!==999999&&String(r?.cs_name??'').trim()!=='店铺总计')
        const inquiry=people.reduce((n,r)=>n+(Number.isFinite(Number(r?.inquiry_user))?Number(r.inquiry_user):0),0)
        if(people.length&&inquiry===0){
          row.notApplicable=['inqorUsrCnt1dRatio']
          row.missing=row.missing.filter(c=>c!=='inqorUsrCnt1dRatio')
          if(!row.missing.length&&row.checks.every(c=>c.matched))row.status='ok'
        }
      }
    }catch(e){
      if(!['platform_error','network_error','invalid_response','date_unverified'].includes(e.message))throw e
      row.staffCheckError=e.message
    }
  }
  if(aux&&!extra){row.status='partial';row.reason='comparison_unavailable'}
  return row
}
// The path is selected from the fixed allowlist. Never copy free-form fields,
// identifiers, headers or response text to the diagnostic output.
function requestInfo(path,args,date,phase){
  const endpoint=path.split('/').at(-1)
  const page=args.pageNumber??args.page??args.pageNum??args.pageNo??args.page_no
  const pageSize=args.pageSize??args.size??args.page_size
  const first=endpoint==='getHistoryMessage'?0:1
  const stage=phase??(page>first?'pagination':'query')
  const info={endpoint,stage,page,pageSize}
  if(endpoint==='recentOrderList')info.targetDateMatched=dayArgs(args,'groupStartTime','groupEndTime',date)
  if(path.startsWith('/latitude/'))info.targetDateMatched=dayArgs(args,'startTime','endTime',date)
  if(endpoint==='getMessages')info.uidType=typeof args.uid
  return info
}
async function send(api,path,args,method='POST',date,phase,ctx){
  if(!allowed.has(path))fail('invalid_request')
  const failure=requestInfo(path,args,date,phase)
  const headers=browserHeaders(path)
  if(ctx?.cookie){
    try{
      headers['anti-content']=await antiContent({userAgent:DEFAULT_UA,cookie:ctx.cookie,href:pageFor(path),
        referrer:'https://mms.pinduoduo.com/',screenWidth:1920,screenHeight:1080,innerWidth:1920,innerHeight:960})
    }catch{fail('anti_content_unavailable')}
  }
  const options={timeout:15000,maxRedirects:0,maxRetries:0,headers}
  let res,http,businessCode,retryAfterSeconds
  try{
    try{
      res=method==='GET'?await api.get(origin+path,{...options,params:args}):await api.post(origin+path,{...options,data:args})
    }catch{fail('network_error')}
    http=res.status()
    if(http>=300&&http<400)fail('login_required')
    let body
    try{body=parse(await res.text())}catch{
      if(http===200&&res.headers()['content-type']?.includes('text/html'))fail('login_required')
      if(http===200)fail('invalid_response')
    }
    const status=platformStatus(body,http,res.headers()['retry-after'])
    businessCode=status.businessCode
    retryAfterSeconds=status.retryAfterSeconds
    failure.signals=status.signals
    if(status.code)fail(status.code)
    if(!body||typeof body!=='object'||body.success!==true&&businessCode!==0)fail('invalid_response')
    const data=Object.hasOwn(body,'result')?body.result:body
    if(data==null)fail('invalid_response')
    return {path,args,method,http,data}
  }catch(e){
    throw Object.assign(e,{http,businessCode,retryAfterSeconds,failure})
  }finally{
    await res?.dispose()
  }
}
export async function runHttp(job,make=opts=>request.newContext(opts)){
  if(job.transport!=='http'||!job.shop||!job.shopId||!Array.isArray(job.httpSession))fail('pdd_http_session_required')
  const cookies=job.httpSession.filter(c=>['mms.pinduoduo.com','.mms.pinduoduo.com','.pinduoduo.com'].includes(c.domain)&&
    (c.expires===-1||c.expires>Date.now()/1000))
  if(!cookies.length)fail('login_required')
  const ctx={cookie:cookies.map(c=>`${c.name}=${c.value}`).join('; ')}
  const api=await make({storageState:{cookies,origins:[]},ignoreHTTPSErrors:false})
  let lastConfirmed
  const who=async(stage='identity_between')=>{
    const hit=await send(api,ownerPath,{},'GET',job.date,stage,ctx)
    try{
      const shop=identity(hit.data.merchantMainSimpleVO)
      if(shop.name!==job.shop||shop.id!==job.shopId)fail('wrong_shop')
      lastConfirmed=shop
      return shop
    }catch(e){
      throw Object.assign(e,{http:hit.http,failure:requestInfo(ownerPath,{},job.date,stage)})
    }
  }
  try{
    const before=await who('identity_before')
    if(job.action==='verify_identity')return {verified:true,before,after:before}
    const {start,end}=windowFor(job.date)
    const w={owner:()=>before,confirm:who,send:async(path,args,method)=>{
      const hit=await send(api,path,args,method,job.date,undefined,ctx)
      verifyOwner(hit.data,before)
      return hit
    }}
    w.chat=(path,params)=>w.send(path,{startTime:start,endTime:end,...params})
    w.report=item=>readReport(w,item,job)
    let result
    if(job.action==='get')result=await reports(w,job)
    else if(job.action==='invoice-detail')result=await readList(w,definitions.get('invoices'),job)
    else if(['sessions','session-detail','order-history'].includes(job.action))result=await readChat(w,job)
    else fail('invalid_request')
    // A platform stop must not trigger more requests. reports() has already
    // removed data obtained since the most recent successful boundary check.
    const stopped=fatal.has(result.reason)
    const after=stopped||job.action==='get'?lastConfirmed:await who('identity_after')
    return {platform:'pinduoduo',transport:'http',timezone:'Asia/Shanghai',before,
      ...(stopped&&!result.verified?{}:{after}),identityAfter:stopped?'last_verified_group':'http',...result}
  }finally{await api.dispose()}
}
