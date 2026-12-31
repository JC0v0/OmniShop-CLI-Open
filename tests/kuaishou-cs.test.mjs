import assert from 'node:assert/strict'
import {runCs,csViewNames} from '../packages/kuaishou/kuaishou-http.mjs'

const shop='测试快手店', shopId='202612', date='2026-12-28'
const base={transport:'http',action:'cs',date,shop,shopId,view:'core',page:1,pageSize:10,
  httpSession:[{name:'fixture',value:'never-print-this-marker',domain:'.kwaixiaodian.com',path:'/',expires:-1},
    {name:'cs_app_key',value:'never-print-this-marker',domain:'.im.kwaixiaodian.com',path:'/',expires:-1}]}
const info=JSON.stringify({result:1,data:{userInfo:{user_id:202612}}})
const sellerBody=id=>JSON.stringify({result:1,data:{sellerId:Number(id),username:shop}})

function mock(mode='ok'){
  const calls=[]; let sellers=0, disposed=false
  const respond=(body,status=200)=>({headers:()=>({}),status:()=>status,dispose:async()=>{},
    text:async()=>typeof body==='string'?body:JSON.stringify(body)})
  const route=async(method,url,opts)=>{
    const u=new URL(url), origin=u.origin, path=u.pathname
    calls.push(origin+path)
    assert.equal(opts.maxRedirects,0); assert.equal(opts.maxRetries,0)
    if(origin==='https://syt.kwaixiaodian.com'){
      assert.equal(method,'POST')
      if(path==='/rest/business/analysis/account/info')return respond(info)
      if(path==='/rest/business/gateway/shop/evaluationV3'){
        sellers++
        return respond(sellerBody(mode==='switch'&&sellers>1?'999999':shopId))
      }
      assert.fail('unexpected syt path '+path)
    }
    assert.equal(origin,'https://im.kwaixiaodian.com')
    if(mode==='login')return respond({result:109,msg:'鉴权失败，token过期或错误'})
    if(path==='/gateway/business/get/cs/reception/core/data'){
      return respond({result:1,data:[{key:'seller_transfer_platform_session_rate',label:'转平台服务率',
        value:{value:0,valueType:'PERCENT',sourceValue:0},goal:{value:2},goal_diff:{value:0},extraType:'体验分'}]})
    }
    if(path==='/gateway/business/cs/get/data/center/reception/staff/list'){
      return respond({result:1,data:{staffList:[{elementId:140000000000001,elementName:'客服甲'}]}})
    }
    assert.fail('unexpected im path '+path)
  }
  const make=async()=>({get:(...a)=>route('GET',...a),post:(...a)=>route('POST',...a),dispose:async()=>{disposed=true}})
  return {calls,make,closed:()=>disposed}
}

// Every declared view name is stable and non-empty.
assert.deepEqual(csViewNames,['staff','core','core-trend','efficiency','realtime','examine','sale','consult','task'])

// 成功：核心指标卡片，身份前后各核验一次，不使用浏览器。
{
  const api=mock('ok')
  const result=await runCs(base,api.make)
  assert.ok(!JSON.stringify(result).includes('never-print-this-marker'))
  assert.equal(result.verified,true); assert.equal(result.complete,true); assert.equal(result.view,'core')
  assert.equal(result.rows.length,1)
  assert.equal(result.rows[0].code,'seller_transfer_platform_session_rate')
  assert.equal(result.rows[0].value,0)
  assert.equal(result.rows[0].goal,2)
  assert.deepEqual(api.calls,[
    'https://syt.kwaixiaodian.com/rest/business/analysis/account/info',
    'https://syt.kwaixiaodian.com/rest/business/gateway/shop/evaluationV3',
    'https://im.kwaixiaodian.com/gateway/business/get/cs/reception/core/data',
    'https://syt.kwaixiaodian.com/rest/business/analysis/account/info',
    'https://syt.kwaixiaodian.com/rest/business/gateway/shop/evaluationV3'])
  assert.ok(api.closed())
}
// 客服名单视图走 im 网关的 staff list。
{
  const api=mock('ok')
  const result=await runCs({...base,view:'staff'},api.make)
  assert.equal(result.verified,true)
  assert.deepEqual(result.rows,[{staffId:'140000000000001',staffName:'客服甲'}])
  assert.ok(api.calls.includes('https://im.kwaixiaodian.com/gateway/business/cs/get/data/center/reception/staff/list'))
}
// 平台拒绝（result 109）→ login_required，不当作正常数据。
{
  const api=mock('login')
  const result=await runCs(base,api.make)
  assert.equal(result.verified,false); assert.equal(result.complete,false)
  assert.equal(result.reason,'login_required')
  assert.equal(result.rows,undefined)
  assert.ok(api.closed())
}
// 身份在查询后变化 → wrong_shop，整批结果不采用。
{
  const api=mock('switch')
  await assert.rejects(runCs(base,api.make),e=>e.message==='wrong_shop')
  assert.ok(api.closed())
}
// 未知视图在发请求前就被拒绝。
await assert.rejects(runCs({...base,view:'nope'},async()=>{throw Error('no context')}),e=>e.message==='kuaishou_invalid_view')
// 缺少 HTTP 会话 → kuaishou_http_session_required。
await assert.rejects(runCs({...base,httpSession:[]},async()=>{throw Error('no context')}),e=>e.message==='login_required')
console.log('PASS kuaishou customer service views (staff/core), refusal and identity switch')
