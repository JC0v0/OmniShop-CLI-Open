// Read-only Kuaishou business queries. Only the verified session supplied by
// the local vault is accepted; no browser, page DOM, redirects or retries.
import {request} from 'playwright-core'
import {origin,sellerOrigin,identityPaths,fail,parse,envelope,platformStatus,fatal} from './kuaishou-protocol.mjs'
import {probeKuaishouIdentity} from './kuaishou-identity.mjs'
import {queryKuaishouProductAnalysis} from './kuaishou-products.mjs'
const catalog=JSON.parse(await (await import('node:fs/promises')).readFile(new URL('./kuaishou-catalog.json',import.meta.url),'utf8'))
const definitions=new Map(catalog.map(item=>[item.key,item]))
const allowed=new Set([...catalog.map(x=>x.path),...identityPaths])
const sellerAllowed=new Set([
  '/gateway/app/tts/ks/seller/order/query/v3',
  '/rest/pc/aftersales/schema/refund/list/pagination',
  '/rest/pc/product/manage/kcf/item/manager/queryList',
  '/gateway/scm/delivery/query/view',
  '/gateway/pc/scm/fulfil/query/delivery/order/list'
])
const UA='Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'
export const dateString=(ms=Date.now())=>new Intl.DateTimeFormat('en-CA',{timeZone:'Asia/Shanghai',year:'numeric',month:'2-digit',day:'2-digit'}).format(new Date(ms))
function headers(path,json=true){
  const h={accept:'application/json, text/plain, */*','accept-language':'zh-CN,zh;q=0.9',origin,referer:origin+'/','user-agent':UA,
    'sec-ch-ua':'"Google Chrome";v="131", "Chromium";v="131", "Not_A Brand";v="24"','sec-ch-ua-mobile':'?0','sec-ch-ua-platform':'"Windows"',
    'sec-fetch-dest':'empty','sec-fetch-mode':'cors','sec-fetch-site':'same-origin'}
  if(json)h['content-type']='application/json'
  return h
}
export function requestArgs(key,date){
  if(['trade','refunds'].includes(key))return {currentStartDay:date,currentEndDay:date,timeRange:'CUSTOMIZED_DAY',itemRange:'all'}
  if(['trend','refundTrend'].includes(key))return {currentStartDay:date,currentEndDay:date,timeRange:'CUSTOMIZED_DAY',itemRange:'all',category:[],channel:'all',saleType:'all'}
  fail('invalid_request')
}
async function send(api,path,args={},phase='query'){
  if(!allowed.has(path))fail('invalid_request')
  const failure={endpoint:path.split('/').at(-1),stage:phase}
  let res,http,businessCode,retryAfterSeconds
  try{
    try{res=await api.post(origin+path,{timeout:15000,maxRedirects:0,maxRetries:0,headers:headers(path),data:args})}
    catch{fail('network_error')}
    http=res.status()
    if(http>=300&&http<400)fail('login_required')
    const text=await res.text()
    let body;try{body=parse(text)}catch{
      if(http===200&&res.headers()['content-type']?.includes('text/html'))fail('login_required')
      fail('invalid_response')
    }
    const status=platformStatus(body,http,res.headers())
    businessCode=status.businessCode;retryAfterSeconds=status.retryAfterSeconds
    if(status.code)fail(status.code)
    const data=envelope(body,http,res.headers())
    return {path,args,method:'POST',http,data,body}
  }catch(e){
    throw Object.assign(e,{http,businessCode,retryAfterSeconds,failure})
  }finally{await res?.dispose()}
}
const sellerPages={
  '/gateway/app/tts/ks/seller/order/query/v3':'/zone/order/list',
  '/rest/pc/aftersales/schema/refund/list/pagination':'/zone/refund/list',
  '/rest/pc/product/manage/kcf/item/manager/queryList':'/zone/goods/v1/list',
  '/gateway/scm/delivery/query/view':'/zone/supply/logistics',
  '/gateway/pc/scm/fulfil/query/delivery/order/list':'/zone/supply/logistics'
}
function sellerHeaders(path,state){
  return {accept:'application/json, text/plain, */*','accept-language':'zh-CN,zh;q=0.9',origin:sellerOrigin,
    referer:sellerOrigin+(sellerPages[path]??'/'),'user-agent':UA,'content-type':'application/json',
    'KS-CSRF-Token':state.csrf,...(state.ctn?{'ks-s-ctn':state.ctn}:{}),
    'sec-fetch-dest':'empty','sec-fetch-mode':'cors','sec-fetch-site':'same-origin'}
}
async function refreshSeller(api,state){
  const headers={origin:sellerOrigin,referer:sellerOrigin+'/', 'user-agent':UA,'content-type':'application/json'}
  let res
  try{
    res=await api.post(sellerOrigin+'/zt/gateway/csrf/token/refresh',{timeout:15000,maxRedirects:0,maxRetries:0,headers,data:{}})
    if(res.status()>=300&&res.status()<400||res.status()===401)fail('login_required')
    if(res.status()===403)fail('permission_denied')
    if(res.status()===429)fail('rate_limited')
    await res.dispose()
    res=await api.post(sellerOrigin+'/rest/app/tts/cs/ref',{timeout:15000,maxRedirects:0,maxRetries:0,headers,data:{}})
    if(res.status()>=300&&res.status()<400||res.status()===401)fail('login_required')
    if(res.status()===403)fail('permission_denied')
    if(res.status()===429)fail('rate_limited')
  }catch(e){if(e.message&&fatal.has(e.message))throw e;fail('network_error')}
  finally{await res?.dispose().catch(()=>{})}
  const stateCookies=(await api.storageState()).cookies
  state.csrf=stateCookies.find(c=>c.name==='KS-CSRF-Token')?.value??''
  state.ctn=stateCookies.find(c=>c.name==='ks-s-ctn')?.value??''
  if(!state.csrf)fail('invalid_response')
}
async function sendSeller(api,path,data,state,phase='query'){
  if(!sellerAllowed.has(path))fail('invalid_request')
  const failure={endpoint:path.split('/').at(-1),stage:phase}
  if(!state.csrf)await refreshSeller(api,state)
  let res,http,businessCode,retryAfterSeconds
  try{
    for(let attempt=0;attempt<2;attempt++){
      try{res=await api.post(sellerOrigin+path,{timeout:15000,maxRedirects:0,maxRetries:0,headers:sellerHeaders(path,state),data})}
      catch{fail('network_error')}
      http=res.status()
      if(http>=300&&http<400)fail('login_required')
      const text=await res.text()
      let body;try{body=parse(text)}catch{
        if(http===200&&res.headers()['content-type']?.includes('text/html'))fail('login_required')
        fail('invalid_response')
      }
      const status=platformStatus(body,http,res.headers())
      businessCode=status.businessCode;retryAfterSeconds=status.retryAfterSeconds
      if(status.code==='csrf_invalid'&&attempt===0){
        await res.dispose();res=undefined
        await refreshSeller(api,state)
        continue
      }
      if(status.code)fail(status.code)
      const payload=envelope(body,http,res.headers())
      return {path,args:data,method:'POST',http,data:payload,body}
    }
    fail('csrf_invalid')
  }catch(e){
    throw Object.assign(e,{http,businessCode,retryAfterSeconds,failure})
  }finally{await res?.dispose().catch(()=>{})}
}
function beijingDayMs(date){
  if(!/^\d{4}-\d{2}-\d{2}$/.test(date))fail('date_unverified')
  const ms=Date.parse(date+'T00:00:00+08:00')
  if(!Number.isFinite(ms)||new Date(ms+8*3600000).toISOString().slice(0,10)!==date)fail('date_unverified')
  return {start:ms,end:ms+86400000-1}
}
function numberOf(card){
  const cell=card?.value
  if(!cell||typeof cell!=='object')return null
  const v=cell.value
  const n=typeof v==='number'?v:(typeof v==='string'&&v.trim()!==''?Number(v):NaN)
  if(!Number.isFinite(n))return null
  const unit=String(cell.unit??'').trim()
  if(cell.valueType==='MONEY_CENT'||unit==='分')return Math.round(n)/100
  if(['MONEY','NORMAL','AMOUNT'].includes(cell.valueType)||['元','人民币元','单','笔'].includes(unit))return n
  return n
}
export function normalizeCards(cards){
  if(!Array.isArray(cards))fail('invalid_response')
  return cards.map(card=>{
    const value=numberOf(card)
    return {code:card.cardKey??card.code,title:card.label??card.title??card.name??'',value,
      ...(value==null?{rawValue:card.value?.value??null}:{}),unit:card.value?.unit??'',valueType:card.value?.valueType??''}
  })
}
function overview(data,date,key,who){
  if(!data||typeof data!=='object'||!Array.isArray(data.data))fail('invalid_response')
  // The live overview payload omits sellerId/date fields. When present they
  // must still agree with the independently verified session identity.
  if(data.sellerId!=null&&String(data.sellerId)!==who.id)fail('wrong_shop')
  if((data.currentStartDay&&data.currentStartDay!==date)||(data.currentEndDay&&data.currentEndDay!==date)||(data.itemRange&&data.itemRange!=='all'))fail('date_unverified')
  const metrics=normalizeCards(data.data)
  const required=key==='trade'?['pay_order_amt','pay_order_num']:['success_refund_order_amt','success_refund_order_num']
  for(const code of required)if(!metrics.some(x=>x.code===code&&Number.isFinite(x.value)))fail('invalid_response')
  return {status:'ok',date,period:'day',metrics,rows:metrics,scanned:metrics.length,total:metrics.length,
    ...(key==='refunds'?{refundBasis:'refund-day'}:{})}
}
function trend(data,date,key){
  const rows=Array.isArray(data)?data:Array.isArray(data?.data)?data.data:Array.isArray(data?.list)?data.list:null
  if(!rows)fail('invalid_response')
  return {status:'ok',date,period:'day',rows,metrics:[],scanned:rows.length,total:rows.length}
}
async function who(api,expected,stage){
  try{
    // /account/info supplies the stable account user id; shop/evaluationV3
    // supplies the canonical seller id and merchant name for the same session.
    const found=await probeKuaishouIdentity(api)
    if(expected.shop&&found.username!==expected.shop||expected.id&&found.sellerId!==expected.id||expected.operator&&found.userId!==expected.operator)fail('wrong_shop')
    return {id:found.sellerId,name:found.username,userId:found.userId,sellerId:found.sellerId}
  }catch(e){
    const code=e.message==='identity_changed'?'wrong_shop':e.message==='identity_unverified'?'shop_identity_unverified':e.message
    throw Object.assign(new Error(fatal.has(code)||code==='shop_identity_unverified'?code:'shop_identity_unverified'),
      {failure:{stage:stage??'identity'}})
  }
}
async function products(api,item,job,whoBefore){
  const fetch=async(path,init)=>{
    if(!allowed.has(path))fail('invalid_request')
    let res
    try{res=await api.post(origin+path,{timeout:15000,maxRedirects:0,maxRetries:0,headers:headers(path),data:JSON.parse(init.body)})}
    catch{fail('network_error')}
    return {redirected:false,status:res.status(),text:async()=>{try{return await res.text()}finally{await res.dispose().catch(()=>{})}}}
  }
  const verifyIdentity=async()=>{
    const found=await probeKuaishouIdentity(api)
    if(found.sellerId!==whoBefore.id||found.username!==whoBefore.name||found.userId!==whoBefore.userId)fail('wrong_shop')
    return {shopId:found.sellerId,...found}
  }
  const result=await queryKuaishouProductAnalysis({fetch,verifyIdentity,shopId:whoBefore.id,day:job.date,
    referenceDay:dateString(),queryParam:{},maxPages:Math.min(50,Math.max(1,Math.ceil((job.limit??200)/10)))})
  if(!result.complete&&result.failure&&fatal.has(result.failure.reason))
    throw Object.assign(new Error(result.failure.reason),{failure:{endpoint:'itemList',...result.failure}})
  return {status:result.complete?'ok':'partial',date:job.date,period:'day',rows:result.rows,metrics:[],
    total:result.total,scanned:result.rows.length,
    ...(result.complete?{}:{reason:result.failure?.reason??'incomplete',failure:{endpoint:'itemList',...result.failure}})}
}
function normalizeOrder(row){
  const info=row?.headerData?.orderInfoList??[]
  const created=info.find(x=>String(x?.key??'').includes('创建时间'))?.value?.content
  const orderStatus=(row?.statusData?.orderStatusList??[]).map(x=>x?.desc).filter(Boolean)
  const refundStatus=(row?.statusData?.refundStatusList??[]).map(x=>x?.desc||x?.text||x?.label).filter(Boolean)
  const paymentText=(row?.paymentData?.payInfoList??[]).map(x=>x?.text).filter(Boolean).join(' ')
  return {...row,orderId:String(row?.oid??''),createdAt:created?String(created):null,orderStatus,refundStatus,paymentText}
}
async function readOrders(api,job,state){
  const {start,end}=beijingDayMs(job.date)
  const limit=Math.max(1,Math.min(500,Number(job.limit)||200))
  // 订单列表接口 pageSize>10 时平台回 result 400002「操作太快，请稍微休息一下」（带验证码链接），
  // 与页面默认 pageSize=10 对齐后正常。别把它当限频。
  const pageSize=Math.min(10,limit),maxPages=Math.min(50,Math.ceil(limit/pageSize))
  let total=null,rows=[],pages=0
  for(let page=1;page<=maxPages;page++){
    const orderSearchParam={current:page,pageSize,status:0,queryRange:'1',userType:'domestic',
      timeType:'orderCreateTime',startTime:start,endTime:end,time:[start,end],
      privacyAuthorizeStatus:'0',valueType:'oid',extendReceipt:'0',timeoutOfDeliveryType:'0',
      roleType:'0',distributeRoleName:'distributorMixed',activityType:'0'}
    const hit=await sendSeller(api,'/gateway/app/tts/ks/seller/order/query/v3',{orderSearchParam},state)
    const data=hit.data
    if(!data||!Array.isArray(data.orderList)||!Number.isInteger(data.total))fail('invalid_response')
    if(total===null)total=data.total
    else if(total!==data.total)fail('page_changed')
    pages++
    rows.push(...data.orderList.map(normalizeOrder))
    if(rows.length>=total||rows.length>=limit)break
  }
  const truncated=rows.length<total
  if(rows.length>limit)rows=rows.slice(0,limit)
  return {status:truncated?'partial':'ok',date:job.date,period:'day',rows,total,scanned:rows.length,pages,
    ...(truncated?{reason:'page_limit'}:{})}
}
async function readRefundRows(api,job,state,cache){
  if(cache.refunds)return cache.refunds
  const {start,end}=beijingDayMs(job.date)
  let all=[],total=null,pages=0
  for(let page=1;page<=50;page++){
    const hit=await sendSeller(api,'/rest/pc/aftersales/schema/refund/list/pagination',
      {currentPage:page,limit:50,applyTimeRange:[start,end]},state)
    const data=hit.data
    if(!data||!Array.isArray(data.resultList)||!Number.isInteger(data.total))fail('invalid_response')
    if(total===null)total=data.total
    else if(total!==data.total)fail('page_changed')
    pages++
    all.push(...data.resultList.map(row=>({...row,refundId:String(row?.refundId??''),orderId:String(row?.orderId??'')})))
    if(all.length>=total)break
  }
  cache.refunds={rows:all,total,pages,complete:all.length>=total}
  return cache.refunds
}
async function readAftersales(api,item,job,state,cache){
  const all=await readRefundRows(api,job,state,cache)
  if(item.key==='returns'){
    if(!all.complete)return {status:'partial',reason:'page_limit',total:null,rows:[],metrics:[{code:'return_applications',value:null}],scanned:all.rows.length,pages:all.pages}
    const rows=all.rows.filter(row=>String(row?.handlingWayDesc??'').includes('退货退款'))
    return {status:'ok',date:job.date,period:'day',rows,total:rows.length,metrics:[{code:'return_applications',value:rows.length}],scanned:all.rows.length,pages:all.pages}
  }
  const limit=Math.max(1,Math.min(500,Number(job.limit)||200))
  const rows=all.rows.slice(0,limit)
  const truncated=all.rows.length<all.total||rows.length<all.rows.length
  return {status:truncated?'partial':'ok',date:job.date,period:'day',rows,total:all.total,scanned:rows.length,pages:all.pages,
    ...(truncated?{reason:'page_limit'}:{})}
}
async function readGoods(api,job,state){
  const limit=Math.max(1,Math.min(500,Number(job.limit)||200))
  const pageSize=Math.min(20,limit),maxPages=Math.min(50,Math.ceil(limit/pageSize))
  let total=null,rows=[],pages=0
  for(let page=1;page<=maxPages;page++){
    const hit=await sendSeller(api,'/rest/pc/product/manage/kcf/item/manager/queryList',
      {managerTab:'ON_SALE',pagination:{curPage:page,pageSize},queryForm:{},tableSort:{}},state)
    const data=hit.data
    if(!data||!Array.isArray(data.dataSource)||!Number.isInteger(data.total)||data.curPage!==page)fail('invalid_response')
    if(total===null)total=data.total
    else if(total!==data.total)fail('page_changed')
    pages++
    rows.push(...data.dataSource.map(row=>({...row,itemId:String(row?.itemId??'')})))
    if(rows.length>=total||rows.length>=limit)break
  }
  const truncated=rows.length<total
  if(rows.length>limit)rows=rows.slice(0,limit)
  return {status:truncated?'partial':'ok',date:job.date,period:'snapshot',rows,total,scanned:rows.length,pages,
    ...(truncated?{reason:'page_limit'}:{})}
}
async function readPackages(api,job,state){
  const {start,end}=beijingDayMs(job.date)
  const view=await sendSeller(api,'/gateway/scm/delivery/query/view',{pageType:'autoDelivery'},state)
  const counts=(view.data?.quickQuery??[]).map(item=>{
    let queryParam=null
    try{queryParam=item.queryParam?JSON.parse(item.queryParam):null}catch{}
    return {type:item.actionType??'',label:item.content??'',count:item.count??'',queryParam}
  })
  const limit=Math.max(1,Math.min(500,Number(job.limit)||200))
  const pageSize=Math.min(20,limit),maxPages=Math.min(50,Math.ceil(limit/pageSize))
  let total=null,rows=[],pages=0
  for(let page=1;page<=maxPages;page++){
    const hit=await sendSeller(api,'/gateway/pc/scm/fulfil/query/delivery/order/list',
      {startTime:start,endTime:end,sort:0,pageReq:{pageNo:page,pageSize},queryType:1},state)
    const data=hit.data
    if(!data||!Array.isArray(data.deliveryList)||!Number.isInteger(data.total))fail('invalid_response')
    if(total===null)total=data.total
    else if(total!==data.total)fail('page_changed')
    pages++
    rows.push(...data.deliveryList)
    if(rows.length>=total||rows.length>=limit)break
  }
  const truncated=rows.length<total
  if(rows.length>limit)rows=rows.slice(0,limit)
  return {status:truncated?'partial':'ok',date:job.date,period:'day',rows,total,scanned:rows.length,pages,counts,
    ...(truncated?{reason:'page_limit'}:{})}
}
async function report(api,item,job,whoBefore,state,cache){
  if(item.key==='products')return products(api,item,job,whoBefore)
  if(item.key==='orders')return readOrders(api,job,state)
  if(item.key==='aftersales'||item.key==='returns')return readAftersales(api,item,job,state,cache)
  if(item.key==='goods')return readGoods(api,job,state)
  if(item.key==='packages')return readPackages(api,job,state)
  const args=requestArgs(item.key,job.date)
  let hit
  try{hit=await send(api,item.path,args)}
  catch(e){throw Object.assign(e,{failure:{endpoint:item.path.split('/').at(-1),stage:'query',http:e.http,businessCode:e.businessCode}})}
  return ['trade','refunds'].includes(item.key)
    ?overview(hit.data,job.date,item.key,whoBefore)
    :trend(hit.data,job.date,item.key)
}
// ---- 快手客服端（快语客服工作台 im.kwaixiaodian.com）只读数据 ----
// 复用已核验会话携带的 .im.kwaixiaodian.com cookie（cs_app_key），独立 HTTP 调网关。
const imOrigin='https://im.kwaixiaodian.com'
const imReferer=imOrigin+'/workbench/zone/data/reception'
function imHeaders(){return {accept:'application/json, text/plain, */*','accept-language':'zh-CN,zh;q=0.9','content-type':'application/json',
  referer:imReferer,'user-agent':UA,
  'sec-ch-ua':'"Google Chrome";v="131", "Chromium";v="131", "Not_A Brand";v="24"','sec-ch-ua-mobile':'?0','sec-ch-ua-platform':'"Windows"',
  'sec-fetch-dest':'empty','sec-fetch-mode':'cors','sec-fetch-site':'same-origin'}}
async function csCall(api,method,path,data){
  const failure={endpoint:path.split('/').at(-1),stage:'query'}
  let res,http,businessCode,retryAfterSeconds
  try{
    try{
      res=method==='GET'
        ?await api.get(imOrigin+path,{timeout:15000,maxRedirects:0,maxRetries:0,headers:imHeaders()})
        :await api.post(imOrigin+path,{timeout:15000,maxRedirects:0,maxRetries:0,headers:imHeaders(),data})
    }catch{fail('network_error')}
    http=res.status()
    if(http>=300&&http<400)fail('login_required')
    const text=await res.text()
    let body;try{body=parse(text)}catch{
      if(http===200&&(res.headers()['content-type']??'').includes('text/html'))fail('login_required')
      fail('invalid_response')
    }
    const status=platformStatus(body,http,res.headers())
    businessCode=status.businessCode;retryAfterSeconds=status.retryAfterSeconds
    if(status.code)fail(status.code)
    return envelope(body,http,res.headers())
  }catch(e){throw Object.assign(e,{http,businessCode,retryAfterSeconds,failure})}
  finally{try{await res?.dispose?.()}catch{}}
}
function csPrev(date){return dateString(beijingDayMs(date).start-86400000)}
function csParam(date,extra={}){const prev=csPrev(date)
  return {timeRange:{value:['ONE_DAY']},currentStartDay:{value:[date]},currentEndDay:{value:[date]},
    compareStartDay:{value:[prev]},compareEndDay:{value:[prev]},source:{value:['seller']},...extra}
}
function csCards(data){if(!Array.isArray(data))fail('invalid_response')
  return data.map(c=>({code:c.key??c.code??'',title:c.label??c.title??'',value:c.value?.value??null,
    sourceValue:c.value?.sourceValue??null,valueType:c.value?.valueType??'',goal:c.goal?.value??null,
    goalDiff:c.goal_diff?.value??null,extraType:c.extraType??'',...(c.desc?{desc:c.desc}:{})}))
}
function csList(data){if(!Array.isArray(data))fail('invalid_response');return data}
const CS_EXAMINE_FIELDS=['threeMinReplyRate','sessionThreeMinReplyRate','noReplySessionRate','askBuyerNumManual','askBuyerCntManual',
  'manualSessionCnt','avgReplyDurManual','goodEvaluateRate','sessionGoodEvaluateRate','badEvaluateRate','sessionBadEvaluateRate',
  'normalEvaluateRate','sessionNormalEvaluateRate','imBadEvaluateRate','sessionTransferPlatformRate','inviteEvaluateCnt',
  'evaluateCnt','goodEvaluateCnt','normalEvaluateCnt','badEvaluateCnt','inviteEvaluateSessionCnt','evaluateSessionCnt',
  'inviteEvaluateRate','evaluateRate','askOrderBuyerCnt','createOrderBuyerCnt','askOrderPayOrderBuyerCnt','askOrderPayOrderRate',
  'askOrderSingleBuyerValue','askOrderPayOrderAmtView','createTaskCntSum','crt7dayIntimeEndTaskDealDuration',
  'crt7dayOvertimeEndTaskCntSumRate','crt7dayPendingTaskSum','crt7dayDealingTaskSum','crt7dayOvertimeEndTaskSum']
const csViews={
  staff:async(api,job)=>{
    const d=await csCall(api,'POST','/gateway/business/cs/get/data/center/reception/staff/list',
      {dateType:7,currentStartDay:job.date,currentEndDay:job.date})
    if(!Array.isArray(d?.staffList))fail('invalid_response')
    const rows=d.staffList.map(x=>({staffId:String(x.elementId??''),staffName:x.elementName??''}))
    return {rows,total:rows.length,scanned:rows.length}
  },
  core:async(api,job)=>{
    const d=await csCall(api,'POST','/gateway/business/get/cs/reception/core/data',
      {serviceCode:'getCsCoreCardV3Data',param:csParam(job.date)})
    const rows=csCards(d);return {rows,total:rows.length,scanned:rows.length}
  },
  'core-trend':async(api,job)=>{
    const prev=csPrev(job.date)
    const d=await csCall(api,'POST','/gateway/business/get/cs/core/data/trend',
      {serviceCode:'getCsCoreTrendData',timeRange:'ONE_DAY',currentStartDay:job.date,currentEndDay:job.date,
        compareStartDay:prev,compareEndDay:prev,source:'seller'})
    const rows=csList(d);return {rows,total:rows.length,scanned:rows.length}
  },
  efficiency:async(api,job)=>{
    const d=await csCall(api,'POST','/gateway/business/get/cs/reception/core/data',
      {serviceCode:'getCsEfficiencyCardV2Data',param:csParam(job.date)})
    const rows=csCards(d);return {rows,total:rows.length,scanned:rows.length}
  },
  realtime:async(api,job)=>{
    const cards=await csCall(api,'POST','/gateway/business/get/cs/reception/merge/data',
      {serviceCode:'getCsRealTimeDataMergeServiceV2',param:{source:{value:['seller']},assistantId:{value:null},dateStr:{value:[dateString()]}}})
    const info=await csCall(api,'POST','/gateway/business/cs/get/real/info',{})
    const group=await csCall(api,'POST','/gateway/business/cs/get/real/time/staff/group/info',{})
    const staff=(group?.staffList??[]).map(x=>({staffId:String(x.elementId??''),staffName:x.elementName??''}))
    return {rows:csCards(cards),online:info,staff}
  },
  examine:async(api,job)=>{
    const idx=await csCall(api,'POST','/gateway/business/cs/get/examine/index',{})
    let columns=idx
    if(typeof idx==='string'){try{columns=JSON.parse(idx)}catch{fail('invalid_response')}}
    const prev=csPrev(job.date)
    const detail=await csCall(api,'POST','/gateway/business/cs/get/data/center/examine/detail',
      {elementType:1,queryField:CS_EXAMINE_FIELDS,pageNum:job.page??1,pageSize:job.pageSize??10,timeRange:'ONE_DAY',
        currentStartDay:job.date,currentEndDay:job.date,compareStartDay:prev,compareEndDay:prev,source:'seller'})
    const rows=detail?.detail??[]
    return {columns,rows,total:detail?.total??rows.length,pageNum:detail?.pageNum??job.page??1,
      pageSize:detail?.pageSize??job.pageSize??10,scanned:rows.length}
  },
  sale:async(api,job)=>{
    const raw=await csCall(api,'POST','/gateway/business/cs/table/index/get',{scene:'ORDER_DATA'})
    let columns=raw
    if(typeof raw==='string'){try{columns=JSON.parse(raw)}catch{fail('invalid_response')}}
    const prev=csPrev(job.date)
    const cards=await csCall(api,'POST','/gateway/business/get/cs/reception/merge/data',
      {serviceCode:'getCsSellerOrderDataCardMergeService',
        param:csParam(job.date,{assitGroupId:{value:null},assistantId:{value:null}})})
    const detail=await csCall(api,'POST','/gateway/business/cs/get/data/center/order/detail',
      {timeRange:'ONE_DAY',currentStartDay:job.date,currentEndDay:job.date,compareStartDay:prev,compareEndDay:prev,
        assitGroupId:null,pageNum:job.page??1,pageSize:job.pageSize??10,source:'assistant',
        staffIds:job.staffId?[String(job.staffId)]:[]})
    const inner=detail?.data??detail??{}
    const rows=inner.detail??[]
    const staff=await csCall(api,'POST','/gateway/business/cs/get/data/center/ask/order/staff/list',
      {timeRange:'ONE_DAY',currentStartDay:job.date,currentEndDay:job.date,compareStartDay:prev,compareEndDay:prev,dateType:7})
    return {columns,cards:csCards(cards),rows,total:inner.total??rows.length,totalPage:inner.totalPage??null,
      pageNum:job.page??1,pageSize:job.pageSize??10,staff:staff?.staffList??[]}
  },
  consult:async(api,job)=>{
    const prev=csPrev(job.date)
    const top=await csCall(api,'POST','/gateway/business/get/cs/reception/core/data',
      {serviceCode:'getCsSellerClusterTopData',param:{timeRange:{value:['ONE_DAY']},
        currentStartDay:{value:[job.date]},currentEndDay:{value:[job.date]},
        compareStartDay:{value:[prev]},compareEndDay:{value:[prev]}}})
    const detail=await csCall(api,'POST','/gateway/business/get/cs/reception/merge/data/detail',
      {serviceCode:'getCsSellerClusterMergeDataDetail',param:{source:{value:['question']},groupType:{value:['seller+intent']},
        timeRange:{value:['ONE_DAY']},currentStartDay:{value:[job.date]},currentEndDay:{value:[job.date]},
        compareStartDay:{value:[prev]},compareEndDay:{value:[prev]}}})
    const cats=await csCall(api,'GET','/gateway/business/cs/data/question/get/categoryList')
    return {rows:csList(top),detail:detail?.data??detail??null,total:detail?.total??null,categories:cats?.dataList??[]}
  },
  task:async(api,job)=>{
    const cards=await csCall(api,'POST','/gateway/business/get/cs/reception/core/data',
      {serviceCode:'merchantCsIssueData',param:csParam(job.date)})
    const trend=await csCall(api,'POST','/gateway/business/get/cs/reception/core/data',
      {serviceCode:'merchantCsIssueDataTrend',param:csParam(job.date)})
    return {rows:csCards(cards),trend:csList(trend)}
  }
}
export const csViewNames=Object.keys(csViews)
export async function runCs(job,make=opts=>request.newContext(opts)){
  if(job.transport!=='http'||!job.shop||!job.shopId||!Array.isArray(job.httpSession))fail('kuaishou_http_session_required')
  const cookies=job.httpSession.filter(c=>typeof c.domain==='string'&&c.domain.includes('kwaixiaodian.com')&&
    (c.expires===-1||c.expires>Date.now()/1000))
  if(!cookies.length)fail('login_required')
  const view=csViews[job.view]
  if(!view)fail('kuaishou_invalid_view')
  const api=await make({storageState:{cookies,origins:[]},ignoreHTTPSErrors:false})
  try{
    const before=await who(api,{shop:job.shop,id:job.shopId,operator:job.operator},'identity_before')
    let payload
    try{payload=await view(api,job)}
    catch(e){
      const reason=fatal.has(e.message)?e.message:'kuaishou_failed'
      return {platform:'kuaishou',transport:'http',timezone:'Asia/Shanghai',date:job.date,view:job.view,
        verified:false,complete:false,reason,http:e.http,businessCode:e.businessCode,failure:e.failure,before}
    }
    const after=await who(api,{shop:job.shop,id:job.shopId,operator:before.userId},'identity_after')
    return {platform:'kuaishou',transport:'http',timezone:'Asia/Shanghai',date:job.date,view:job.view,
      verified:true,complete:true,before,after,...payload}
  }finally{await api.dispose()}
}
export async function runHttp(job,make=opts=>request.newContext(opts)){
  if(job.transport!=='http'||!job.shop||!job.shopId||!Array.isArray(job.httpSession))fail('kuaishou_http_session_required')
  const cookies=job.httpSession.filter(c=>typeof c.domain==='string'&&c.domain.includes('kwaixiaodian.com')&&
    (c.expires===-1||c.expires>Date.now()/1000))
  if(!cookies.length)fail('login_required')
  const api=await make({storageState:{cookies,origins:[]},ignoreHTTPSErrors:false})
  let last
  try{
    const before=await who(api,{shop:job.shop,id:job.shopId,operator:job.operator},'identity_before')
    last=before
    const endpoints=[],checks=[]
    const state={csrf:'',ctn:''},cache={}
    let stop
    for(const key of job.selection){
      const item=definitions.get(key)
      if(!item)fail('invalid_request')
      if(stop){endpoints.push({...item,status:'unavailable',reason:'not_attempted'});continue}
      try{
        const row=await report(api,item,job,before,state,cache)
        endpoints.push({...item,transport:'http',asAt:new Date().toISOString(),...row})
      }catch(e){
        const reason=fatal.has(e.message)?e.message:'kuaishou_failed'
        endpoints.push({...item,status:'unavailable',reason,http:e.http,businessCode:e.businessCode,failure:e.failure})
        if(fatal.has(reason))stop=Object.assign(new Error(reason),{http:e.http,businessCode:e.businessCode,retryAfterSeconds:e.retryAfterSeconds,failure:e.failure})
      }
    }
    if(!stop){
      try{last=await who(api,{shop:job.shop,id:job.shopId,operator:before.userId},'identity_after')}
      catch(e){stop=e}
    }
    if(stop){
      const start=['wrong_shop','identity_mismatch','identity_changed'].includes(stop.message)?-1:endpoints.findIndex(x=>x.status==='unavailable'&&x.reason===stop.message)
      if(start>=0){
        for(let i=start+1;i<endpoints.length;i++)if(endpoints[i].status!=='unavailable')endpoints[i]={...definitions.get(endpoints[i].key),status:'unavailable',reason:'identity_after_missing'}
      }else{
        // No request-level refusal exists, so the last identity boundary
        // failed. Discard every data row obtained since that boundary.
        for(let i=0;i<endpoints.length;i++)if(endpoints[i].status!=='unavailable')
          endpoints[i]={...definitions.get(endpoints[i].key),status:'unavailable',reason:'identity_after_missing'}
      }
    }
    for(const code of ['success_refund_order_amt','success_refund_order_num']){
      const values=['trade','refunds'].map(k=>endpoints.find(x=>x.key===k)?.metrics?.find(y=>y.code===code)?.value)
      if(values.every(Number.isFinite))checks.push({code,trade:values[0],refunds:values[1],matched:Math.abs(values[0]-values[1])<0.005})
    }
    const verified=endpoints.some(e=>['ok','empty','partial'].includes(e.status))
    return {platform:'kuaishou',transport:'http',timezone:'Asia/Shanghai',date:job.date,verified,
      complete:endpoints.every(e=>['ok','empty'].includes(e.status))&&checks.every(c=>c.matched),
      before,after:last,checks,endpoints,
      ...(stop?{reason:stop.message,http:stop.http,businessCode:stop.businessCode,retryAfterSeconds:stop.retryAfterSeconds,failure:stop.failure}:{}),
      ...(!verified&&!stop?{reason:endpoints[0]?.reason??'kuaishou_failed'}:{})}
  }finally{await api.dispose()}
}
export {catalog}
