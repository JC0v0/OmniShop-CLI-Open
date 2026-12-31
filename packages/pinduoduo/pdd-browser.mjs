// Only managed profiles supplied by the Rust registry. Never use the user's default profile.
import {chromium} from 'playwright-core'
import {signal} from './pdd-audit.local.mjs'
import {readFile,stat} from 'node:fs/promises'
import {join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {progress} from '../shared/login-progress.mjs'

import {origin,fail,normalize,parse,identity,platformCode,fatal} from './pdd-protocol.mjs'
export {origin,fail} from './pdd-protocol.mjs'
export const login='/login/'
export const home='/home/'
const routeMatches=(actual,route)=>!route||actual===route||(route===home&&actual==='/home')||
  (Array.isArray(route)&&route.includes(actual))
const exists=path=>stat(path).then(()=>true,e=>e.code==='ENOENT'?false:fail('profile_busy'))
export async function openProfile({profile,registered,channel}){
  // Login and verification use the installed Google Chrome, never Chrome for Testing.
  if(registered&&!['chrome','chromium'].includes(channel))fail('chrome_login_required')
  if(registered){
    if(await exists(join(profile,'.xiaoshu-pdd-interrupted')))fail('window_interrupted')
    const portFile=join(profile,'DevToolsActivePort')
    if(channel==='chrome'&&await exists(portFile)){
      const [port,path]=String(await readFile(portFile,'utf8')).split(/\r?\n/)
      if(!/^\d{4,5}$/.test(port)||+port>65535||+port<1024||!/^\/devtools\/browser\/[a-f0-9-]{36}$/i.test(path))fail('profile_busy')
      let browser
      try{
        browser=await chromium.connectOverCDP('ws://127.0.0.1:'+port+path,{timeout:4500,noDefaults:true})
      }catch(e){
        if(!/ECONNREFUSED/.test(e.message))fail('window_interrupted')
        const prefs=JSON.parse(await readFile(join(profile,'Default','Preferences'),'utf8'))
        // A cleanly closed prior run may leave the registry's port file behind.
        // Only the initial connection may start a window. Never restart a lost window.
        if(!['Normal','Crashed'].includes(prefs.profile?.exit_type))fail('window_interrupted')
      }
      if(browser){
        const ctx=browser.contexts()[0]
        if(!ctx||!ctx.pages().some(p=>p.url().startsWith(origin+'/'))){await browser.close();fail('login_required')}
        return {ctx,attached:true,close:()=>browser.close()}
      }
    }
  }
  const ctx=await chromium.launchPersistentContext(profile,{
    // PDD uses desktop Chrome's normal background networking.
    ignoreDefaultArgs:process.env.XSF_PDD_CHROME_BACKGROUND_NETWORKING==='0'?undefined:['--disable-background-networking'],
    headless:false,channel:'chrome',viewport:null,acceptDownloads:false,chromiumSandbox:true,timeout:27000
  }).catch(()=>fail('browser'))
  signal('stable',{version:ctx.browser()?.version()})
  return {ctx,attached:false,close:()=>ctx.close()}
}
export async function newPage(session){
  const page=session.attached?await session.ctx.newPage():session.ctx.pages().find(p=>p.url()==='about:blank')??await session.ctx.newPage()
  page.setDefaultTimeout(6500)
  await page.route('**/*',route=>{
    const u=new URL(route.request().url())
    if((u.hostname==='pinduoduo.com'||u.hostname.endsWith('.pinduoduo.com'))&&
        /(?:\/send(?:_?msg|_?message)|\/(?:mark_?read|read_?ack|go_?online|go_?offline|accept_?conversation|set_?online)|\/(?:set|update|change)_?(?:cs|service|online|work|agent)_?status)(?:\/|$)/i.test(u.pathname))return route.abort()
    return route.continue()
  })
  await page.bringToFront()
  return page
}

export function pageState(){
  const visible=e=>e.getClientRects().length>0
  const texts=selector=>[...document.querySelectorAll(selector)].filter(visible).map(x=>x.innerText||'')
  const header=texts('header,[role=banner]').flatMap(x=>x.split('\n')).map(s=>s.replace(/[\u200b\ufeff]/g,'').trim())
  const notices=texts('[role=dialog],[role=alert],[class*=Toast],[class*=toast],[class*=errorPage],[class*=noPermission],[class*=MDL_container]').join(' ')
  const path=location.pathname
  const code=location.origin!=='https://mms.pinduoduo.com'?'wrong_page':
    path.startsWith('/login')||/请重新登录|登录已失效/.test(notices)?'login_required':
    /滑块|安全验证|验证码|请完成验证|完成拼图/.test(notices)||[...document.querySelectorAll('iframe[src*=captcha],[class*=sliderCaptcha],.slider-img-bg,input[placeholder*=验证码]')].some(e=>visible(e)&&!e.closest('[class*=set-aftersale-phone_container]'))?'verification_required':
    /操作.{0,4}频繁|请求.{0,4}频繁/.test(notices)?'rate_limited':
    /无权限|权限不足|没有权限/.test(notices)?'permission_denied':
    /请先上线|请先开启接待/.test(notices)?'online_required':null
  const picker=location.origin==='https://mms.pinduoduo.com'&&
    /请选择.{0,8}店铺|选择登录店铺/.test(document.body?.innerText||'')
  return {code,header,path,picker,visible:document.visibilityState==='visible'}
}
export async function watch(page,expected){
  const userPath='/earth/api/mallInfo/querySimpleCredential'
  const pending=new Set(),requests=new WeakMap()
  let owner,block,seq=0,ownerSeq=0,retryAfterSeconds,epoch=0
  const select=r=>{
    const u=new URL(r.url())
    return u.origin===origin&&['xhr','fetch'].includes(r.resourceType())&&u.pathname===userPath?u.pathname:null
  }
  const onRequest=r=>{
    if(r.serviceWorker())return
    if(r.isNavigationRequest()&&r.frame()===page.mainFrame())epoch++
    const path=select(r)
    if(!path||r.redirectedFrom()||r.frame()!==page.mainFrame())return
    requests.set(r,{seq:++seq,path,epoch})
  }
  const onResponse=async r=>{
    const req=r.request(),event=requests.get(req)
    if(!event)return
    const {path}=event
    try{
      const v=parse(await r.text())
      if(event.epoch!==epoch)return
      const code=platformCode(v,r.status())
      if(code==='rate_limited'){
        const hint=r.headers()['retry-after']
        const wait=/^\d+$/.test(hint)?Number(hint):Math.ceil((Date.parse(hint)-Date.now())/1000)
        if(Number.isFinite(wait)&&wait>0)retryAfterSeconds=wait
        const hintText=String(v.error_msg||v.errorMsg||v.message||v.msg||'').match(/(\d+)\s*(秒|分钟|小时)后/)
        if(hintText)retryAfterSeconds=Math.max(retryAfterSeconds??0,Number(hintText[1])*({'秒':1,'分钟':60,'小时':3600})[hintText[2]])
      }
      if(fatal.has(code)){signal('interrupted',{path,http:r.status(),code});fail(code)}
      if(path===userPath){
        if(code)fail('shop_identity_unverified')
        const found=identity(v.result?.merchantMainSimpleVO)
        if(expected.shop&&found.name!==expected.shop||expected.shopId&&found.id!==expected.shopId||owner&&(owner.name!==found.name||owner.id!==found.id))fail('wrong_shop')
        owner=found;ownerSeq=event.seq;signal('verified',{name:owner.name,id:owner.id})
        return
      }
    }catch(e){
      const err=platformCode(null,r.status())
      if(event.epoch!==epoch||block==='wrong_shop')return
      if(fatal.has(e.message))block=e.message
      else if(fatal.has(err))block=err
      else if(path===userPath)block='shop_identity_unverified'
    }
  }
  page.on('request',onRequest)
  page.on('response',res=>{
    const promise=onResponse(res)
    pending.add(promise)
    promise.finally(()=>pending.delete(promise))
  })
  const check=()=>{if(block)throw Object.assign(new Error(block),{retryAfterSeconds});if(page.isClosed())fail('window_interrupted')}
  async function guard(route,ms=0,newerThan=-1){
    const end=Date.now()+ms
    let selected=false
    do{
      check()
      let s=await page.evaluate(pageState).catch(()=>null)
      if(s?.picker&&expected.shop&&expected.shopId&&(!s.code||s.code==='login_required')){
        progress('reuse')
        if(!selected){
          const option=page.getByText(expected.shop,{exact:true}).filter({visible:true})
          const count=await option.count()
          if(count>1)fail('wrong_shop')
          if(count===1){await option.click({timeout:3500});selected=true}
        }
        if(Date.now()>=end)fail('shop_identity_unverified')
        await delay(250)
        continue
      }
      if(s?.code==='verification_required'&&process.env.XSF_PDD_WAIT!=='0'){
        signal('manual_challenge',{route})
        const limit=Date.now()+180000
        while(Date.now()<limit&&!page.isClosed()){
          await delay(800)
          check()
          s=await page.evaluate(pageState).catch(()=>null)
          if(s&&!s.code&&s.visible&&(!owner||s.header.includes(owner.name))){
            await delay(800)
            s=await page.evaluate(pageState).catch(()=>null)
            if(s&&!s.code){signal('modal_gone',{route});break}
          }
          if(s?.code&&s.code!=='verification_required')fail(s.code)
        }
        if(!s||s.code)fail(s?.code||'verification_required')
      }
      if(s?.code){signal('page_stop',{reason:s.code});fail(s.code)}
      if(s&&owner&&ownerSeq>newerThan&&s.header.includes(owner.name)&&routeMatches(s.path,route)){
        if(!s.visible)fail('browser_not_visible')
        check()
        return owner
      }
      if(Date.now()>=end)fail(s&&!routeMatches(s.path,route)?'wrong_page':'shop_identity_unverified')
      await delay(200)
    }while(true)
  }
  async function goto(path){
    check()
    if(owner)await guard()
    const mark=seq
    signal('navigating',{path})
    await page.goto(origin+path,{waitUntil:'domcontentloaded',timeout:28000}).catch(()=>fail(page.isClosed()?'window_interrupted':'network_error'))
    await guard(path,13000,path===home?mark:-1)
    return mark
  }
  return {check,goto,guard,owner:()=>owner,settle:async()=>{await Promise.all([...pending]);check()}}
}
