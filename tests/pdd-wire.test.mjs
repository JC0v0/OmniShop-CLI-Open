import {testOnly} from './offline-provider.test-helper.mjs'
// Exercise Playwright's HTTP serialization on loopback. No registered shops or external network.
import assert from 'node:assert/strict'
import {createServer} from 'node:http'
import {once} from 'node:events'
import {request} from 'playwright-core'
const {runHttp}=await import('../packages/pinduoduo/pdd-http.mjs')
const {antiContent}=await import('../packages/pinduoduo/pdd-anti.mjs')
import {probeKuaishouIdentity} from '../packages/kuaishou/kuaishou-identity.mjs'

const date='2026-12-28',start=1798387200,shop='fixture-private',shopId='60000000001'
const job={transport:'http',action:'get',date,shop,shopId,limit:10,
  httpSession:[{name:'test',value:'fixture-private',domain:'mms.pinduoduo.com',path:'/',expires:-1}]}
const calls=[]
let rejectAt,trend=0.245
const server=createServer(async(req,res)=>{
  let text=''
  for await(const chunk of req)text+=chunk
  const path=req.url.split('/').at(-1)
  const args=text?JSON.parse(text):{}
  calls.push({path,route:req.url,args,method:req.method,content:req.headers['content-type'],headers:req.headers})
  if(req.url.startsWith('/rest/business/')){
    res.setHeader('Content-Type','application/json')
    if(path===rejectAt){
      res.writeHead(302,{Location:'/unexpected-redirect'}).end()
    }else{
      res.end(path==='info'
        ? '{"result":200,"data":{"userInfo":{"user_id":90071992547409933}}}'
        : '{"result":1,"data":{"sellerId":42,"username":"测试商家"}}')
    }
    return
  }
  const data={
    querySimpleCredential:{merchantMainSimpleVO:{mallId:shopId,mallName:shop}},
    recentOrderList:{totalItemNum:1,pageItems:[{order_sn:'fixture-private',order_time:start,order_amount:0}]},
    goodsList:{total:1,goods_list:[{id:'fixture-private',quantity:0}]},
    getMessagesUsers:{total:1,convUsers:[{uid:'7000000001',nickname:'fixture-private'}]},
    getMessages:{total:1,contentList:[{from:{role:'user',uid:'7000000001'},type:0,ts:start,content:'fixture-private'}]},
    querySpecifiedDayServiceQuality:{customerServiceTrendVO:{statDate:date,avgRplyTime1d:4,
      in3minRplyUsrRto1d:0.9,cfmOrdrAmt3d:0,inqorUsrCnt1dRatio:-1}},
    queryServiceTrend:{customerServiceTrendVOList:[{statDate:date,inqorUsrCnt1dRatio:trend}]},
    mallServiceOverviewData:{statDate:date,inquiryOrderTransformRate:0}
  }[path]
  res.setHeader('Content-Type','application/json')
  res.end(JSON.stringify(path===rejectAt?{success:false,errorCode:path==='recentOrderList'?40002:54001,
    errorMsg:'请求频繁，请2分钟后再试 fixture-private'}:{success:true,errorCode:1000000,result:data}))
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const local=`http://127.0.0.1:${server.address().port}`
async function make(){
  const api=await request.newContext()
  const route=method=>(url,opts)=>{
    const target=new URL(url)
    assert.equal(target.origin,'https://mms.pinduoduo.com')
    return api[method](local+target.pathname+target.search,opts)
  }
  return {get:route('get'),post:route('post'),dispose:()=>api.dispose()}
}
const run=key=>runHttp(key==='getMessages'?{...job,action:'sessions',page:1,size:1,withMessages:true}:
  {...job,selection:[key]},make)
if(!testOnly){
const a=await antiContent(),b=await antiContent()
assert.match(a,/^0as[A-Za-z0-9_-]{100,}$/)
assert.notEqual(a,b)
}
try{
  for(const [key,path] of [['orders','recentOrderList'],['products','goodsList'],['getMessages','getMessages']]){
    calls.length=0
    const success=await run(key)
    assert.equal(success.complete,true)
    const call=calls.find(c=>c.path===path)
    assert.equal(call.method,'POST')
    assert.match(call.content,/application\/json/)
    if(key==='orders'){
      assert.equal(call.args.groupStartTime,start)
      assert.equal(call.args.groupEndTime,start+86399)
      assert.equal(success.endpoints[0].rows[0].orderAmountYuan,0)
    }else if(key==='products'){
      assert.equal(call.route,'/vodka/v2/mms/query/display/mall/goodsList')
      assert.deepEqual(call.args,{out_goods_sn_gray_flag:true,pre_sale_type:4,page:1,
        shipment_time_type:3,is_onsale:1,sold_out:0,size:10})
      if(testOnly)assert.equal(call.headers['anti-content'],'offline-fixture')
      else assert.match(call.headers['anti-content'],/^0as[A-Za-z0-9_-]{100,}$/)
      if(!testOnly)assert.match(call.headers['user-agent'],/Chrome\/159\.0\.0\.0/)
      assert.equal(call.headers['referer'],'https://mms.pinduoduo.com/goods/goods_list?msfrom=mms_sidenav&activeKeyNew=key_2')
      assert.equal(call.headers['origin'],'https://mms.pinduoduo.com')
      assert.equal(call.headers['sec-fetch-site'],'same-origin')
      assert.equal(success.endpoints[0].rows[0].quantity,0)
    }else{
      assert.equal(call.args.uid,7000000001)
      assert.equal(success.sessions[0].messages[0].text,'fixture-private')
    }
    calls.length=0
    rejectAt=path
    const refused=await run(key).catch(e=>({reason:e.message,failure:e.failure,http:e.http,businessCode:e.businessCode,retryAfterSeconds:e.retryAfterSeconds}))
    assert.equal(refused.reason,'rate_limited')
    assert.equal(refused.failure.endpoint,path)
    assert.equal(refused.http,200)
    assert.equal(refused.businessCode,key==='orders'?40002:54001)
    assert.equal(refused.retryAfterSeconds,120)
    assert.equal(calls.filter(c=>c.path===path).length,1)
    assert.equal(calls.at(-1).path,path)
    rejectAt=undefined
  }
  const valid=await run('service')
  assert.equal(valid.complete,true)
  assert.deepEqual(valid.endpoints[0].conversionSources,{daily:'out_of_range',trend:'valid',selected:'trend'})
  assert.equal(valid.endpoints[0].metrics.find(m=>m.code==='inqorUsrCnt1dRatio').value,24.5)
  trend=null
  const missing=await run('service')
  assert.equal(missing.complete,false)
  assert.deepEqual(missing.endpoints[0].conversionSources,{daily:'out_of_range',trend:'null',selected:null})
  assert.equal(missing.endpoints[0].metrics.find(m=>m.code==='inqorUsrCnt1dRatio').value,null)
  assert.equal(missing.endpoints[0].shopConversion.value,0)
  const identityHttp=await request.newContext()
  const ks={post(url,options){
    const target=new URL(url)
    assert.equal(target.origin,'https://syt.kwaixiaodian.com')
    return identityHttp.post(local+target.pathname,options)
  }}
  try{
    calls.length=0
    assert.deepEqual(await probeKuaishouIdentity(ks),{
      userId:'90071992547409933',sellerId:'42',username:'测试商家'
    })
    assert.deepEqual(calls.map(({method,path,args})=>({method,path,args})),[
      {method:'POST',path:'info',args:{}},
      {method:'POST',path:'evaluationV3',args:{}}
    ])
    calls.length=0
    rejectAt='info'
    await assert.rejects(probeKuaishouIdentity(ks),{message:'login_required'})
    assert.deepEqual(calls.map(c=>c.path),['info'])
  }finally{
    await identityHttp.dispose()
  }
  if(testOnly)console.log('No vendor SDK. Only loopback serialization tested.')
  console.log('PASS loopback HTTP: orders, products, chat, conversion, rejection stops, anti-content header')
}finally{
  server.close()
  server.closeAllConnections()
}
