import {progress} from '../shared/login-progress.mjs'

const erp='https://erp.huice.com'
const trusted=url=>[erp,'https://login.huice.com'].includes(new URL(url).origin)

// Only type into one unambiguous login form on an official origin. Do not
// submit terms, SMS codes or challenges on the user's behalf.
async function fill(page,job){
  if(!job.seller||!job.user||!job.password||!trusted(page.url()))return false
  const password=page.locator('input[type=password]:visible')
  if(await password.count()===0){
    const tab=page.getByText(/^(?:账号密码登录|密码登录|账号登录)$/).filter({visible:true})
    if(!job.tabClicked&&await tab.count()===1){
      job.tabClicked=true
      await tab.click({timeout:3000})
    }
    return false
  }
  // 慧策登录页有三个输入框：卖家账号（input[name=merchantId]，占位“卖家账号/主账号”）、
  // 用户账号（占位“账号名/手机号”，没有 name 属性）和用户密码。缺一项都不提交。
  const seller=page.locator('input[name="merchantId"]:visible,input[placeholder*="卖家账号"]:visible,input[placeholder*="主账号"]:visible')
  const account=page.locator('input:is([placeholder*="账号名"],[placeholder*="用户名"],[placeholder*="手机号"],[autocomplete=username],[name=username],[name=account],[name=mobile]):not([name="merchantId"]):not([placeholder*="卖家账号"]):not([placeholder*="主账号"]):not([type=password]):visible')
  if(await seller.count()!==1||await account.count()!==1||await password.count()!==1)return false
  if(!trusted(page.url())||await seller.inputValue()||await account.inputValue()||await password.inputValue())return false
  const origin=new URL(page.url()).origin
  await seller.fill(job.seller)
  if(new URL(page.url()).origin!==origin)return false
  await account.fill(job.user)
  if(new URL(page.url()).origin!==origin)return false
  await password.fill(job.password)
  job.seller=job.user=job.password=''
  const button=page.getByRole('button',{name:/^登\s*录$/}).filter({visible:true})
  // A filled form still needs the user's attention when no button can be clicked.
  if(await button.count()!==1||!await button.isEnabled()||new URL(page.url()).origin!==origin)return false
  await button.click({timeout:3000})
  return true
}

export async function signInStep(page,job){
  if(!trusted(page.url()))return 'wait'
  const state=await page.evaluate(()=>{
    const visible=s=>[...document.querySelectorAll(s)].some(e=>e.getClientRects().length)
    const text=document.body?.innerText||''
    return {
      password:visible('input[type=password]'),
      challenge:visible('iframe[src*=captcha],input[placeholder*=验证码],[class*=sliderCaptcha]'),
      picker:/请(?:先)?选择.{0,8}(?:企业|账套|公司)|选择登录(?:企业|账套|公司)/.test(text)
    }
  }).catch(()=>null)
  if(!state)return 'wait'
  if(state.challenge){progress('manual_challenge');return 'wait'}
  if(state.picker){
    if(!job.tenant||!job.name){progress('select_shop');return 'wait'}
    progress('reuse')
    if(job.selected)return 'wait'
    const option=page.getByText(job.name,{exact:true}).filter({visible:true})
    const count=await option.count()
    if(count>1)return 'tenant_ambiguous'
    if(count===1){
      await option.click({timeout:3500})
      job.selected=true
    }
    return 'wait'
  }
  const url=new URL(page.url())
  if(url.origin===erp&&!url.href.includes('login')&&!state.password)return 'home'
  if(!job.submitted)job.submitted=await fill(page,job).catch(()=>false)
  if(!job.submitted)progress('manual_login')
  return 'wait'
}
