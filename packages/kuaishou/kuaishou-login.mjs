import {setTimeout as delay} from 'node:timers/promises'
import {loginUrl,home,fail} from './kuaishou-protocol.mjs'
import {openProfile,newPage} from './kuaishou-browser.mjs'
import {progress} from '../shared/login-progress.mjs'

async function inspect(p){
  return p.evaluate(()=>{
    const visible=e=>!!e&&e.getClientRects().length>0&&getComputedStyle(e).visibility!=='hidden'
    const text=s=>[...document.querySelectorAll(s)].filter(visible).map(x=>x.innerText||x.textContent||'').join(' ')
    const alerts=text('[role=dialog],[role=alert],[class*=Toast],[class*=toast],[class*=error],[class*=message],[class*=Message],[class*=alert]')
    const body=document.body?.innerText||''
    const password=!!document.querySelector('input[type=password]')&&[...document.querySelectorAll('input[type=password]')].some(visible)
    const phone=[...document.querySelectorAll('input')].some(e=>visible(e)&&/请输入手机号|请输入账号/.test(e.placeholder||''))
    const challenge=/请完成.*验证|拖动.*滑块|请拖动|图形验证码|滑动验证|安全验证/.test(alerts+' '+body)||
      [...document.querySelectorAll('iframe[src*=captcha],[class*=captcha],[class*=slide-verify],[class*=slider]')].some(visible)
    return {
      password:password||phone,
      challenge,
      invalid:/账号或密码错误|密码错误|账号不存在|账号已被?锁定|登录失败/.test(alerts+' '+body),
      ownerPasswordBlocked:/密码登录存在安全隐患|请使用扫码登录/.test(alerts+' '+body),
      blocked:/操作频繁|请求频繁|稍后再试|操作过于频繁/.test(alerts+' '+body),
      selector:/请选择.{0,8}店铺|选择登录店铺|选择.{0,4}商家/.test(body) ||
        /选择.{0,4}店铺|切换店铺/.test(body)&&[...document.querySelectorAll('[class*=shop-item],[class*=shopItem],[class*=store-item],[role=option]')].some(visible),
      loginText:/密码登录/.test(body),
      loggedIn:!!document.querySelector('.header-popover-info__username,[class*=header-popover-info__username],[class*=shop-name],[class*=shopName],[class*=store-name]')
    }
  }).catch(()=>null)
}
export function pageNameExpression(){
  const visible=e=>!!e&&e.getClientRects().length>0
  const pick=s=>[...document.querySelectorAll(s)].filter(visible).map(x=>(x.innerText||'').trim()).find(x=>x&&x.length<=80)
  return pick('.header-popover-info__username,[class*=header-popover-info__username],[class*=shop-name],[class*=shopName],[class*=seller-name],[class*=store-name]')??null
}
async function fillOnce(p,credentials){
  if(!credentials?.user||!credentials?.password)return false
  const checkOrigin=()=>{
    if(new URL(p.url()).origin!==new URL(loginUrl).origin)fail('form')
  }
  checkOrigin()
  const phone=p.locator('input[placeholder*="手机号"],input[placeholder*="账号"],input[type=text]:visible').filter({visible:true}).first()
  const pass=p.locator('input[type=password]:visible').first()
  if(!await phone.isVisible()||!await pass.isVisible())fail('form')
  await phone.fill('')
  checkOrigin()
  await phone.fill(String(credentials.user))
  await pass.fill('')
  checkOrigin()
  await pass.fill(String(credentials.password))
  const agreement=p.locator('label,[class*=agreement],[class*=policy]').filter({hasText:/用户协议|隐私政策|隐私条款/})
    .locator('input[type=checkbox],[role=checkbox]').filter({visible:true})
  if(await agreement.count()===1){
    const checked=await agreement.evaluate(e=>e.checked===true||e.getAttribute('aria-checked')==='true')
    if(!checked)await agreement.click({timeout:3000}).catch(()=>{})
  }
  return true
}
export async function loginPage(p,job){
  await p.goto(loginUrl,{waitUntil:'domcontentloaded',timeout:30000})
  const end=Date.now()+Number(job.timeout??600)*1000
  let submitted=false,selected=false,loginAttemptAt=0,employeeTried=false,qrMode=false,roleChosen=false
  await delay(1200)
  while(Date.now()<end){
    if(p.isClosed())fail('window_interrupted')
    const url=new URL(p.url())
    const state=await inspect(p)
    if(!state){await delay(500);continue}
    if(!trusted(url.href)){await delay(500);continue}
    const onLogin=url.origin===new URL(loginUrl).origin||url.pathname.startsWith('/login')
    const step=state.challenge?'manual_challenge':state.selector?(job.shopId?'reuse':'select_shop'):!onLogin&&!state.password?'logged_in':submitted?'submitted':'manual_login'
    progress(step)
    if(state.blocked)fail('rate_limited')
    if(state.challenge){await delay(700);continue}
    if(state.selector){
      if(job.shopId && job.shop)selected=await restoreChoice(p,job.shop,selected)
      await delay(600);continue
    }
    if(onLogin&&job.credentials?.user&&!roleChosen&&!qrMode){
      const employee=p.getByText(/^我是员工$/,{exact:true}).filter({visible:true})
      if(await employee.count()===1){
        await employee.click({timeout:4000}).catch(()=>{})
        employeeTried=true;roleChosen=true
        await delay(450);continue
      }
      const passwordInput=p.locator('input[type=password]:visible')
      if(await passwordInput.count()>0)roleChosen=true
    }
    if(state.ownerPasswordBlocked&&job.credentials?.user&&!employeeTried){
      if(job.credentials?.user){
        // Owner password sign-in is blocked by the platform. Employee
        // password sign-in is still supported, so try that once before
        // falling back to the platform-mandated QR scan.
        const employee=p.getByText('我是员工',{exact:true}).filter({visible:true})
        if(await employee.count()===1){await employee.click({timeout:4000}).catch(()=>{});await delay(350)}
        const tab=p.getByText('密码登录',{exact:true}).filter({visible:true})
        if(await tab.count()===1){await tab.click({timeout:4000}).catch(()=>{});await delay(350)}
        employeeTried=true;submitted=false;loginAttemptAt=0
      }
      await delay(700);continue
    }
    if(state.invalid&&!qrMode){
      if(employeeTried){
        const owner=p.getByText(/^我是店主$/,{exact:true}).filter({visible:true})
        if(await owner.count()===1){await owner.click({timeout:4000}).catch(()=>{});await delay(350)}
        const qr=p.getByText('扫码登录',{exact:true}).filter({visible:true})
        if(await qr.count()===1)await qr.click({timeout:4000}).catch(()=>{})
        qrMode=true;submitted=true;await delay(500);continue
      }
      fail('invalid_credentials')
    }

    if(!onLogin&&!state.password){
      // The business home is opened only to prove session identity, never to
      // collect orders, products or reports.
      try{await p.goto(home,{waitUntil:'domcontentloaded',timeout:30000})}catch{}
      await delay(1800)
      const name=await p.evaluate(pageNameExpression).catch(()=>null)
      return {loggedIn:true,pageName:name||null}
    }
    if(!qrMode&&onLogin&&job.credentials?.user&&!submitted&&Date.now()-loginAttemptAt>1500){
      if(!state.password&&state.loginText){
        const tab=p.getByText(/^(?:账号密码登录|密码登录)$/,{exact:true}).filter({visible:true})
        if(await tab.count()===1){await tab.click({timeout:4000}).catch(()=>{});await delay(350)}
      }
      const filled=await fillOnce(p,job.credentials).catch(e=>{if(p.isClosed())fail('window_interrupted');throw e})
      if(filled){
        if(new URL(p.url()).origin!==new URL(loginUrl).origin)fail('form')
        const button=p.getByRole('button',{name:/快手APP账号授权登录|授权登录|登\s*录/}).filter({visible:true}).first()
        if(!await button.isVisible()||!await button.isEnabled())fail('form')
        loginAttemptAt=Date.now()
        await button.click({timeout:5000})
        submitted=true
      }
    }
    await delay(500)
  }
  fail('login_timeout')
}
export async function restoreChoice(p,name,selected=false){
  if(!name||!trusted(p.url()))fail('shop_identity_unverified')
  if(!selected){
    let choices=p.getByText(name,{exact:true}).filter({visible:true})
    if(await choices.count()===0)
      choices=p.getByRole('button',{name,exact:true}).filter({visible:true})
    const count=await choices.count()
    if(count>1)fail('shop_selector_required')
    if(count===0)return false
    await choices.click({timeout:4000})
    return true
  }
  const confirm=p.getByRole('button',{name:/^(?:确定|确认|进入店铺|下一步|登录)$/}).filter({visible:true})
  if(await confirm.count()===1)await confirm.click({timeout:4000})
  else {
    const text=p.getByText(/^(?:确定|确认|进入店铺|下一步)$/,{exact:true}).filter({visible:true})
    if(await text.count()===1)await text.click({timeout:4000})
  }
  return true
}

// A restored browser may show its picker again after the first window closes.
export async function resumePicker(page,job){
  let selected=false
  for(let i=0;i<12;i++){
    if(page.isClosed())fail('window_interrupted')
    if(!trusted(page.url()))fail('login_required')
    const state=await inspect(page)
    if(!state){await delay(300);continue}
    if(!state.selector||state.challenge)return
    if(!job.shop||!job.shopId)fail('shop_identity_unverified')
    progress('reuse')
    selected=await restoreChoice(page,job.shop,selected)
    await delay(500)
  }
  fail('shop_selector_required')
}

// Compatibility helpers for the synthetic sign-in tests.
// They only fill the official password form, select an exact shop name and
// wait for a human challenge; they never read business data.
export function trusted(url){
  try{
    const u=new URL(url)
    return u.protocol==='https:'&&!u.username&&!u.password&&
      (u.hostname==='kwaixiaodian.com'||u.hostname.endsWith('.kwaixiaodian.com'))
  }catch{return false}
}
export function decide(form={},progress={}){
  if(form.denied)return 'denied'
  if(form.challenge)return 'wait'
  if(form.picker){
    if(form.matches===0)return 'wait'
    if(form.matches>1)return 'ambiguous'
    return progress.select?'wait':'select'
  }
  if(form.users===1&&form.passwords===1&&form.buttons===1&&!progress.submit)return 'submit'
  return 'wait'
}
const sleep=ms=>new Promise(r=>setTimeout(r,ms))
export async function login(page,data={},timeout=8){
  const end=Date.now()+Math.max(1,Number(timeout)||8)*1000
  let submitted=false,selected=false,confirmedUrl=null,tabs=0,roleChosen=false
  while(Date.now()<end){
    if(page.isClosed())return 'interrupted'
    if(!trusted(page.url()))return 'origin'
    const frames=page.frames()
    if(frames.length!==1)return 'multiple_frames'
    let text=''
    try{text=(await page.locator('form:has(input)').allInnerTexts()).join(' ')}catch{}
    if(!text){try{text=(await page.locator('body').allInnerTexts()).join(' ')}catch{}}
    if(/账号或密码错误|密码错误|账号不存在|账号已.*锁定/.test(text))return 'denied'
    const captchaFrames=await page.locator('iframe[src*=captcha]').count().catch(()=>0)
    const challenge=/请完成.*安全验证|拖动.*滑块|图形验证码|安全验证|滑动验证/.test(text)||captchaFrames>0
    if(challenge){confirmedUrl=null;await sleep(120);continue}
    if(!roleChosen){
      const employee=page.getByText(/^我是员工$/,{exact:true}).filter({visible:true})
      if(await employee.count()===1){
        await employee.click({timeout:4000}).catch(()=>{})
        roleChosen=true;await sleep(150);continue
      }
      if(await page.locator('input[type=password]').filter({visible:true}).count()>0)roleChosen=true
    }
    const picker=/请选择(?:登录)?店铺|选择要登录的店铺|选择登录店铺/.test(text)
    if(picker){
      if(!data.shop)return 'shop_picker'
      const choices=page.getByText(String(data.shop),{exact:true}).filter({visible:true})
      const matches=await choices.count()
      const action=decide({picker:true,matches},{select:selected})
      if(action==='ambiguous')return 'ambiguous'
      if(action==='select'){
        await choices.click({timeout:4000})
        selected=true;confirmedUrl=null;await sleep(150);continue
      }
      if(selected){
        const confirm=page.getByText(/^(?:确定|确认|进入店铺|下一步)$/,{exact:true}).filter({visible:true})
        if(await confirm.count()===1){await confirm.click({timeout:4000});selected=false;confirmedUrl=null;await sleep(180);continue}
      }
      await sleep(120);continue
    }
    const fresh=await page.getByText(/^(?:账号密码登录|密码登录|登\s*录)$/,{exact:true}).filter({visible:true}).count().catch(()=>0)
    if(!submitted&&tabs<3&&fresh>=1){
      const tab=page.getByText(/账号密码登录|密码登录/,{exact:true}).filter({visible:true})
      if(await tab.count()===1){
        await tab.click({timeout:4000}).catch(()=>{})
        tabs++;await sleep(120);continue
      }
    }
    const userLocator=page.locator('input[type=text],input:not([type])').filter({visible:true})
    const passLocator=page.locator('input[type=password]').filter({visible:true})
    const users=await userLocator.count(),passwords=await passLocator.count()
    const buttonLocator=page.getByText(/快手APP账号授权登录|授权登录|登录/,{exact:true}).filter({visible:true})
    const buttons=await buttonLocator.count()
    if(users===0&&passwords===0){
      const header=await page.locator('header').and(page.locator('header')).count().catch(()=>0)
      if(header>0){
        const url=new URL(page.url())
        const key=url.origin+url.pathname
        if(confirmedUrl===key){
          if(!/login/i.test(url.pathname))return 'shop_selected'
        }else confirmedUrl=key
        await sleep(120);continue
      }
      confirmedUrl=null
    }
    if(!submitted){
      const action=decide({users,passwords,buttons},{submit:submitted})
      if(action==='submit'){
        if(data.user){await userLocator.fill(String(data.user));await sleep(40)}
        if(data.password){await passLocator.fill(String(data.password));data.password='';await sleep(40)}
        await buttonLocator.click({timeout:5000})
        submitted=true;tabs=0;await sleep(180);continue
      }
    }
    await sleep(120)
  }
  return 'timeout'
}
