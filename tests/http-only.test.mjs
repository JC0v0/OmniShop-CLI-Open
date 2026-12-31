import './offline-provider.test-helper.mjs'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {chromium} from 'playwright-core'
const {listArgs,runHttp}=await import('../packages/pinduoduo/pdd-http.mjs')
import {platformStatus} from '../packages/pinduoduo/pdd-protocol.mjs'
import {runPdd,catalog} from '../packages/pinduoduo/pdd.mjs'
import {run as workbench} from '../packages/douyin/workbench.mjs'
import {collectSections,sectionArgs} from '../packages/compass/sections.mjs'
import {sections} from '../packages/compass/section-routes.mjs'

const shop='测试店',shopId='202612',date='2026-12-28'
const base={transport:'http',action:'get',date,shop,shopId,limit:20,selection:['orders'],
 httpSession:[{name:'fixture',value:'never-print-this-marker',domain:'mms.pinduoduo.com',path:'/',expires:-1}]}
const identity='/earth/api/mallInfo/querySimpleCredential'
const paths=Object.fromEntries(catalog.map(c=>[c.key,c.path]))
assert.deepEqual(listArgs('orders',date,1),{
  orderType:0,afterSaleType:0,remarkStatus:-1,urgeShippingStatus:-1,
  groupStartTime:1798387200,groupEndTime:1798473599,pageNumber:1,pageSize:20,
  hideRegionBlackDelayShipping:false,mobile:''
})
let launches=0
for(const method of ['launch','launchPersistentContext','connectOverCDP']){
  chromium[method]=async()=>{launches++;throw Error('unexpected browser access')}
}
function mock(mode,intercept=()=>undefined){
 const calls=[]
 let owners=0,disposed=false
 const route=async(method,url,opts)=>{
   const u=new URL(url),args=opts.data??opts.params
   assert.equal(u.origin,'https://mms.pinduoduo.com')
   assert.equal(opts.maxRedirects,0)
   assert.equal(opts.maxRetries,0)
   const path=u.pathname
   calls.push(path)
   const respond=(result,extra={})=>({headers:()=>({}),status:()=>200,dispose:async()=>{},
      text:async()=>JSON.stringify({success:true,errorCode:0,result,...extra})})
   const response=intercept(path,args,respond)
   if(response)return response
   if(path===identity){
     assert.equal(method,'GET')
     owners++
     return respond({merchantMainSimpleVO:{mallName:shop,mallId:mode==='switch'&&owners>1?'202613':shopId}})
   }
   if(path===paths.trade)return respond({dayList:[{stateDate:date,payOrdrCnt:1}]})
   if(path===paths.history)return respond({total:1,convUsers:[{uid:'110',nickname:'测试'}]})
   if(path==='/latitude/search/message/getMessages')return respond({total:1,userInfo:{uid:'110'},
     contentList:[{from:{role:'user',uid:'110'},msgId:'111',type:0,content:'测试',ts:1798387200}]})
   if(path===paths.invoices)return respond({total:1,list:[{serial_no:'112',order_sn:'123',apply_time:1798387200,invoice_amount:100}]})
   assert.equal(path,paths.orders)
   assert.equal(method,'POST')
   assert.equal(args.groupStartTime,1798387200)
   assert.equal(args.groupEndTime,1798473599)
   if(mode==='limit')return respond(null,{success:false,errorCode:40002,errorMsg:'操作频繁，请稍后再试'})
   if(mode==='verify')return respond(null,{success:false,errorMsg:'请完成安全验证'})
   const pageItems=Array.from({length:args.pageNumber===1?20:1},(_,i)=>({
     order_sn:'item-'+args.pageNumber+'-'+i,order_time:1798387200+i,mallId:shopId,order_amount:1900}))
   return respond({totalItemNum:21,pageItems})
 }
 const make=async()=>({get:(...a)=>route('GET',...a),post:(...a)=>route('POST',...a),dispose:async()=>{disposed=true}})
 return {calls,make,closed:()=>disposed}
}
for(const mode of ['ok','limit','verify','switch']){
 const api=mock(mode)
 const output=runHttp({...base,limit:21},api.make)
 if(mode==='switch')await assert.rejects(output,e=>e.message==='wrong_shop'&&e.failure.stage==='identity_after')
 else{
   const result=await output
   assert.ok(!JSON.stringify(result).includes('never-print-this-marker'))
   if(mode==='ok'){
     assert.equal(result.complete,true)
     assert.equal(result.endpoints[0].rows.length,21)
     assert.deepEqual(api.calls,[identity,paths.orders,paths.orders,identity])
   }else{
     assert.equal(result.verified,false)
     assert.equal(result.reason,mode==='limit'?'rate_limited':'verification_required')
     assert.deepEqual(api.calls,[identity,paths.orders])
     assert.equal(result.orderFailure.targetDateMatched,true)
     assert.equal(result.failure.endpoint,'recentOrderList')
     assert.equal(result.failure.pageSize,20)
     assert.equal(result.failure.page,1)
     assert.equal(result.failure.stage,'query')
     if(mode==='limit')assert.deepEqual(result.failure.signals,['frequency','retry_later'])
   }
 }
 assert.ok(api.closed())
}
// The in-stock list uses the same seven business fields on every page.
const productRequests=[]
const goodsApi=mock(null,(path,args,respond)=>{
  if(path!==paths.products)return
  productRequests.push({...args})
  const goods_list=Array.from({length:args.page===1?10:5},(_,i)=>({
    id:String(10*(args.page-1)+i+1),mall_id:shopId,quantity:i
  }))
  return respond({total:15,goods_list})
})
const goods=await runHttp({...base,selection:['products'],limit:15},goodsApi.make)
assert.deepEqual(productRequests,[1,2].map(page=>({
  out_goods_sn_gray_flag:true,pre_sale_type:4,page,shipment_time_type:3,is_onsale:1,sold_out:0,size:10
})))
assert.deepEqual(goodsApi.calls,[identity,paths.products,paths.products,identity])
assert.equal(goods.complete,true)
assert.equal(goods.endpoints[0].total,15)
assert.equal(goods.endpoints[0].rows.length,15)
assert.equal(goods.endpoints[0].pages,2)
assert.equal(goods.endpoints[0].period,'snapshot')
for(const key of ['orders','products']){
  const api=mock(null,(path,args,respond)=>path===paths[key]&&respond(key==='orders'
    ?{pageNumber:2,totalItemNum:0,pageItems:[]}:{page:2,total:0,goods_list:[]}))
  const result=await runHttp({...base,selection:[key]},api.make)
  assert.equal(result.reason,'page_changed')
  assert.equal(result.verified,false)
  assert.deepEqual(api.calls,[identity,paths[key],identity])
}
console.log('PASS PDD goodsList seven fields and two-page inventory snapshot')
const partial=await runHttp({...base,selection:['trade','orders','reviews']},mock('limit').make)
assert.equal(partial.verified,true)
assert.equal(partial.complete,false)
assert.equal(partial.endpoints[2].reason,'not_attempted')
const chat=await runHttp({...base,action:'sessions',withMessages:true,page:1,size:2},mock().make)
assert.equal(chat.sessions[0].messages[0].text,'测试')
const refused=(respond,code,msg)=>respond(null,{success:false,errorCode:code,errorMsg:msg+' never-print-this-marker'})
const summaryPath='/desert/stat/mallServiceOverviewData'
const staffPath='/chats/csReportDetail'
for(const mode of ['mismatch','nested','refused','zero']){
  const api=mock(null,(path,args,respond)=>{
    if(path===paths.service)return respond({customerServiceTrendVO:{statDate:date,avgRplyTime1d:15}})
    if(path.endsWith('/queryServiceTrend'))return respond({customerServiceTrendVOList:[]})
    if(path===summaryPath)return respond({statDate:date,mallId:shopId,inquiryOrderTransformRate:null})
    if(path===staffPath){
      if(mode==='refused')return refused(respond,40002,'操作频繁，请稍后再试')
      const rows=[{mallId:mode==='zero'?shopId:'99999999',uid:12,inquiry_user:0}]
      return respond(mode==='nested'?{data:rows}:rows)
    }
  })
  const result=runHttp({...base,selection:mode==='zero'?['service']:['service','orders']},api.make)
  if(mode==='zero')assert.deepEqual((await result).endpoints[0].notApplicable,['inqorUsrCnt1dRatio'])
  else if(mode==='refused')assert.equal((await result).reason,'rate_limited')
  else await assert.rejects(result,/wrong_shop/)
  assert.ok(api.calls.includes(staffPath)&&!api.calls.includes(paths.orders)&&api.closed())
}
for(const ratio of [0,0.245,null,1.2]){
  const api=mock(null,(path,args,respond)=>{
    if(path===paths.service)return respond({customerServiceTrendVO:{statDate:date,avgRplyTime1d:15}})
    if(path.endsWith('/queryServiceTrend'))return respond({customerServiceTrendVOList:[]})
    if(path===paths.overview)return respond([{statDate:date,receiveUserCnt:3}])
    if(path===staffPath)return respond([])
    if(path===summaryPath)return respond({statDate:date,mallId:shopId,inquiryOrderTransformRate:ratio})
  })
  const result=await runHttp({...base,selection:['service','overview']},api.make)
  assert.equal(api.calls.filter(p=>p===summaryPath).length,1)
  const [service,overview]=result.endpoints
  assert.ok(service.missing.includes('inqorUsrCnt1dRatio'))
  assert.equal(service.status,'partial')
  assert.deepEqual(service.shopConversion,overview.shopConversion)
  assert.equal(service.shopConversion?.value??null,ratio===null||ratio>1?null:ratio*100)
}
const emptyPage=mock(null,(path,args,respond)=>path.endsWith('/getMessages')&&respond({total:5,contentList:[]}))
const incomplete=await runHttp({...base,action:'sessions',withMessages:true,page:1,size:1},emptyPage.make)
assert.equal(incomplete.complete,false)
assert.equal(emptyPage.calls.filter(p=>p.endsWith('/getMessages')).length,1)
function salesApi(total){
  return mock(null,(path,args,respond)=>{
    if(path!==paths.aftersales)return
    const offset=(args.pageNumber-1)*10
    const list=Array.from({length:Math.min(total-offset,10)},(_,i)=>({
      after_sales_id:String(offset+i+1),created_at:1798387200,after_sales_type:i===0?2:1,
      after_sales_status:offset?null:0,refund_amount:1234
    }))
    return respond({list,total})
  })
}
for(const selection of [['returns','aftersales'],['aftersales','returns']]){
  const api=salesApi(11)
  const result=await runHttp({...base,selection},api.make)
  assert.deepEqual(api.calls,[identity,paths.aftersales,paths.aftersales,identity])
  assert.equal(result.complete,true)
  assert.deepEqual(result.endpoints.map(e=>e.key),selection)
  const returns=result.endpoints.find(e=>e.key==='returns')
  assert.equal(returns.total,2)
  assert.deepEqual(returns.byStatus,[{status:0,count:1},{status:null,count:1}])
  assert.equal(result.endpoints.find(e=>e.key==='aftersales').rows[0].requestedRefundYuan,12.34)
}
const capped=salesApi(501)
const cappedResult=await runHttp({...base,selection:['returns','aftersales']},capped.make)
assert.equal(capped.calls.filter(p=>p===paths.aftersales).length,50)
assert.equal(cappedResult.complete,false)
assert.equal(cappedResult.endpoints[0].reason,'page_limit')
assert.equal(cappedResult.endpoints[0].total,undefined)
assert.equal(cappedResult.endpoints[1].status,'partial')
assert.equal(cappedResult.endpoints[1].scanned,500)
assert.equal(cappedResult.endpoints[1].truncated,true)
const broken=mock(null,(path,args,respond)=>path===paths.aftersales&&respond({total:1,list:[]}))
const failed=await runHttp({...base,selection:['returns','aftersales']},broken.make)
assert.deepEqual(broken.calls,[identity,paths.aftersales,identity])
assert.deepEqual(failed.endpoints.map(e=>e.reason),['list_incomplete','list_incomplete'])
const packages=mock(null,(path,args,respond)=>path===paths.parcels&&respond({count:1001,
  orderListDTO:Array.from({length:20},(_,i)=>({orderSn:`${args.pageNumber}-${i}`,trackNo:'T',shippingTime:1798387200}))}))
const [shipment]=(await runHttp({...base,selection:['parcels']},packages.make)).endpoints
assert.equal(shipment.status,'partial')
assert.equal(shipment.reason,'page_limit')
assert.equal(shipment.timeCoverage.complete,false)
assert.equal(shipment.total,null)
assert.equal(shipment.rows.length,base.limit)
assert.equal(shipment.scanned,1000)
for(const stage of ['identity_between','identity_after']){
  let checks=0
  const api=mock(null,(path,args,respond)=>{
    if(path===identity&&++checks===3)return refused(respond,54001,'请求频繁，请2分钟后再试')
  })
  const selection=['trade','orders']
  if(stage==='identity_between')selection.push('history')
  const result=await runHttp({...base,selection},api.make)
  assert.equal(result.failure.stage,stage)
  assert.equal(result.retryAfterSeconds,120)
  assert.equal(result.verified,true)
  assert.equal(result.complete,false)
  assert.equal(result.endpoints[0].metrics.find(x=>x.code==='payOrdrCnt').value,1)
  assert.deepEqual(result.endpoints[1],{key:'orders',status:'unavailable',reason:'identity_after_missing'})
  if(selection.length===3)assert.equal(result.endpoints[2].reason,'not_attempted')
  assert.deepEqual(api.calls,[identity,paths.trade,identity,paths.orders,identity])
  assert.doesNotMatch(JSON.stringify(result),/never-print-this-marker|item-1-/)
}
console.log('PASS PDD shared aftersales pages, return status counts, page cap and group verification stops')
for(const [raw,msg,reason] of [
  [40002,'','platform_rejected'],[54001,'稍后再试','platform_rejected'],
  [40002,'请完成安全验证','verification_required'],[40002,'参数错误','parameter_error'],
  [40002,'没有权限','permission_denied'],[40002,'请重新登录','login_required'],
  [54001,'操作频繁','rate_limited']
]){
  const api=mock(null,(path,args,respond)=>path===paths.products&&refused(respond,raw,msg))
  const output=await runHttp({...base,selection:['products','orders']},api.make)
  assert.equal(output.reason,reason)
  assert.equal(output.businessCode,raw)
  assert.equal(output.http,200)
  assert.equal(output.failure.endpoint,'goodsList')
  assert.equal(output.failure.page,1)
  assert.equal(output.failure.pageSize,10)
  assert.equal(output.failure.targetDateMatched,undefined)
  assert.equal(output.endpoints[1].reason,'not_attempted')
  assert.deepEqual(api.calls,[identity,paths.products])
  assert.ok(!JSON.stringify(output).includes('never-print-this-marker'))
}
const dated=platformStatus({success:false,error_msg:'操作频繁，请2分钟后再试'},200,'30')
assert.equal(dated.retryAfterSeconds,120)
assert.deepEqual(dated.signals,['frequency','retry_later','retry_header','retry_message'])
assert.equal(platformStatus({success:false,errorMsg:'请求频繁'},200).retryAfterSeconds,undefined)
assert.equal(platformStatus(null,429,'180').retryAfterSeconds,180)
const pageTwo=mock(null,(path,args,respond)=>path===paths.orders&&args.pageNumber===2&&{
  ...refused(respond,0,''),status:()=>429,headers:()=>({'retry-after':'125'}),text:async()=>'not json'
})
const paged=await runHttp({...base,limit:21},pageTwo.make)
assert.equal(paged.reason,'rate_limited')
assert.equal(paged.retryAfterSeconds,125)
assert.equal(paged.http,429)
assert.equal(paged.orderFailure.stage,'pagination')
assert.equal(paged.failure.page,2)
assert.equal(paged.endpoints[0].rows,undefined)
assert.deepEqual(pageTwo.calls,[identity,paths.orders,paths.orders])
const messages='/latitude/search/message/getMessages'
const firstChat={...base,action:'sessions',withMessages:true,page:1,size:1}
for(const [block,stage] of [['before','identity_before'],['users','query'],['messages','query'],['after','identity_after']]){
  let owners=0
  const api=mock(null,(path,args,respond)=>{
    if(path===identity)owners++
    if(path===identity&&(owners===1?block==='before':block==='after')||
        path===paths.history&&block==='users'||path===messages&&block==='messages'){
      return refused(respond,54001,'请求频繁，请稍后重试')
    }
  })
  const route=[identity,paths.history,messages,identity].slice(0,['before','users','messages','after'].indexOf(block)+1)
  await assert.rejects(runHttp(firstChat,api.make),e=>{
    assert.equal(e.message,'rate_limited')
    assert.equal(e.failure.endpoint,route.at(-1).split('/').at(-1))
    assert.equal(e.failure.stage,stage)
    if(block==='messages'){
      assert.equal(e.failure.uidType,'number')
      assert.equal(e.failure.pageSize,20)
      assert.equal(e.failure.targetDateMatched,true)
    }
    assert.doesNotMatch(JSON.stringify(e),/never-print-this-marker|110|测试/)
    return true
  })
  assert.deepEqual(api.calls,route)
  assert.ok(api.closed())
}
const longId='90071992547409933'
const exact=mock(null,(path,args,respond)=>{
  if(path===paths.history)return respond({total:1,convUsers:[{uid:longId}]})
  if(path===messages){
    assert.equal(args.uid,longId)
    return respond({total:0,userInfo:{uid:longId},contentList:[]})
  }
})
assert.equal((await runHttp(firstChat,exact.make)).complete,true)
for(const mode of ['network_error','invalid_response']){
  const api=mock(null,(path,args,respond)=>{
    if(path!==paths.products)return
    if(mode==='network_error')throw Error('never-print-this-marker')
    return {...respond(null),text:async()=>'never-print-this-marker'}
  })
  const result=await runHttp({...base,selection:['products']},api.make)
  assert.equal(result.reason,mode)
  assert.equal(result.endpoints[0].failure.endpoint,'goodsList')
  assert.equal(result.endpoints[0].http,mode==='network_error'?undefined:200)
  assert.doesNotMatch(JSON.stringify(result),/never-print-this-marker/)
}
console.log('PASS PDD HTTP error evidence, cooldown hints, message vs. user query, exact IDs, stop and privacy')
const invoice=await runHttp({...base,action:'invoice-detail',orderId:'123'},mock().make)
assert.equal(invoice.applications[0].invoiceAmountYuan,1)
await assert.rejects(runPdd({...base,transport:'visible_browser'}),/invalid_request/)
await assert.rejects(runPdd({...base,httpSession:[]}),/login_required/)
for(const ep of sections.flatMap(s=>s.endpoints))assert.ok(sectionArgs(ep,date))
const response=j=>({ok:()=>true,status:()=>200,headers:()=>({'content-type':'application/json'}),json:async()=>j,dispose:async()=>{}})
const api={get:async url=>response(url.endsWith('account_list')?{st:0,data:{account_list:[{is_disable:false}]}}:
  url.endsWith('/shop/info')?{code:0,data:{shop_name:shop,shop_id:shopId}}:{st:0,data:[{create_time:1798387200}],total:1}),dispose:async()=>{}}
const sectionsOut=await collectSections({date,id:shopId,selection:['audience.accounts'],api})
assert.equal(sectionsOut[0].endpoints[0].value.enabled,1)
const probed=[]
const identityApi=async()=>({...api,get:async url=>{probed.push(url);return api.get(url)}})
const loginJob={shop,date,identityOnly:true,selection:[],cookies:JSON.stringify([{domain:'.jinritemai.com',expires:-1}])}
const proof=await workbench(loginJob,identityApi)
assert.equal(proof.before.id,shopId)
assert.equal(probed.length,1)
assert.ok(probed[0].endsWith('/shop/info'))
await assert.rejects(workbench({...loginJob,shopId:'998877',identityOnly:false,selection:['orders.daily']},identityApi),/wrong_shop/)
assert.equal(probed.length,2)
const {probe}=await import('../packages/compass/compass.mjs')
const proofCompass=await probe(loginJob,async()=>({get:async url=>{
  assert.ok(url.endsWith('/get_account_info'))
  return response({st:0,data:{account_name:shop,account_id:shopId}})
},dispose:async()=>{}}))
assert.equal(proofCompass.before.id,shopId)
assert.equal(proofCompass.verified,true)
const verifyPdd=mock('ok')
await runHttp({...base,action:'verify_identity'},verifyPdd.make)
assert.deepEqual(verifyPdd.calls,[identity])
const work=await workbench({shop,date,selection:['orders.daily'],cookies:JSON.stringify([{domain:'.jinritemai.com',expires:-1}])},async()=>api)
assert.equal(work.verified,true)
assert.equal(work.sections[0].endpoints[0].metrics[0].value,1)
for(const name of [
  'compass/compass-score',
  'compass/compass-anti',
  'shared/http-status',
  'compass/sections',
  'douyin/workbench',
  'douyin/parcels',
  'feige/feige',
  'feige/feige-chat',
  'compass/compass',
  'pinduoduo/pdd',
  'pinduoduo/pdd-http',
  'pinduoduo/pdd-anti',
  'pinduoduo/pdd-lists',
  'pinduoduo/pdd-chat',
  'pinduoduo/pdd-reports',
  'compass/observe',
  'kuaishou/kuaishou-http',
  'kuaishou/kuaishou-protocol',
  'kuaishou/kuaishou-identity',
  'kuaishou/kuaishou-products'
]){
 const text=readFileSync(new URL('../packages/'+name+'.mjs',import.meta.url),'utf8')
 if(name.startsWith('kuaishou/'))assert.doesNotMatch(text,/kuaishou-(?:browser|captcha|login|session)\.mjs|\bjob\.profile\b/,name)
  assert.doesNotMatch(text,/\b(?:chromium|firefox|webkit|nativeProfile|openProfile|launchPersistentContext|connectOverCDP|newCDPSession)\b|\.(?:goto|newPage|waitForResponse|click|locator|evaluate)\s*\(|\.(?:on|once)\s*\(\s*['"](?:response|request)['"]/,name)
}
const wdt=readFileSync(new URL('../src/platforms/wdt.rs',import.meta.url),'utf8')
assert.match(wdt,/reqwest::blocking::Client/)
assert.doesNotMatch(wdt,/Command::new|invoke_bounded|wdt-login|wdt-session-v1|playwright|chromium|connectOverCDP/i)
const wdtAuth=readFileSync(new URL('../src/auth/wdt_account.rs',import.meta.url),'utf8')
const queryPath=wdtAuth.slice(wdtAuth.indexOf('fn verified_query'),wdtAuth.indexOf('#[cfg(test)]'))
assert.match(queryPath,/wdt::query/)
assert.doesNotMatch(queryPath,/Command::new|invoke_bounded|wdt-login|wdt-session-v1|openProfile/)
for(const file of ['../scripts/dev.ps1']){
 const source=readFileSync(new URL(file,import.meta.url),'utf8')
 assert.doesNotMatch(source,/visible[_-]?browser|pdd\s+visible|--browser-only/i,file)
}
assert.equal(launches,0)
console.log('PASS HTTP-only order pages, date, identity changes, limits, partial batches, chat, invoice, Compass and workbench')

// Kuaishou business reads, identity and login helpers share the same offline gate.
import './kuaishou.test.mjs'
import './kuaishou-identity.test.mjs'
// Register timed login fixtures after the main module's synchronous HTTP fixtures finish.
import './kuaishou-products.test.mjs'
import './kuaishou-seller.test.mjs'
import './kuaishou-cs.test.mjs'
await import('./kuaishou-login.test.mjs')
