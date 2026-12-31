import {origin,home,login,openProfile,newPage,watch,fail} from './pdd-browser.mjs'
import {setTimeout as delay} from 'node:timers/promises'
import {progress} from '../shared/login-progress.mjs'

async function inspect(p){
  return p.evaluate(()=>{
    const visible=x=>!!x.getClientRects().length
    const text=s=>[...document.querySelectorAll(s)].filter(visible).map(x=>x.innerText||'').join(' ')
    const alerts=text('[role=dialog],[role=alert],[class*=Toast],[class*=error],[class*=MDL_container]')
    const challenge=/滑块|验证|拼图/.test(alerts)||[...document.querySelectorAll('iframe[src*=captcha],.slider-img-bg,input[placeholder*=验证码]')].some(visible)
    const invalid=/账号或密码错误|密码错误|账号不存在|密码不正确|登录失败次数|账号已锁定/.test(alerts)
    return {challenge,invalid,blocked:/操作频繁|稍后重试|访问频繁/.test(alerts),
      ready:!!document.querySelector('header .user-name-text'),
      selector:/选择店铺|请选择要登录的店铺|选择登录店铺/.test(document.body.innerText)}
  })
}
async function fillOnce(p,account){
  const user=p.locator('input#usernameId:visible')
  const password=p.locator('input#passwordId[type=password]:visible')
  if(!await password.isVisible()){
    const tab=p.locator('[data-tracking-click-viewid="password_log"]:visible')
    if(await tab.count()===1)await tab.click({timeout:4000})
  }
  await user.waitFor({state:'visible'})
  await password.waitFor({state:'visible'})
  if((await inspect(p)).challenge)return false
  const onLogin=()=>{const url=new URL(p.url());if(url.origin!==origin||!url.pathname.startsWith('/login'))fail('form')}
  onLogin()
  await user.fill(account.user)
  onLogin()
  await password.fill(account.password)
  // Only the explicitly authorized agreement next to this sign-in form.
  const agreement=p.locator('label,[class*="agreement"],[class*="policy"]').filter({hasText:/服务协议|隐私政策|用户协议|隐私条款/})
    .locator('input[type="checkbox"],[role="checkbox"],[class*="agreement-check"]').filter({visible:true})
  if(await agreement.count()===1){
    const checked=await agreement.evaluate(e=>e.checked===true||e.getAttribute('aria-checked')==='true'||/(?:^|\s)(?:active|checked)(?:\s|$)/.test(e.className))
    if(!checked)await agreement.click({timeout:3600})
  }
  const button=p.getByRole('button',{name:/^登\s*录$/}).filter({visible:true})
  if(await button.count()!==1||!await button.isEnabled())fail('form')
  onLogin()
  if((await inspect(p)).challenge)return false
  await button.click({timeout:4000})
  return true
}
export async function authenticate(job){
  progress('opening')
  const session=await openProfile(job)
  try{return await loginPage(await newPage(session),job)}
  finally{await session.close().catch(()=>{})}
}
export async function loginPage(p,job){
    const w=await watch(p,job)
    await p.goto(origin+login,{waitUntil:'domcontentloaded',timeout:30000})
    const end=Date.now()+job.timeout*1000
    let submitted=false,selected=false,lastStage=''
    await delay(1800)
    while(Date.now()<end){
      if(p.isClosed())fail('window_interrupted')
      const url=new URL(p.url())
      if(url.origin!==origin){await delay(450);continue}
      const state=await inspect(p).catch(()=>null)
      if(state){
        const step=state.challenge?'manual_challenge':state.selector?(job.shopId?'reuse':'select_shop'):state.ready?'logged_in':'manual_login'
        progress(step)
        if(process.env.XSF_PDD_AUDIT==='1'&&step!==lastStage){(await import('./pdd-audit.local.mjs')).signal(step);lastStage=step}
      }
      if(!state||state.challenge){await delay(550);continue}
      if(state.invalid)fail('invalid_credentials')
      if(state.blocked)fail('rate_limited')
      if(!state.selector&&!url.pathname.startsWith('/login')&&state.ready){
        // Always use the business console's primary identity, never the account input.
        if(url.pathname!==home||!w.owner())await w.goto(home)
        const before=await w.guard(home,12000)
        await w.settle()
        return before
      }
      if(state.selector&&job.shopId&&job.shop&&!selected){
        const choices=p.getByText(job.shop,{exact:true}).filter({visible:true})
        const count=await choices.count()
        if(count>1)fail('wrong_shop')
        if(count===1){
          selected=true
          await choices.click({timeout:3500})
        }
      }else if(!state.selector&&url.pathname.startsWith('/login')&&job.credentials?.user&&!submitted){
        try{submitted=await fillOnce(p,job.credentials)}
        catch(e){
          if(p.isClosed())fail('window_interrupted')
          if((await inspect(p).catch(()=>null))?.challenge){submitted=true;continue}
          if(new URL(p.url()).pathname.startsWith('/login'))fail('form')
          submitted=true
        }
      }
      await delay(500)
    }
    fail('login_timeout')
}
