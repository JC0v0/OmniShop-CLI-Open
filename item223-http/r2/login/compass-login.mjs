// Merchant role on the official Compass site. No store switching outside the target.
import { chromium } from 'playwright-core'
import { gzipSync } from 'node:zlib'
import { appendFileSync,writeFileSync } from 'node:fs'
import { setTimeout as sleep } from 'node:timers/promises'
const site='https://compass.jinritemai.com'
const log='../build-tmp/compass-login.log'
const stages=new Set()
const note=step=>{if(!import.meta.url.endsWith('/compass-login.mjs')&&!stages.has(step)){stages.add(step);appendFileSync(log,new Date().toISOString()+' '+step+'\n')}}
const fail=msg=>{throw new Error(msg)}
async function signIn(ctx,req){
  const p=ctx.pages()[0]??await ctx.newPage()
  await p.goto(site+'/login',{waitUntil:'domcontentloaded',timeout:30000})
  await p.getByText('商家',{exact:true}).first().click({timeout:15000})
  await p.locator('.login-switcher--qr').click({timeout:15000})
  if(!req.user.includes('@') || !req.password)fail('invalid')
  await p.getByText('邮箱登录',{exact:true}).first().click({timeout:12000})
  await p.locator('input[name="password"]:visible').waitFor({timeout:10000})
  const ok=await p.evaluate(({user,password,site})=>{
    if(location.origin!==site||location.pathname!=='/login'||window.top!==window)return false
    const single=sel=>{
      const all=[...document.querySelectorAll(sel)].filter(x=>x.getClientRects().length&&!x.disabled)
      return all.length===1?all[0]:null
    }
    const email=single('input[name=email]'),pwd=single('input[type=password][name=password]')
    const box=single('[class*="checkGroup"] input[type=checkbox]')
    if(!email||!pwd||!box||!document.body.innerText.includes('抖音电商罗盘用户服务协议')||!document.body.innerText.includes('抖音电商罗盘平台信息保护声明'))return false
    for(const [el,value] of [[email,user],[pwd,password]]){
      el.focus()
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,value)
      el.dispatchEvent(new Event('input',{bubbles:true}))
      el.dispatchEvent(new Event('change',{bubbles:true}))
      el.blur()
    }
    if(!box.checked)box.click()
    return email.value===user&&pwd.value===password&&box.checked
  },{user:req.user,password:req.password,site})
  req.user=req.password=''
  if(!ok)fail('form')
  note('merchant form ready')
  await p.locator('button.account-center-action-button:visible').filter({hasText:/^登录$/}).click({timeout:10000})
  note('submitted')
}
async function check(ctx,expected){
  const deadline=Date.now()+540000
  let since=0, picked=false,menu=false,view=false
  while(Date.now()<deadline){
    if(!ctx.pages().length)fail('closed')
    let seen=false
    for(const p of ctx.pages()){
      const url=new URL(p.url())
      if(url.origin!==site)continue
      if(p.frames().some(f=>/captcha|verifycenter/i.test(f.url())))note('verification required')
      const header=p.locator('#compass-shop-header:visible').first()
      const label=await header.isVisible()?await header.innerText({timeout:1500}).catch(()=>''):''
      const current=label.trim().split('\n').at(-1)?.trim()
      if(current && /^\/shop(\/|$)/.test(url.pathname)){
        if(current===expected){
          seen=true
          note('target header')
          since||=Date.now()
          if(Date.now()-since>=5000)return p
          continue
        }
        note('different shop view')
        if(!menu && !picked){await header.hover({timeout:1800}).catch(()=>{});menu=true}
        const change=p.getByText('切换数据视角',{exact:true}).filter({visible:true})
        if(!view && !picked && await change.count()===1){
          await change.click({timeout:3000});view=true;note('view chooser')
        }
      }
      const selector=await p.evaluate(()=>/请选择.{0,12}店铺|选择店铺|切换数据视角|选择数据视角|选择登录店铺/.test(document.body?.innerText||'')).catch(()=>false)
      if(!picked && (view||selector)){
        note('shop chooser')
        const target=p.getByText(expected,{exact:true}).filter({visible:true})
        if(await target.count()===1){
          await target.click({timeout:4000});picked=true;note('selected exact shop')
        }
      }
    }
    if(!seen)since=0
    await sleep(500)
  }
  fail('timeout')
}
// Explicit recheck of the existing profile. No sign-in form, consent, or reports.
export async function recheck(ctx, expected, pause=sleep){
  const page=ctx.pages()[0]??await ctx.newPage()
  const res=await page.goto(site+'/shop',{waitUntil:'domcontentloaded',timeout:30000})
  if(res?.status()===429)fail('rate_limited')
  if(res?.status()===403)fail('permission_denied')
  if(res?.status()===401)fail('expired')
  if(!res?.ok())fail('network')
  let hits=0, other=0, menu=false, chooser=false, selected=false
  for(let i=0;i<60;i++){
    if(page.isClosed())fail('closed')
    const url=new URL(page.url())
    if(url.origin!==site||/^\/login(?:\/|$)/.test(url.pathname))fail('expired')
    if(page.frames().some(f=>/captcha|verifycenter/i.test(f.url())))fail('verification_required')
    const header=page.locator('#compass-shop-header:visible')
    if(await header.count()===1 && /^\/shop(?:\/|$)/.test(url.pathname)){
      const name=(await header.innerText({timeout:1500})).trim().split('\n').at(-1)?.trim()
      if(name===expected){
        if(++hits===2){note('restored shop identity');return}
        other=0
      }else{
        hits=0
        if(name && ++other>=3){
          if(!menu){
            await header.hover({timeout:1800})
            menu=true
            note('check shop menu')
          }
          if(!chooser){
            const change=page.getByText('切换数据视角',{exact:true}).filter({visible:true})
            if(await change.count()===1){
              await change.click({timeout:3000})
              chooser=true
              note('check view chooser')
            }else if(other>=12)fail('mismatch')
          }
        }
      }
    }else hits=0
    if(chooser&&!selected){
      const target=page.getByText(expected,{exact:true}).filter({visible:true})
      const matches=await target.count()
      if(matches>1)fail('mismatch')
      if(matches===1){
        await target.click({timeout:4000})
        selected=true
        hits=0
        note('check selected exact shop')
      }
    }
    await pause(500)
  }
  fail(menu?'mismatch':'identity')
}
async function main(){
  process.stdin.setEncoding('utf8')
  let line=''
  for await (const chunk of process.stdin)line+=chunk
  const req=JSON.parse(line)
  line=''
  const ctx=await chromium.launchPersistentContext(req.profile,{channel:'chromium',headless:false,chromiumSandbox:true,locale:'zh-CN',acceptDownloads:false})
  try{
    if(req.recheck===true){
      note('rechecking existing profile')
      await recheck(ctx,req.shop)
    }else{
      await signIn(ctx,req)
      await check(ctx,req.shop)
    }
    const cookies=(await ctx.cookies()).filter(c=>['.jinritemai.com','compass.jinritemai.com','.compass.jinritemai.com'].includes(c.domain))
    if(!cookies.length)fail('expired')
    const state='v2.'+gzipSync(JSON.stringify({cookies,origins:[]})).toString('base64')
    return {session:{shop:req.shop,account:'',cookies:state,verified_at:0}}
  }finally{await ctx.close().catch(()=>{})}
}
if(!import.meta.url.endsWith('/compass-login.mjs')&&!process.argv[1]&&!process.stdin.isTTY&&!process.stdout.isTTY){
  writeFileSync(log,'')
  const timer=setTimeout(()=>process.exit(1),600000)
  let result
  try{result=await main()}catch(e){result={error:['closed','expired','invalid','timeout','form','mismatch','identity','verification_required','rate_limited','permission_denied'].includes(e.message)?e.message:'network'}}
  clearTimeout(timer)
  note(result.error||'complete')
  process.stdout.write(JSON.stringify(result))
}
