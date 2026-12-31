import {request} from 'playwright-core'
import {setTimeout as delay} from 'node:timers/promises'
import {origin,fail} from './kuaishou-protocol.mjs'
import {probeKuaishouIdentity} from './kuaishou-identity.mjs'
import {openProfile,newPage} from './kuaishou-browser.mjs'
import {loginPage,resumePicker} from './kuaishou-login.mjs'
import {progress} from '../shared/login-progress.mjs'

async function sellerCookies(ctx){
  return (await ctx.cookies()).filter(c=>typeof c.domain==='string'&&c.domain.includes('kwaixiaodian.com')&&(c.expires===-1||c.expires>Date.now()/1000))
}
export async function readIdentity(cookies,job={},make=opts=>request.newContext(opts)){
  if(!cookies.length)fail('login_required')
  const api=await make({storageState:{cookies,origins:[]},ignoreHTTPSErrors:false})
  try{
    let found
    try{found=await probeKuaishouIdentity(api)}
    catch(e){fail(e.message==='identity_unverified'?'shop_identity_unverified':e.message)}
    if(job.shop&&found.username!==job.shop||job.shopId&&found.sellerId!==String(job.shopId))fail('wrong_shop')
    return {name:found.username,id:found.sellerId,userId:found.userId,sellerId:found.sellerId}
  }finally{await api.dispose()}
}
export async function verifySession(page,job,prior=null){
  await page.goto(origin+'/',{waitUntil:'domcontentloaded',timeout:30000}).catch(()=>{})
  await delay(1800)
  await resumePicker(page,job)
  const cookies=await sellerCookies(page.context())
  const who=await readIdentity(cookies,job)
  const before=prior?{name:prior.name,id:prior.id}:{name:who.name,id:who.id}
  const after={name:who.name,id:who.id}
  if(before.name!==after.name||before.id!==after.id||prior&&prior.userId!==who.userId)fail('wrong_shop')
  return {before,after,operator:who.userId,verified:true,complete:true,httpSession:cookies}
}
export async function loginOrCheck(job){
  if(!['check','login'].includes(job.action))fail('invalid_request')
  let prior=null
  if(job.action==='login'){
    progress('opening')
    const first=await openProfile(job)
    try{
      await loginPage(await newPage(first),job)
      progress('identity')
      prior=await readIdentity(await sellerCookies(first.ctx),job)
      job={...job,shop:prior.name,shopId:prior.id,credentials:null}
    }finally{await first.close().catch(()=>{})}
  }
  progress('restore')
  const session=await openProfile(job)
  let page
  try{
    page=await newPage(session)
    // Reopening the persistent profile proves the saved cookies survive a full
    // browser restart. A login is never recorded after the first process only.
    const result=await verifySession(page,{...job,credentials:null},prior)
    // 登录成功后主动探测一次：若平台要求 400002 验证码，就在当前窗口弹出验证码页让人工通过，
    // 这样后续订单查询不必再等调用时才发现被风控。
    if(job.action==='login'){
      progress('confirm')
      try{
        const {ensureVerifiedAfterLogin}=await import('./kuaishou-captcha.mjs')
        result.verification=await ensureVerifiedAfterLogin(page,session.ctx)
      }catch(e){result.verification={checked:false,reason:e?.message||'error'}}
      if (result.verification.reason==='captcha_not_passed'||result.verification.verified===false) {
        fail('verification_required')
      }
    }
    return result
  }finally{
    await page?.close().catch(()=>{})
    await session.close().catch(()=>{})
  }
}
