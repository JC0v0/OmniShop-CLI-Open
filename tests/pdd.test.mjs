import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {parse,identity,verifyOwner,platformCode} from '../packages/pinduoduo/pdd-protocol.mjs'
import {daily,staff} from '../packages/pinduoduo/pdd-reports.mjs'
import {listResult,filterOk,returnCount,invoiceDetail} from '../packages/pinduoduo/pdd-lists.mjs'
import {normalizeMessages,userPage,matchKeyword} from '../packages/pinduoduo/pdd-chat.mjs'
import {windowFor} from '../packages/douyin/workbench-values.mjs'
const date='2026-12-27',{start,end}=windowFor(date)
const owner={id:'12345',name:'测试店'},uid='90071992547409933'
const catalog=JSON.parse(readFileSync(new URL('../packages/pinduoduo/pdd-catalog.json',import.meta.url),'utf8'))
assert.equal(catalog.length,17)
assert.equal(new Set(catalog.map(x=>x.key)).size,17)
assert.equal(catalog.find(x=>x.key==='orders').page,'/orders/list?tab=0')
const allOrders={orderType:0,afterSaleType:0,remarkStatus:-1,urgeShippingStatus:-1,groupStartTime:start,
  groupEndTime:end,pageNumber:1,pageSize:20,hideRegionBlackDelayShipping:false,mobile:''}
assert.equal(filterOk('orders',allOrders,1,date),true)
assert.equal(filterOk('orders',{...allOrders,pageNumber:2},2,date),true)
for(const override of [{orderType:1},{afterSaleType:1},{pageSize:1},{pageSize:null},{remarkStatus:1},
  {urgeShippingStatus:1},{hideRegionBlackDelayShipping:true},{mobile:'test'},
  {groupStartTime:1790738116,groupEndTime:1798514116}]){
  assert.equal(filterOk('orders',{...allOrders,...override},1,date),false)
}
assert.ok(catalog.every(x=>/^\/[a-zA-Z_\d/]+$/.test(x.path)&&!x.path.startsWith('//')&&!/update|reply|delete|send/.test(x.path)))
assert.equal(parse('{"id":90071992547409933}').id,uid)
assert.deepEqual(identity({mallName:'测试店',mallId:12345}),owner)
assert.throws(()=>identity({mallName:'测试店'}),/shop_identity/)
assert.throws(()=>verifyOwner([{mallId:12345},{mall_id:12346}],owner),/wrong_shop/)
assert.throws(()=>verifyOwner({mallName:'另一家'},owner),/wrong_shop/)
assert.equal(platformCode({success:false,error_code:1000000},200),'platform_error')
assert.equal(platformCode({success:true,error_code:1000000},200),null)
assert.equal(platformCode({success:true},429),'rate_limited')
assert.equal(platformCode({message:'请先上线'},200),'online_required')
assert.equal(platformCode({error_msg:'滑块验证'},200),'verification_required')
assert.equal(platformCode({code:200004,success:false,error_msg:'没有权限'},200),'permission_denied')
const hit=(args,data)=>({path:'/list',method:'POST',http:200,args,data})
// Reproduce the manual order response shape with synthetic rows only.
const orderEnvelope={success:true,errorCode:0,errorMsg:'成功',result:{
  totalItemNum:46304,pageItems:Array.from({length:20},(_,i)=>({orderSn:'fixture-'+i,groupTime:start+i}))
}}
assert.equal(platformCode(orderEnvelope,200),null)
assert.equal(platformCode({success:false,errorCode:40002,errorMsg:'操作频繁，请稍后再试'},200),'rate_limited')
const orderJob={date,limit:20}
const firstOrders=listResult('orders',[hit(allOrders,orderEnvelope.result)],orderJob,owner)
assert.equal(firstOrders.total,46304)
assert.equal(firstOrders.rows.length,20)
assert.equal(firstOrders.truncated,true)
assert.equal(firstOrders.status,'partial')
const defaultRange={...allOrders,groupStartTime:1790738116,groupEndTime:1798514116}
assert.throws(()=>listResult('orders',[hit(defaultRange,orderEnvelope.result)],orderJob,owner),/filter_unverified/)
console.log('PASS PDD order success envelope, partial page, 90-day exclusion and business error')
// Match the visible order list schema without persisting order details.
const manualDay='2026-12-28'
const manualArgs={...allOrders,groupStartTime:1798387200,groupEndTime:1798473599}
const manualRows=Array.from({length:20},(_,i)=>({
  order_sn:'synthetic-'+i,order_time:1798473480-i,order_status:0,order_amount:1234,confirm_time:0
}))
const orderSample=rows=>listResult('orders',[hit(manualArgs,{totalItemNum:247,pageItems:rows})],{date:manualDay,limit:20},owner)
const manualPage=orderSample(manualRows)
assert.equal(manualPage.total,247)
assert.equal(manualPage.rows.length,20)
assert.equal(manualPage.rows[0].time,'2026-12-28T23:58:00.000+08:00')
assert.equal(manualPage.rows[0].orderAmountYuan,12.34)
assert.equal(manualPage.rows[0].status,0)
assert.equal(manualPage.rows[0].payAmountYuan,null)
assert.equal(manualPage.truncated,true)
assert.throws(()=>orderSample([{...manualRows[0],order_time:1798473600,groupTime:1798473480},...manualRows.slice(1)]),/date_unverified/)
console.log('PASS PDD all-orders order_time, unpaid row, total vs first page and date boundaries')
const trade=hit({queryType:0},{dayList:[{stateDate:date,payOrdrCnt:0,payOrdrAmt:10.15},{stateDate:'2026-12-25',payOrdrCnt:18}]})
const v=daily('trade',trade,null,date,owner)
assert.equal(v.metrics[1].value,0)
assert.equal(v.metrics[2].value,null)
assert.equal(v.status,'partial')
assert.throws(()=>daily('trade',trade,null,'2026-12-24',owner),/no_data/)
assert.throws(()=>daily('trade',hit({}, {dayList:[{stateDate:date},{stateDate:date}]}),null,date,owner),/invalid_response/)
const q={statDate:date,sucRfOrdrAmt1d:0,sucRfOrdrCnt1d:0}
const conflict=daily('quality',hit({},q),hit({},[{...q,sucRfOrdrCnt1d:1}]),date,owner)
assert.equal(conflict.status,'partial')
assert.equal(conflict.checks.filter(e=>!e.matched).length,1)
const svc=hit({},{customerServiceTrendVO:{statDate:date,avgRplyTime1d:15,inqorUsrCnt1dRatio:null}})
const alt=hit({},{customerServiceTrendVOList:[{statDate:date,avgRplyTime1d:15,inqorUsrCnt1dRatio:0.23}]})
const metric=(r,code)=>r.metrics.find(x=>x.code===code)
assert.equal(metric(daily('service',svc,alt,date,owner),'inqorUsrCnt1dRatio').value,23)
const svcZero=hit({},{customerServiceTrendVO:{statDate:date,avgRplyTime1d:15,inqorUsrCnt1dRatio:0}})
assert.deepEqual(daily('service',svcZero,alt,date,owner).conversionSources,{daily:'valid',trend:'valid',selected:'conflict'})
assert.deepEqual(daily('service',svcZero,null,date,owner).conversionSources,{daily:'valid',trend:'unavailable',selected:'daily'})
assert.deepEqual(daily('service',svc,{...alt,code:1},date,owner).conversionSources,{daily:'null',trend:'unavailable',selected:null})
const customerSales=(amount,trendAmount)=>daily('service',
  hit({},{customerServiceTrendVO:{statDate:date,avgRplyTime1d:15,cfmOrdrAmt3d:amount}}),
  hit({},{customerServiceTrendVOList:[{statDate:date,cfmOrdrAmt3d:trendAmount}]}),date,owner)
const salesMetric=(...args)=>metric(customerSales(...args),'cfmOrdrAmt3d')
assert.equal(salesMetric(12345,12345).value,123.45)
assert.equal(salesMetric(0,100).value,0)
assert.equal(salesMetric(null,'56789').value,567.89)
assert.equal(salesMetric(null,null).value,null)
assert.equal(salesMetric(0.5,null).value,null)
assert.equal(salesMetric(Number.MAX_SAFE_INTEGER+1,null).value,null)
assert.deepEqual(customerSales(12345,12344).checks[0],{code:'cfmOrdrAmt3d',daily:12345,trend:12344,matched:false,sourceUnit:'分'})
const month=hit({},[{statDate:date,receiveUserCnt:9,complainCsUserCnt:null}])
const daySummary={...hit({startDate:date,endDate:date},{receiveUserCnt:9,complainCsUserCnt:0}),path:'/desert/stat/mallServiceOverviewData'}
const dayMetric=metric(daily('overview',month,daySummary,date,owner),'complainCsUserCnt')
assert.equal(dayMetric.value,0)
assert.equal(dayMetric.source,daySummary.path)
const replyTrend=hit({},[{statDate:date,artificialResponseTime:10.12}])
const compareTime=t=>daily('overview',replyTrend,{...daySummary,data:{artificialResponseTime:t}},date,owner).checks[0]
assert.deepEqual(compareTime(10.1234),{code:'artificialResponseTime',trend:10.12,summary:10.1234,matched:true,precisionSeconds:0.01,exact:false})
assert.equal(compareTime(10.13).matched,false)
assert.equal(metric(daily('overview',month,{...daySummary,args:{startDate:'2026-12-20',endDate:date}},date,owner),'complainCsUserCnt').value,null)
const stats=staff(hit({starttime:start,endtime:start},{data:[{cs_name:'甲',recv_user:0,reply_rate_3_min:0.75,cs_sales_amount:1234}]}),date,owner)
assert.equal(stats.rows[0].cs_sales_amount,12.34)
assert.equal(stats.rows[0].reply_rate_3_min,75)
assert.equal(stats.rows[0].recv_user,0)
assert.equal(stats.rows[0].consult_user_cnt,null)
assert.equal(stats.status,'partial')
assert.equal(stats.missingCounts.consult_user_cnt,1)
assert.ok(!stats.missing.includes('recv_user'))
const staffRows=rows=>staff(hit({starttime:start,endtime:start},rows),date,owner)
const zero={cs_name:'甲',...Object.fromEntries(Object.keys(stats.columns).map(k=>[k,0]))}
assert.equal(staffRows([zero]).status,'ok')
assert.equal(staffRows([]).status,'empty')
assert.throws(()=>staffRows([{cs_name:'乙'}]),/no_data/)
const mixed=staffRows([zero,{cs_name:'乙'},{cs_name:'丙',recv_user:1}])
assert.equal(mixed.rows.length,3)
assert.equal(mixed.missingCounts.recv_user,1)
assert.equal(mixed.missingCounts.inquiry_group_rate,2)
const withTotal=staffRows([zero,{uid:999999,cs_name:'店铺总计',inquiry_user:20,final_group_user:5,
  inquiry_group_rate:25,reply_rate_3_min:1,cs_sales_amount:12345}])
assert.equal(withTotal.status,'ok')
assert.equal(withTotal.rows.length,1)
assert.equal(withTotal.total.name,'店铺总计')
assert.equal(withTotal.total.inquiry_user,20)
assert.equal(withTotal.total.final_group_user,5)
assert.equal(withTotal.total.inquiry_group_rate,25)
assert.equal(withTotal.missingCounts.reply_rate_3_min,undefined)
assert.throws(()=>staffRows([{...zero,uid:999999},{...zero,cs_name:'店铺总计'}]),/invalid_response/)
const missingReply=staffRows([{...zero,reply_rate_3_min:null,consult_user_cnt:4},
  {...zero,reply_rate_3_min:null,recv_user:1},{...zero,reply_rate_3_min:null,recv_user:null},
  {...zero,uid:999999,reply_rate_3_min:null}])
assert.deepEqual(missingReply.missingReplyByReception,{zero:1,positive:1,unknown:1})
assert.equal(missingReply.missingCounts.reply_rate_3_min,2)
assert.equal(missingReply.notApplicableCounts.reply_rate_3_min,1)
assert.equal(missingReply.rows[0].reply_rate_3_min,null)
assert.equal(missingReply.status,'partial')
assert.deepEqual(missingReply.missingReplyReasons,{null:3})
const badRates=staffRows([{...zero,reply_rate_3_min:-1,reply_30s_rate:2,inquiry_group_rate:101},
  {...zero,reply_rate_3_min:'--'},{cs_name:'乙',recv_user:0},zero])
assert.deepEqual(badRates.missingReplyReasons,{out_of_range:1,invalid_number:1,absent:1})
assert.equal(badRates.rows[0].reply_rate_3_min,null)
assert.equal(badRates.rows[0].reply_30s_rate,null)
assert.equal(badRates.rows[0].inquiry_group_rate,null)
assert.equal(badRates.rows[3].reply_rate_3_min,0)
assert.throws(()=>staff(hit({starttime:start,endtime:end},[]),date,owner),/date_unverified/)

const opt={date,limit:20}
const parcel={pageNumber:1,pageSize:10,shippingTimeStart:start-42,shippingTimeEnd:end+13}
const parcelHit=(a,times)=>hit(a,{count:times.length,orderListDTO:times.map((t,i)=>({orderSn:'A'+i,trackNo:'T'+i,shippingTime:t}))})
const delivery=listResult('parcels',[parcelHit(parcel,[start-1,start,end*1000,end+1])],opt,owner)
assert.equal(delivery.total,2)
assert.equal(delivery.excluded,2)
assert.equal(delivery.status,'ok')
assert.equal(delivery.timeCoverage.complete,true)
const short=listResult('parcels',[parcelHit({...parcel,shippingTimeStart:start+15},[start+20])],opt,owner)
assert.equal(short.status,'partial')
assert.equal(short.total,null)
const products={page:1,size:10,is_onsale:1,sold_out:0,pre_sale_type:4,shipment_time_type:3,out_goods_sn_gray_flag:true}
for(const override of [{pre_sale_type:undefined},{shipment_time_type:undefined},{pre_sale_type:1},
  {shipment_time_type:2},{pre_sale_type:'4'},{shipment_time_type:'3'},{sold_out:1},{is_onsale:0}]){
  assert.equal(filterOk('products',{...products,...override},1,date),false)
}
const examples=[
  ['products',products,{total:1,goods_list:[{goods_id:'100',goods_name:'示例商品',quantity:0}]}],
  ['orders',{pageNumber:1,pageSize:10,orderType:0,groupStartTime:start,groupEndTime:end},{totalItemNum:1,pageItems:[{orderSn:'order',groupTime:start,orderAmount:1200}]}],
  ['aftersales',{pageNumber:1,pageSize:10,startCreatedTime:start,endCreatedTime:end},{total:1,list:[{id:'01',createdAt:start,refundAmount:345}]}],
  ['reviews',{pageNo:1,pageSize:10,startTime:start,endTime:end},{totalRows:1,data:[{reviewId:'101',createTime:end,comment:'很好'}]}],
  ['invoices',{page_no:1,page_size:10,invoice_display_status:0,apply_time_start:start,apply_time_end:end},{total:1,list:[{serial_no:'001',apply_time:end,invoice_amount:2000}]}]
]
for(const [k,a,d] of examples){
  assert.equal(listResult(k,[hit(a,d)],opt,owner).status,'ok',k)
  assert.equal(filterOk(k,{...a,searchText:'foreign'},1,date),false)
  assert.equal(filterOk(k,a,2,date),false)
  if(k!=='products')assert.equal(filterOk(k,a,1,'2026-12-26'),false)
}
const truncated=listResult('products',[hit({...products,size:1},{total:2,goods_list:[{goods_id:1}]})],{date,limit:1},owner)
assert.equal(truncated.total,2)
assert.equal(truncated.status,'partial')
assert.equal(truncated.truncated,true)
const salePage=(n,kind)=>hit({pageNumber:n,pageSize:1,startCreatedTime:start,endCreatedTime:end},
  {total:2,list:[{id:String(n),afterSalesType:kind,createdAt:start+n,afterSalesReasonDesc:'仅测试'}]})
assert.equal(returnCount([salePage(1,2),salePage(2,1)],date,owner).total,1)
assert.equal(returnCount([salePage(1,1),salePage(2,1)],date,owner).total,0)
assert.throws(()=>returnCount([salePage(1,2)],date,owner),/list_incomplete/)
assert.throws(()=>returnCount([salePage(1,2),salePage(2,null)],date,owner),/list_incomplete/)
const named=salePage(1,2)
named.data.list[0].afterSalesTypeName='退货退款'
assert.equal(returnCount([named,salePage(2,1)],date,owner).total,1)
named.data.list[0].afterSalesTypeName='未发货退款'
assert.throws(()=>returnCount([named,salePage(2,1)],date,owner),/filter_unverified/)
const invPage=(n,amount)=>hit({page_no:n,page_size:1,invoice_display_status:0,apply_time_start:start,apply_time_end:end},
  {total:2,list:[{order_sn:'order'+n,serial_no:'A'+n,apply_time:start,invoice_amount:amount,letterhead:'模拟抬头',payer_register_no:'模拟税号',status:3}]})
const invHits=[invPage(1,1234),invPage(2,0)]
const detailResult=invoiceDetail(invHits,{date,orderId:'order2'},owner)
assert.equal(detailResult.applications.length,1)
assert.equal(detailResult.applications[0].invoiceAmountYuan,0)
assert.equal(detailResult.applications[0].title,'模拟抬头')
assert.equal(detailResult.applications[0].displayStatus,'待开票')
assert.throws(()=>invoiceDetail(invHits,{date,orderId:'order3'},owner),/invoice_not_found/)
assert.throws(()=>invoiceDetail([invHits[0]],{date,orderId:'order1'},owner),/list_incomplete/)
const queue=listResult('pending',invHits,{date:'2026-12-28',limit:10},owner)
assert.equal(queue.start,date)
assert.equal(queue.date,null)
assert.equal(queue.end,date)
assert.equal(queue.total,2)
assert.ok(!JSON.stringify(queue).includes('模拟'))
assert.equal(filterOk('pending',{...invHits[0].args,invoice_display_status:1},1,date),false)

const args={pageNum:1,pageSize:10,startTime:start,endTime:end}
const userHit=hit(args,{total:1,convUsers:[{uid,nickname:'客***'}]})
assert.equal(userPage(userHit,1,date,owner).list[0].uid,uid)
assert.throws(()=>userPage(userHit,1,'2026-12-26',owner),/filter_unverified/)
assert.throws(()=>userPage(hit(args,{total:2,convUsers:[{uid},{uid}]}),1,date,owner),/chat_mismatch/)
const body=' 12345678901 a@example.org https://example.invalid/测试 *\n原样😊 '
const customer={from:{role:'user',uid},type:0,content:body,ts:start*1000,msgId:'101'}
const agent={from:{role:'mall_cs',csname:'客服甲'},to:{role:'user',uid},type:0,ts:end,msgId:'102',content:'你好'}
const one=(messages,extras={})=>hit({...args,uid},{total:messages.length,contentList:messages,userInfo:{uid},mallInfo:{mallId:owner.id},...extras})
const thread=normalizeMessages([one([JSON.stringify(agent),customer])],owner,date,uid)
assert.deepEqual(thread.messages.map(x=>x.role),['buyer','staff'])
assert.equal(thread.messages[0].text,body)
assert.equal(thread.messages[1].staffName,'客服甲')
assert.equal(thread.complete,true)
const noText=normalizeMessages([one([{...customer,content:null}])],owner,date,uid)
assert.equal(noText.complete,false)
assert.ok(noText.warnings.includes('message_text_missing'))
assert.equal(noText.messages[0].text,null)
assert.equal(normalizeMessages([one([{...customer,type:24,content:null}])],owner,date,uid).complete,true)
const anchored=one([{direction:false,msgId:201,csname:'示例',type:0,ts:start,content:'问'},
  {direction:true,msgId:202,csname:'示例',type:0,ts:start+1,content:'答'},
  {direction:true,msgId:203,csname:'示例',type:24,ts:start+2,content:'卡片'}],{pageNum:1})
delete anchored.args.pageNum
anchored.args.msgId=203
assert.deepEqual(normalizeMessages([anchored],owner,date,uid,null,'203').messages.map(x=>x.role),['buyer','staff','merchant'])
assert.throws(()=>normalizeMessages([anchored],owner,date,uid,null,'204'),/chat_mismatch/)
assert.throws(()=>normalizeMessages([anchored],owner,date,uid),/chat_mismatch/)
assert.throws(()=>userPage(hit(args,{...userHit.data,mallInfo:{mallId:'999'}}),1,date,owner),/wrong_shop/)
const search=matchKeyword([thread,{complete:false,conversationId:'x',nextOffset:4,warnings:['output_limit']}],'原样')
assert.equal(search.matchedOnPage,1)
assert.equal(search.checkedOnPage,2)
assert.equal(search.sessions[0].matchingMessages,1)
assert.equal(search.unverified[0].nextOffset,4)
assert.equal(normalizeMessages([one([customer,customer])],owner,date,uid).complete,false)
assert.equal(normalizeMessages([one([{...agent,ts:null}])],owner,date,uid).complete,false)
assert.equal(normalizeMessages([one([{...customer,ts:end+1}])],owner,date,uid).messages.length,0)
assert.equal(normalizeMessages([one([agent],{total:3})],owner,date,uid).complete,false)
assert.throws(()=>normalizeMessages([one([agent],{mallInfo:{mallName:'乙'}})],owner,date,uid),/wrong_shop/)
assert.throws(()=>normalizeMessages([one([{...agent,to:{uid:'12'}}])],owner,date,uid),/chat_mismatch/)
assert.throws(()=>normalizeMessages([one([agent],{userInfo:{uid:'123'}})],owner,date,uid),/chat_mismatch/)
const ord='261227-123456789012345'
const byOrder=hit({...args,pageNum:0,orderSn:ord},{messageList:[JSON.stringify(customer)],total:1})
assert.equal(normalizeMessages([byOrder],owner,date,null,ord).orderEchoed,false)
assert.throws(()=>normalizeMessages([byOrder],owner,date,null,'other'),/chat_mismatch/)
console.log('PASS PDD identity, calendar, metric consistency, 6 business lists, chat ownership, pagination and source text')
