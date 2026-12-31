// Offline browser tests. Every request is fulfilled locally or aborted.
import {chromium} from 'playwright-core'
import assert from 'node:assert/strict'
import {origin,home,login} from '../packages/pinduoduo/pdd-browser.mjs'
import {verifySession} from '../packages/pinduoduo/pdd-session.mjs'
import {loginPage} from '../packages/pinduoduo/pdd-login.mjs'

const shop='演示店',shopId='345678',user='fixture-user',password='fixture-only'
const owner='/earth/api/mallInfo/querySimpleCredential'
const header='<header><div class="user-name-text">'+shop+'</div></header>'
const shell=body=>'<!doctype html><meta charset="utf-8">'+header+'<main>'+body+'</main>'
const homeHTML=shell('<script>fetch("'+owner+'",{method:"GET"})</script>')
const loginHTML='<!doctype html><meta charset="utf-8"><input id="usernameId"><input id="passwordId" type="password">'+
  '<label>用户协议<input type="checkbox"></label><button onclick="submitDemo()">登录</button><script>'+
  'function submitDemo(){if(!document.querySelector("label input").checked||document.querySelector("#usernameId").value!=="fixture-user"||'+
  'document.querySelector("#passwordId").value!=="fixture-only")return;'+
  'document.body.innerHTML=\x27请选择要登录的店铺<button id="demo">演示店</button><button>演示店二</button>\x27;'+
  'document.querySelector("#demo").onclick=()=>location.href="/home/"}</script>'
const b=await chromium.launch({headless:true,channel:'chrome',chromiumSandbox:true})
async function fixture(mode){
  const p=await b.newPage({serviceWorkers:'block'})
  p.setDefaultTimeout(3000)
  const calls=[]
  await p.route('**/*',async route=>{
    const req=route.request(),u=new URL(req.url())
    if(u.origin!==origin)return route.abort()
    const path=u.pathname
    calls.push(path)
    const html=body=>route.fulfill({contentType:'text/html;charset=utf-8',body})
    const json=result=>route.fulfill({json:{success:true,error_code:1000000,result}})
    if(path===login)return html(loginHTML+(mode==='slider'?'<div role="dialog">请向右滑块完成拼图</div>':''))
    if(path===home)return html(homeHTML)
    if(path===owner)return json({merchantMainSimpleVO:{mallName:shop,mallId:mode==='changed'&&calls.filter(x=>x===owner).length>1?'98765':shopId}})
    return route.abort()
  })
  return {p,calls}
}
try{
  for(const mode of ['first','login','slider']){
    const {p,calls}=await fixture(mode)
    const auth=loginPage(p,{credentials:{user,password},...(mode==='first'?{}:{shop,shopId}),timeout:mode==='slider'?3:15})
    if(mode==='slider'){
      await assert.rejects(auth,/login_timeout/)
      assert.equal(await p.locator('#usernameId').inputValue(),'')
      assert.equal(calls.filter(x=>x===owner).length,0)
    }else{
      if(mode==='first'){
        await p.locator('#demo').waitFor({timeout:8000})
        await p.waitForTimeout(850)
        assert.equal(new URL(p.url()).pathname,login)
        assert.equal(calls.filter(x=>x===owner).length,0)
        await p.locator('#demo').click()
      }
      assert.deepEqual(await auth,{id:shopId,name:shop})
    }
    await p.close()
  }
  console.log('PASS offline login, exact shop, consent and no interaction with verification')
  const {p,calls}=await fixture('check')
  await p.context().addCookies([{name:'fixture',value:'test',url:origin}])
  const checked=await verifySession(p,{action:'check',shop,shopId})
  assert.equal(checked.verified,true)
  assert.equal(checked.httpSession.length,1)
  assert.ok(calls.every(path=>[home,owner].includes(path)))
  await p.close()
  console.log('PASS login verification uses only home and identity')
}finally{await b.close()}
