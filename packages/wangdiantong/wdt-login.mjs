// 旺店通（慧策 ERP）登录：打开可见 Chrome，由本人登录后保存只读会话（企业身份由独立 HTTP 核验）到 stdout JSON。
import {chromium} from 'playwright-core'
import {readFileSync} from 'node:fs'
import {progress} from '../shared/login-progress.mjs'
import {signInStep} from './wdt-signin.mjs'
const job=JSON.parse(readFileSync(0,'utf8')||'{}')
const profile=job.profile
const timeout=Number(job.timeout||600)*1000
async function login(ctx){
  const page=ctx.pages()[0]??await ctx.newPage()
  if(!job.seller||!job.user||!job.password)progress('manual_login')
  await page.goto('https://erp.huice.com/#/app/base/home',{waitUntil:'domcontentloaded',timeout:45000}).catch(()=>{})
  const deadline=Date.now()+timeout
  let ok=false
  while(Date.now()<deadline){
    if(page.isClosed())break
    const step=await signInStep(page,job)
    if(step==='tenant_ambiguous')return {ok:false,reason:step}
    const cookies=await ctx.cookies().catch(()=>[])
    const hasErp=cookies.some(c=>c.domain==='.erp.huice.com'&&c.name==='X-HC-TOKEN')
    if(hasErp&&step==='home'){ ok=true; break }
    await new Promise(r=>setTimeout(r,1500))
  }
  let out={ok:false,reason:page.isClosed()?'window_interrupted':'login_timeout'}
  if(ok){
    progress('identity')
    await page.waitForTimeout(1200)
    const cookies=await ctx.cookies()
    // 优先取 .erp.huice.com 的 X-HC-TOKEN，避免 .login.huice.com 同名值覆盖
    const wanted=cookies.filter(c=>typeof c.domain==='string'&&/(^|\.)huice\.com$/.test(c.domain.replace(/^\./,'')))
    const byName=new Map()
    for(const c of wanted){ const prev=byName.get(c.name); if(!prev||c.domain==='.erp.huice.com')byName.set(c.name,c) }
    const cookie=[...byName.values()].map(c=>c.name+'='+c.value).join('; ')
    out={ok:true,cookie}
  }
  return out
}

progress('opening')
const ctx=await chromium.launchPersistentContext(profile,{channel:'chrome',headless:false,viewport:null,chromiumSandbox:true})
  .catch(()=>null)
let result={ok:false,reason:'browser'}
if(ctx){
  try{result=await login(ctx)}
  catch{result={ok:false,reason:'window_interrupted'}}
  finally{await ctx.close().catch(()=>{})}
}
process.stdout.write(JSON.stringify(result))
