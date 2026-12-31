import assert from 'node:assert/strict'
import {recheck} from '../packages/compass/compass-login.mjs'
import {probe} from '../packages/compass/compass.mjs'

const shop='模拟商店',origin='https://compass.jinritemai.com'
function profile({status=200,path='/shop',name=shop,challenge=false}={}){
  let count=0
  const page={
    goto:async url=>{assert.equal(url,origin+'/shop');return {status:()=>status,ok:()=>status===200}},
    isClosed:()=>false,url:()=>origin+path,frames:()=>challenge?[{url:()=>origin+'/captcha'}]:[],
    getByText:()=>({filter:()=>({count:async()=>0})}),
    locator:selector=>{
      assert.equal(selector,'#compass-shop-header:visible')
      return {hover:async()=>{},count:async()=>1,innerText:async()=>{count++;return name}}
    }
  }
  return {pages:()=>[page],count:()=>count}
}
const ok=profile()
await recheck(ok,shop,async()=>{})
assert.equal(ok.count(),2)
for(const [opts,reason] of [[{path:'/login'},'expired'],[{status:403},'permission_denied'],[{status:429},'rate_limited'],[{name:'别的店'},'mismatch'],[{challenge:true},'verification_required']]){
  await assert.rejects(recheck(profile(opts),shop,async()=>{}),new RegExp(reason))
}
for(const possible of [1,2]){
  let stage=0
  const p=profile({name:'当前店'}).pages()[0]
  p.locator=()=>({count:async()=>1,innerText:async()=>stage===3?shop:'当前店',hover:async()=>{stage=1}})
  p.getByText=(text,options)=>{
    assert.equal(options.exact,true)
    assert.equal(text,stage===1?'切换数据视角':shop)
    return {filter:()=>({count:async()=>stage===1?1:possible,click:async()=>stage++})}
  }
  const check=recheck({pages:()=>[p]},shop,async()=>{})
  if(possible===1){await check;assert.equal(stage,3)}
  else{await assert.rejects(check,/mismatch/);assert.equal(stage,2)}
}
for(const [id,pass] of [['123456',true],['999999',false]]){
  let calls=0
  const result=await probe({shop,shopId:'123456',identityOnly:true,cookies:JSON.stringify([{domain:'.jinritemai.com',expires:-1}])},async()=>({
    get:async url=>{
      calls++
      assert.equal(new URL(url).pathname,'/ecomauth/loginv1/get_account_info')
      return {ok:()=>true,status:()=>200,headers:()=>({'content-type':'application/json'}),json:async()=>({st:0,data:{account_name:shop,account_id:id}})}
    },dispose:async()=>{}
  }))
  assert.equal(result.verified,pass)
  assert.equal(calls,1)
  if(!pass)assert.equal(result.reason,'wrong_shop')
}
console.log('PASS Compass recheck: identity only, no form interaction, rejection, challenge and wrong shop')
