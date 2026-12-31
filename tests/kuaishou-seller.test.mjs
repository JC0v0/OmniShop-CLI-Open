import assert from 'node:assert/strict'
import {runHttp} from '../packages/kuaishou/kuaishou-http.mjs'

const shop='测试快手店',shopId='202612',date='2026-12-28'
const base={transport:'http',action:'get',date,shop,shopId,limit:200,selection:['orders','aftersales','returns','goods'],
  httpSession:[{name:'fixture',value:'never-print-this-marker',domain:'.kwaixiaodian.com',path:'/',expires:-1}]}
const S='https://s.kwaixiaodian.com',Y='https://syt.kwaixiaodian.com'
const paths={
  info:'/rest/business/analysis/account/info',seller:'/rest/business/gateway/shop/evaluationV3',
  refresh:'/zt/gateway/csrf/token/refresh',csref:'/rest/app/tts/cs/ref',
  orders:'/gateway/app/tts/ks/seller/order/query/v3',
  refunds:'/rest/pc/aftersales/schema/refund/list/pagination',
  goods:'/rest/pc/product/manage/kcf/item/manager/queryList',
  view:'/gateway/scm/delivery/query/view',
  packages:'/gateway/pc/scm/fulfil/query/delivery/order/list'
}
const info=JSON.stringify({result:1,data:{userInfo:{user_id:202612}}})
const seller=JSON.stringify({result:1,data:{sellerId:Number(shopId),username:shop}})
function mock(mode='ok'){
  const calls=[];let requests=0,csrfChecks=0,tokens={},sellers=0,disposed=false
  const respond=(body,status=200)=>({headers:()=>({}),status:()=>status,dispose:async()=>{},text:async()=>typeof body==='string'?body:JSON.stringify(body)})
  const post=async(url,opts)=>{
    const u=new URL(url),path=u.pathname;calls.push(u.origin+path);requests++
    assert.equal(opts.maxRedirects,0);assert.equal(opts.maxRetries,0)
    if(path===paths.info){assert.equal(u.origin,Y);return respond(info)}
    if(path===paths.seller){assert.equal(u.origin,Y);sellers++;return respond(seller.replace('202612','202612'))}
    if(path===paths.refresh){assert.equal(u.origin,S);csrfChecks++;tokens.csrf='csrf-'+csrfChecks;return respond({result:1})}
    if(path===paths.csref){assert.equal(u.origin,S);tokens.ctn='ctn-'+csrfChecks;return respond({result:1})}
    assert.equal(u.origin,S);assert.equal(opts.headers['KS-CSRF-Token'],tokens.csrf);assert.equal(opts.headers['ks-s-ctn'],tokens.ctn)
    if(path===paths.orders){
      if(mode==='captcha')return respond({result:400002,error_msg:'操作太快，请稍微休息一下',error_url:'https://captcha.zt.kuaishou.com/fixture-challenge'})
      if(mode==='captcha-text')return respond({result:400002,error_msg:'操作太快，请完成安全验证'})
      if(mode==='rate')return respond({result:400002,error_msg:'操作太快，请稍微休息一下'})
      if(mode==='csrf-once'&&requests===5)return respond({result:7210,error_msg:'csrf token invalid'})
      return respond({result:1,data:{current:1,total:1,pageSize:20,orderList:[{
        oid:'9000000000000001',headerData:{orderInfoList:[{key:'订单创建时间：',value:{content:'2026-12-28 12:00'}}]},
        statusData:{orderStatusList:[{desc:'待发货'}],refundStatusList:[]},
        paymentData:{payInfoList:[{text:'在线支付'},{text:'￥12.34'}]},goods:[]}]}})
    }
    if(path===paths.refunds)return respond({result:1,data:{total:2,resultList:[
      {refundId:11,orderId:21,handlingWayDesc:'仅退款',createTime:Date.parse(date+'T09:00:00+08:00'),refundStatus:60},
      {refundId:12,orderId:22,handlingWayDesc:'退货退款',createTime:Date.parse(date+'T10:00:00+08:00'),refundStatus:50}
    ]}})
    if(path===paths.view)return respond({result:1,data:{quickQuery:[
      {actionType:'deliveryFail',content:'发货失败',count:'0',queryParam:'{"taskStatus":400}'}
    ]}})
    if(path===paths.packages)return respond({result:1,data:{total:1,deliveryList:[
      {deliveryOrderId:'D-1',waybillCode:'SF-1',taskStatus:300}
    ]}})
    if(path===paths.goods){
      if(mode==='goods-pages'){
        const page=opts.data.pagination.curPage
        return respond({result:1,data:{curPage:page,pageSize:20,total:25,dataSource:Array.from({length:page===1?20:5},(_,i)=>({itemId:1000+page*100+i,status:{statusText:'在售'}}))}})
      }
      return respond({result:1,data:{curPage:1,pageSize:20,total:2,dataSource:[
        {itemId:80000000000001,status:{statusKey:1,statusText:'在售'}},
        {itemId:80000000000002,status:{statusKey:1,statusText:'在售'}}
      ]}})
    }
    throw Error('unexpected '+path)
  }
  const api={post,get:async()=>{throw Error('no get')},storageState:async()=>({cookies:[
    {name:'KS-CSRF-Token',value:tokens.csrf||'',domain:'s.kwaixiaodian.com',path:'/'},
    {name:'ks-s-ctn',value:tokens.ctn||'',domain:'.s.kwaixiaodian.com',path:'/'}
  ],origins:[]}),dispose:async()=>{disposed=true}}
  return {api,calls,closed:()=>disposed,count:()=>requests,csrf:()=>csrfChecks}
}
{
  const m=mock('ok'),result=await runHttp(base,async()=>m.api)
  assert.ok(!JSON.stringify(result).includes('never-print-this-marker'));assert.ok(m.closed())
  assert.equal(result.verified,true);assert.equal(result.complete,true)
  const [orders,aftersales,returns,goods]=result.endpoints
  assert.equal(orders.status,'ok');assert.equal(orders.rows[0].orderId,'9000000000000001')
  assert.equal(orders.rows[0].createdAt,'2026-12-28 12:00');assert.equal(orders.rows[0].paymentText,'在线支付 ￥12.34')
  assert.equal(aftersales.total,2);assert.equal(aftersales.rows.length,2)
  assert.equal(returns.metrics[0].value,1);assert.equal(returns.rows[0].refundId,'12')
  assert.equal(goods.total,2);assert.equal(goods.rows[0].itemId,'80000000000001')
  assert.equal(m.calls.filter(p=>p===S+paths.refunds).length,1)
  assert.equal(m.csrf(),1)
}
{
  const m=mock('csrf-once'),result=await runHttp({...base,selection:['orders']},async()=>m.api)
  assert.equal(result.complete,true);assert.equal(m.csrf(),2)
}
for(const mode of ['captcha','captcha-text']){
  const m=mock(mode)
  const result=await runHttp({...base,get profile(){throw Error('query accessed login profile')}},async()=>m.api)
  assert.equal(result.verified,false)
  assert.equal(result.reason,'verification_required')
  assert.equal(result.businessCode,400002)
  assert.deepEqual(result.endpoints.map(x=>x.reason),['verification_required','not_attempted','not_attempted','not_attempted'])
  assert.deepEqual(m.calls,[Y+paths.info,Y+paths.seller,S+paths.refresh,S+paths.csref,S+paths.orders])
  assert.ok(m.closed())
  assert.ok(!JSON.stringify(result).includes('fixture-challenge'))
}
{
  const m=mock('rate'),result=await runHttp(base,async()=>m.api)
  assert.equal(result.verified,false);assert.equal(result.reason,'rate_limited')
  assert.deepEqual(result.endpoints.map(x=>x.reason),['rate_limited','not_attempted','not_attempted','not_attempted'])
  assert.equal(m.calls.filter(p=>p===S+paths.refunds).length,0)
}
{
  const m=mock('goods-pages'),result=await runHttp({...base,selection:['goods'],limit:25},async()=>m.api)
  assert.equal(result.endpoints[0].status,'ok');assert.equal(result.endpoints[0].rows.length,25)
  assert.equal(result.endpoints[0].pages,2)
  assert.equal(m.calls.filter(p=>p===S+paths.goods).length,2)
}
{
  const m=mock('ok'),result=await runHttp({...base,selection:['packages']},async()=>m.api)
  assert.equal(result.complete,true)
  assert.equal(result.endpoints[0].rows[0].deliveryOrderId,'D-1')
  assert.equal(result.endpoints[0].counts[0].label,'发货失败')
  assert.deepEqual(m.calls.filter(p=>p===S+paths.packages).length,1)
}
console.log('PASS Kuaishou orders, aftersales, returns, goods, CSRF retry, captcha stop and rate-limit stop')
