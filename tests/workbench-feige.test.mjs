import test from 'node:test'
import assert from 'node:assert/strict'
import {run} from '../packages/douyin/workbench.mjs'

const shop='测试店',id='123456'
const cookies=JSON.stringify([{domain:'.jinritemai.com',expires:-1}])
const response=(data,status=200)=>({
  ok:()=>status===200,status:()=>status,headers:()=>({'content-type':'application/json'}),
  json:async()=>({code:0,st:0,data}),dispose:async()=>{}
})
function query(date,selection,api){
  return run({shop,date,selection,cookies},async()=>({...api,dispose:async()=>{}}))
}
const current=async url=>{
  assert.equal(url,'https://pigeon.jinritemai.com/backstage/currentuser')
  return response({ShopId:id,ShopName:shop})
}

test('merchant qualification uses all three parameters before and after the query',async()=>{
  const calls=[]
  const result=await query('2026-12-28',['orders.daily'],{get:async(url,opts)=>{
    if(url==='https://fxg.jinritemai.com/center/qualification/shop/info'){
      calls.push('identity')
      assert.deepEqual(opts.params,{appid:'1',_bid:'1',version:'1'})
      assert.equal(opts.maxRedirects,0)
      return response({shop_name:shop,shop_id:id})
    }
    calls.push('orders')
    return {...response([{create_time:1798387200}]),json:async()=>({st:0,data:[{create_time:1798387200}],total:1})}
  }})
  assert.deepEqual(calls,['identity','orders','identity'])
  assert.equal(result.identitySource,'qualification')
  assert.equal(result.complete,true)
})

test('name-only identity must agree with currentuser before and after any query',async()=>{
  const calls=[]
  const api=async()=>({get:async url=>{
    calls.push(url)
    if(url.endsWith('/shop/info'))return response({shop_name:shop})
    if(url.endsWith('/currentuser'))return current(url)
    return {...response([]),json:async()=>({st:0,data:[],total:0})}
  },dispose:async()=>{}})
  const job={shop,date:'2026-12-28',cookies,selection:['orders.daily']}
  const result=await run(job,api)
  assert.equal(result.before.id,id)
  assert.equal(result.identitySource,'qualification+feige_currentuser')
  assert.equal(calls.length,5)
  await assert.rejects(run({...job,shopId:'999999'},api),/identity_changed/)
  assert.equal(calls.length,7)
})
test('merchant identity failure stops before any business requests',async()=>{
  for(const [reply,error] of [[response({},401),/login_required/],[response({},403),/permission_denied/],[response({},429),/rate_limited/],[response({},503),/network_error/],[response({shop_name:'其他店'}),/wrong_shop/]]){
    let calls=0
    await assert.rejects(query('2026-12-28',['orders.daily'],{get:async()=>{calls++;return reply}}),error)
    assert.equal(calls,1)
  }
})

for(const [date,month] of [['2026-12-31','202701'],['2024-02-29','202403'],['2026-12-28','202612']]){
  test(`exam uses Beijing month ${month} for yesterday ${date}`,async()=>{
    const result=await query(date,['feige.exam'],{get:current,post:async(url,{data})=>{
      assert.equal(url,'https://pigeon.jinritemai.com/backstage/getServiceExamList')
      assert.deepEqual(data,{page:1,pageSize:20,date:month,serviceGroup:['-1'],problemType:[]})
      return response({count:{total:1,waiting:1,expire:0,passed:0}})
    }})
    const ep=result.sections[0].endpoints[0]
    assert.equal(ep.period,'month_current')
    assert.equal(ep.month,month)
    assert.equal(ep.status,'ok')
  })
}

test('tickets use all statuses, no creator filter, 30 inclusive Beijing days in seconds',async()=>{
  const start=Date.parse('2026-12-03T00:00:00+08:00')/1000
  const end=Date.parse('2027-01-01T23:59:59+08:00')/1000
  const result=await query('2026-12-31',['feige.tickets'],{get:current,post:async(url,{data})=>{
    assert.equal(url,'https://pigeon.jinritemai.com/backstage/task_order/list')
    assert.deepEqual(data,{pageSize:10,queryForMixTaskOrder:true,createTimeStart:start,createTimeEnd:end})
    return response({taskOrderStatusConfigs:[{taskOrderStatusDesc:'全部',count:0}]})
  }})
  const ep=result.sections[0].endpoints[0]
  assert.deepEqual([ep.start,ep.end,ep.metrics[0].value],[start,end,0])
  assert.equal(ep.transport,'http')
})

test('Feige stops on rate limit and discards results after an identity change',async()=>{
  let posts=0
  await assert.rejects(query('2026-12-31',['feige.exam','feige.tickets'],{
    get:current,post:async()=>{posts++;return response({},429)}
  }),/rate_limited/)
  assert.equal(posts,1)
  let checks=0
  await assert.rejects(query('2026-12-31',['feige.exam'],{
    get:async()=>response({ShopId:checks++?'654321':id,ShopName:shop}),post:async()=>response({total:0})
  }),/identity_changed/)
})
