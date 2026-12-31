// 旺店通（慧策 ERP）登录：打开可见 Chrome，由本人登录后保存只读会话（企业身份由独立 HTTP 核验）到 stdout JSON。
import {chromium} from 'playwright-core'
import {readFileSync} from 'node:fs'
const raw=readFileSync(0,'utf8')
const job=JSON.parse(raw||'{}')
const profile=job.profile
const timeout=Number(job.timeout||600)*1000
const ctx=await chromium.launchPersistentContext(profile,{channel:'chrome',headless:false,viewport:null,chromiumSandbox:true})
const page=ctx.pages()[0]??await ctx.newPage()
await page.goto('https://erp.huice.com/#/app/base/home',{waitUntil:'domcontentloaded',timeout:45000}).catch(()=>{})
const deadline=Date.now()+timeout
let ok=false
while(Date.now()<deadline){
  const cookies=await ctx.cookies().catch(()=>[])
  const hasErp=cookies.some(c=>c.domain==='.erp.huice.com'&&c.name==='X-HC-TOKEN')
  const state=await page.evaluate(()=>({url:location.href,pwd:!!document.querySelector('input[type=password]')})).catch(()=>({url:page.url(),pwd:false}))
  if(hasErp&&/erp\.huice\.com/.test(state.url)&&!state.url.includes('login')&&!state.pwd){ ok=true; break }
  await new Promise(r=>setTimeout(r,1500))
}
let out={ok:false}
if(ok){
  await page.waitForTimeout(1200)
  const cookies=await ctx.cookies()
  // 优先取 .erp.huice.com 的 X-HC-TOKEN，避免 .login.huice.com 同名值覆盖
  const wanted=cookies.filter(c=>typeof c.domain==='string'&&/(^|\.)huice\.com$/.test(c.domain.replace(/^\./,'')))
  const byName=new Map()
  for(const c of wanted){ const prev=byName.get(c.name); if(!prev||c.domain==='.erp.huice.com')byName.set(c.name,c) }
  const cookie=[...byName.values()].map(c=>c.name+'='+c.value).join('; ')
  out={ok:true,cookie}
}
process.stdout.write(JSON.stringify(out))
await ctx.close().catch(()=>{})
process.exit(0)
