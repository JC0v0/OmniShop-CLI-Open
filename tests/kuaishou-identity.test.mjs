import test from 'node:test'
import assert from 'node:assert/strict'
import {probeKuaishouIdentity} from '../packages/kuaishou/kuaishou-identity.mjs'

const account='{"result":1,"data":{"userInfo":{"user_id":90071992547409931234}}}'
const seller='{"result":1,"data":{"sellerId":90071992547409939876,"username":"商家"}}'
const identity={userId:'90071992547409931234',sellerId:'90071992547409939876',username:'商家'}
function context(replies){
  const calls=[]
  return {calls,async post(url,options){
    calls.push({url,options})
    const reply=replies.shift()
    assert.ok(reply)
    return {status:()=>reply.status??200,text:async()=>reply.body,dispose:async()=>{reply.disposed=true}}
  }}
}
test('固定地址、独立 context、大整数和已有身份',async()=>{
  const api=context([{body:account},{body:seller}])
  assert.deepEqual(await probeKuaishouIdentity(api,identity),identity)
  assert.deepEqual(api.calls.map(x=>x.url),[
    'https://syt.kwaixiaodian.com/rest/business/analysis/account/info',
    'https://syt.kwaixiaodian.com/rest/business/gateway/shop/evaluationV3'])
  for(const {options} of api.calls){assert.equal(options.maxRedirects,0);assert.equal(options.maxRetries,0)}
})
test('登录、拒绝和业务失败立即停止且不泄露响应',async()=>{
  for(const [reply,code] of [
    [{status:302,body:'cookie secret'},'login_required'],
    [{status:403,body:'cookie secret'},'permission_denied'],
    [{status:429,body:'cookie secret'},'rate_limited'],
    [{body:'{"result":0,"msg":"请登录 secret"}'},'login_required'],
    [{body:'{"result":109}'},'login_required'],
    [{body:'{"result":2,"msg":"secret"}'},'platform_error']
  ]){
    const api=context([reply])
    await assert.rejects(probeKuaishouIdentity(api),{message:code})
    assert.equal(api.calls.length,1)
    assert.equal(reply.disposed,true)
  }
})
test('身份变化丢弃结果',async()=>{
  const api=context([{body:account},{body:seller}])
  await assert.rejects(probeKuaishouIdentity(api,{...identity,sellerId:'1'}),{message:'identity_changed'})
  const wrongAccount=context([{body:account}])
  await assert.rejects(probeKuaishouIdentity(wrongAccount,{...identity,userId:'1'}),{message:'identity_changed'})
  assert.equal(wrongAccount.calls.length,1)
})
test('缺业务码、错误响应和传输错误只返回固定错误',async()=>{
  await assert.rejects(probeKuaishouIdentity(context([{body:'{"data":{}}'}])),{message:'invalid_response'})
  await assert.rejects(probeKuaishouIdentity({post:async()=>{throw Error('cookie secret')}}),{message:'network_error'})
})
