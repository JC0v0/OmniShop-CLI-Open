import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import {readMetrics,windowFor,dailyScope,count} from '../packages/douyin/workbench-values.mjs'
import {totals,listCheck,readParcels} from '../packages/douyin/parcels.mjs'
const catalog=JSON.parse(readFileSync(new URL('../packages/douyin/workbench-catalog.json',import.meta.url),'utf8'))
const endpoints=catalog.flatMap(t=>t.endpoints)
assert.equal(new Set(endpoints.map(e=>e.id)).size,33)
assert.ok(endpoints.every(e=>e.path.startsWith('/')&&!/submit|replycomment|save|update|create|delete/i.test(e.path)))
const date='2026-12-27'
const {start,end}=windowFor(date)
assert.equal(start,1798300800)
assert.equal(end,1798387199)
assert.equal(count('0'),0)
for(const v of [null,undefined,'',false,-2,'1万','3.1'])assert.equal(count(v),null)
const day={create_time_start:start,create_time_end:end}
const orders={st:0,total:2,data:[{create_time:start},{create_time:end}]}
const run=(k,args,j)=>readMetrics(k,args,j,date)
assert.equal(run('orders.daily',day,orders).metrics[0].value,2)
assert.equal(run('orders.daily',{...day,create_time_end:end+1},orders).reason,'range_mismatch')
assert.equal(run('orders.daily',day,{st:0,total:1,data:[{create_time:start-1}]}).reason,'unexpected_item_time')
assert.equal(run('orders.daily',day,{st:0,total:0,data:[]}).status,'empty')
assert.equal(run('orders.daily',day,{st:0,data:[]}).status,'unavailable')
assert.equal(run('orders.daily',day,{st:11001,total:0}).status,'unavailable')
const after={apply_time_start:start,apply_time_end:end,after_sale_type:'return',after_sale_status:''}
assert.ok(dailyScope('aftersales.returns',after,date))
assert.ok(!dailyScope('aftersales.daily',after,date))
assert.ok(!dailyScope('aftersales.returns',{...after,after_sale_status:'pending'},date))
const item={after_sale_info:{apply_time:end,order_id:'fixture',mobile:'sensitive'}}
const reading=run('aftersales.returns',after,{code:0,total:1,data:{items:[item]}})
assert.equal(reading.metrics[0].value,1)
assert.ok(!JSON.stringify(reading).includes('sensitive'))
assert.ok(!dailyScope('reviews.daily',{comment_time_from:start,comment_time_to:end,status_filter:1},date))
assert.equal(run('invoices.daily',day,{code:0,total:1,data:[{apply_time:'2026-12-27 23:59:59'}]}).metrics[0].value,1)
assert.equal(run('invoices.pending',{},{code:0,data:{wait_blue:'0',wait_red:'0'}}).status,'partial')
console.log('PASS merchant day limits, return filters, empty, partial and redacted results')

const states={Total:3,ShippedCount:1,ReceivedCount:0,TransitCount:1,DeliveryCount:0,ReadyPickCount:0,SignedCount:1,RejectionCount:0,CancelCount:0}
assert.equal(totals(states,{action:'0'}).stateSum,3)
assert.equal(totals(states,{action:'1'}).metrics[1].label,'已退货')
assert.equal(totals({...states,Total:4},{action:'0'}).reason,'parcel_state_mismatch')
assert.equal(totals({...states,CancelCount:null},{action:'0'}).reason,'parcel_state_missing')
const interval=windowFor(date),ids=new Set()
const shipping={deliveryTimeStart:start,deliveryTimeEnd:end,page:1,pageSize:10}
const returns={returnTimeStart:start,returnTimeEnd:end,page:1,pageSize:10}
const packages={total:1,list:[{deliveryTime:start,shopId:123456,trackNo:'hidden'}]}
assert.deepEqual(listCheck('parcels.daily',shipping,packages,interval,ids),{total:1,checkedRows:1})
assert.deepEqual([...ids],['123456'])
assert.equal(listCheck('parcels.daily',{...shipping,exceptionSubType:'GOT_PRE_TIMEOUT'},packages,interval,ids),null)
assert.equal(listCheck('parcels.returns',shipping,packages,interval,ids),null)
assert.equal(listCheck('parcels.returns',returns,packages,interval,ids).reason,'unexpected_item_time')
assert.deepEqual(listCheck('parcels.returns',returns,{total:0,list:[]},interval,ids),{total:0,checkedRows:0})
const api={get:async(url,opts)=>({ok:()=>true,dispose:async()=>{},json:async()=>({code:0,data:url.endsWith('TagInfo')?{...states,Total:1,TransitCount:0,SignedCount:0}:packages})})}
assert.equal((await readParcels(api,'parcels.daily',date,ids)).listTotal,1)
assert.equal((await readParcels(api,'parcels.returns',date,ids)).reason,'unexpected_item_time')
console.log('PASS HTTP parcel time, total and owner checks')
