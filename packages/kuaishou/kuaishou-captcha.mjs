// 仅在用户登录或重新登录时使用当前登录窗口完成验证。
import {request} from 'playwright-core'
import {appendFileSync} from 'node:fs'
import {progress} from '../shared/login-progress.mjs'

export function captchaUrl(body){
  const u=typeof body?.error_url==='string'?body.error_url:''
  try{
    const x=new URL(u)
    if(x.protocol==='https:'&&/(^|\.)(kuaishou\.com|kwaixiaodian\.com)$/.test(x.hostname))return x.href
  }catch{}
  return null
}

const delay=ms=>new Promise(r=>setTimeout(r,ms))

// 登录成功后立刻做一次轻量业务请求探测：若平台要求 400002 验证码，直接在当前登录窗口
// 打开验证码页让人工完成，并带上验证 token 重试，避免等到查询订单列表时才被拦。
export async function ensureVerifiedAfterLogin(page,ctx,timeoutMs=Number(process.env.KS_CAPTCHA_TIMEOUT)||180000){
  const UA='Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'
  const sellerOrigin='https://s.kwaixiaodian.com'
  const log=process.env.KS_CAPTCHA_LOG
  const note=o=>{if(log)try{appendFileSync(log,JSON.stringify(o)+'\n')}catch{}}
  const cookies=(await ctx.cookies()).filter(c=>typeof c.domain==='string'&&c.domain.includes('kwaixiaodian.com')&&(c.expires===-1||c.expires>Date.now()/1000))
  if(!cookies.length)return {checked:false,reason:'no_cookies'}
  const api=await request.newContext({storageState:{cookies,origins:[]},ignoreHTTPSErrors:false})
  try{
    let csrf=cookies.find(c=>c.name==='KS-CSRF-Token')?.value||''
    let ctn=cookies.find(c=>c.name==='ks-s-ctn')?.value||''
    const headers=()=>({accept:'application/json, text/plain, */*','accept-language':'zh-CN,zh;q=0.9',origin:sellerOrigin,referer:sellerOrigin+'/zone/order/list','user-agent':UA,'content-type':'application/json','KS-CSRF-Token':csrf,...(ctn?{'ks-s-ctn':ctn}:{})})
    const readState=async()=>{
      const cs=(await api.storageState()).cookies
      csrf=cs.find(c=>c.name==='KS-CSRF-Token')?.value??''
      ctn=cs.find(c=>c.name==='ks-s-ctn')?.value??''
    }
    const refresh=async()=>{
      const h={origin:sellerOrigin,referer:sellerOrigin+'/', 'user-agent':UA,'content-type':'application/json'}
      await api.post(sellerOrigin+'/zt/gateway/csrf/token/refresh',{timeout:15000,maxRedirects:0,maxRetries:0,headers:h,data:{}}).then(r=>r.dispose()).catch(()=>{})
      await api.post(sellerOrigin+'/rest/app/tts/ks/cs/ref',{timeout:15000,maxRedirects:0,maxRetries:0,headers:h,data:{}}).then(r=>r.dispose()).catch(()=>{})
      await readState()
    }
    if(!csrf)await refresh()
    const bj=new Date(Date.now()+8*3600000-86400000).toISOString().slice(0,10)
    const start=Date.parse(bj+'T00:00:00+08:00'),end=start+86400000-1
    const orderBody={orderSearchParam:{current:1,pageSize:10,status:0,queryRange:'1',userType:'domestic',timeType:'orderCreateTime',startTime:start,endTime:end,time:[start,end],privacyAuthorizeStatus:'0',valueType:'oid',extendReceipt:'0',timeoutOfDeliveryType:'0',roleType:'0',distributeRoleName:'distributorMixed',activityType:'0'}}
    const orderPath='/gateway/app/tts/ks/seller/order/query/v3'
    const sendOrder=async(query='')=>{
      const r=await api.post(sellerOrigin+orderPath+query,{timeout:15000,maxRedirects:0,maxRetries:0,headers:headers(),data:orderBody})
      const t=await r.text();try{return JSON.parse(t)}catch{return {result:-1,raw:t}}
    }
    let j=await sendOrder()
    if(j.result===7210){await refresh();j=await sendOrder()}
    if(j.result===1){note({how:'after-login',status:'already_trusted'});return {checked:true,already:true}}
    const url=captchaUrl(j)
    if(!url){note({how:'after-login',status:'no_captcha',result:j.result});return {checked:false,reason:'no_captcha',result:j.result}}
    progress('manual_challenge')
    await page.goto(url,{waitUntil:'domcontentloaded',timeout:30000}).catch(()=>{})
    await page.bringToFront().catch(()=>{})
    let passed=false,verifyType=null,verifyToken=null
    page.on('response',async r=>{
      const u=r.url()
      if(!/captcha/i.test(u)||!/verify|check|result|pass/i.test(u))return
      let full=''
      try{full=await r.text()}catch{}
      try{
        const x=JSON.parse(full)
        if(x&&Number(x.result)===1&&typeof x.captchaToken==='string'&&x.captchaToken){verifyToken=x.captchaToken;verifyType=x.unifiedType??x.type??null;passed=true}
      }catch{}
    })
    const deadline=Date.now()+timeoutMs
    while(Date.now()<deadline){
      if(passed){note({how:'after-login',status:'captcha_passed',type:verifyType,tokenLen:verifyToken?.length});await delay(1500);break}
      if(page.isClosed())break
      await delay(600)
    }
    if(!passed){note({how:'after-login',status:'captcha_not_passed'});return {checked:false,reason:'captcha_not_passed'}}
    const query='?ztIdentityVerificationType='+encodeURIComponent(verifyType??'')+'&ztIdentityVerificationCheckToken='+encodeURIComponent(verifyToken)
    j=await sendOrder(query)
    const ok=j.result===1
    note({how:'after-login',status:ok?'verified':'retry_failed',result:j.result})
    return {checked:ok,verified:ok,result:j.result}
  }catch(e){note({how:'after-login',status:'error',message:e.message});return {checked:false,reason:e.message}}
  finally{await api.dispose().catch(()=>{})}
}
