import assert from 'node:assert/strict'
import {runHttp} from '../packages/kuaishou/kuaishou-http.mjs'

const shop='测试快手店', shopId='202612', date='2026-12-28'
const base={transport:'http',action:'get',date,shop,shopId,limit:20,selection:['trade','refunds'],
  httpSession:[{name:'fixture',value:'never-print-this-marker',domain:'.kwaixiaodian.com',path:'/',expires:-1}]}
const identity='/rest/business/analysis/account/info'
const seller='/rest/business/gateway/shop/evaluationV3'
const paths={
  trade:'/rest/business/gateway/trade/shopOverview',
  refunds:'/rest/business/gateway/trade/shopRefundOverview',
  products:'/rest/business/analysis/commodity/list/itemList'
}
const info=JSON.stringify({result:1,data:{userInfo:{user_id:202612}}})
const sellerBody=id=>JSON.stringify({result:1,data:{sellerId:Number(id),username:shop}})
function mock(mode='ok'){
  const calls=[]; let sellers=0, disposed=false
  const respond=(body,status=200)=>({headers:()=>({}),status:()=>status,dispose:async()=>{},text:async()=>typeof body==='string'?body:JSON.stringify(body)})
  const route=async(method,url,opts)=>{
    const u=new URL(url), path=u.pathname
    calls.push(path)
    assert.equal(u.origin,'https://syt.kwaixiaodian.com')
    assert.equal(opts.maxRedirects,0); assert.equal(opts.maxRetries,0); assert.equal(method,'POST')
    if(path===identity)return respond(info)
    if(path===seller){sellers++;return respond(sellerBody(mode==='switch'&&sellers>1?'999999':shopId))}
    if(mode==='limit'&&path===paths.trade)return respond({result:0,msg:'请求频繁，请稍后再试'})
    if(mode==='login'&&path===paths.trade)return respond({result:0,msg:'请重新登录'})
    const cards=[
      {cardKey:'pay_order_amt',label:'成交金额',value:{valueType:'MONEY',unit:'元',value:'123.40'}},
      {cardKey:'pay_order_num',label:'成交订单数',value:{valueType:'AMOUNT',unit:'单',value:7}},
      {cardKey:'success_refund_order_amt',label:'退款金额',value:{valueType:'MONEY_CENT',unit:'分',value:12340}},
      {cardKey:'success_refund_order_num',label:'退款订单数',value:{valueType:'AMOUNT',unit:'单',value:1}}
    ]
    return respond({result:1,data:{currentStartDay:date,currentEndDay:date,itemRange:'all',sellerId:shopId,data:cards}})
  }
  const make=async()=>({post:(...a)=>route('POST',...a),dispose:async()=>{disposed=true}})
  return {calls,make,closed:()=>disposed}
}
for(const mode of ['ok','limit','switch','login']){
  const api=mock(mode)
  const output=runHttp(base,api.make)
  const result=await output
  assert.ok(!JSON.stringify(result).includes('never-print-this-marker'))
  assert.ok(api.closed())
  if(mode==='ok'){
    assert.equal(result.verified,true); assert.equal(result.complete,true)
    assert.deepEqual(result.checks.map(x=>x.matched),[true,true])
    assert.equal(result.endpoints[0].metrics.find(x=>x.code==='pay_order_amt').value,123.4)
    assert.equal(result.endpoints[1].refundBasis,'refund-day')
    assert.deepEqual(api.calls,[identity,seller,paths.trade,paths.refunds,identity,seller])
  }else if(mode==='switch'){
    assert.equal(result.verified,false); assert.equal(result.reason,'wrong_shop')
    assert.deepEqual(result.endpoints.map(x=>x.reason),['identity_after_missing','identity_after_missing'])
    assert.equal(api.calls.filter(x=>x===paths.trade).length,1)
  }else{
    assert.equal(result.verified,false)
    assert.equal(result.reason,mode==='limit'?'rate_limited':'login_required')
    assert.equal(result.endpoints[1].reason,'not_attempted')
    assert.deepEqual(api.calls,[identity,seller,paths.trade])
  }
}
// Product analysis keeps the canonical identity at every page boundary.
{
  const api=mock('products')
  const original=api.make
  const make=async()=>{
    const inner=await original()
    const post=inner.post
    inner.post=async(url,opts)=>{
      if(new URL(url).pathname===paths.products){
        const n=opts.data.pageNum
        return {headers:()=>({}),status:()=>200,dispose:async()=>{},text:async()=>JSON.stringify({data:{total:11,data:Array.from({length:n===1?10:1},(_,i)=>({itemId:20612+n*10+i}))}})}
      }
      return post(url,opts)
    }
    return inner
  }
  const result=await runHttp({...base,selection:['products'],limit:20},make)
  assert.equal(result.complete,true)
  assert.equal(result.endpoints[0].rows.length,11)
  assert.equal(result.endpoints[0].status,'ok')
}
console.log('PASS Kuaishou trade, refunds, product pagination, rejection and identity switch')
