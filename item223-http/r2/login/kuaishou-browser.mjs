// Login and identity recheck only. Managed local profile, no remote debugging,
// no business page collection. All business data uses kuaishou-http.mjs.
import {chromium} from 'playwright-core'
import {fail} from './kuaishou-protocol.mjs'
export async function openProfile({profile}){
  if(typeof profile!=='string'||!profile)fail('profile_busy')
  const ctx=await chromium.launchPersistentContext(profile,{
    channel:'chrome',headless:false,viewport:null,acceptDownloads:false,chromiumSandbox:true,timeout:27000
  }).catch(()=>fail('browser'))
  return {ctx,close:()=>ctx.close()}
}
export async function newPage(session){
  const page=session.ctx.pages().find(p=>p.url()==='about:blank')??await session.ctx.newPage()
  page.setDefaultTimeout(8000)
  await page.bringToFront()
  return page
}
