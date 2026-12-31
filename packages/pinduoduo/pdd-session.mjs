import {openProfile,newPage,watch,home,origin,fail} from './pdd-browser.mjs'
import {authenticate} from './pdd-login.mjs'
import {progress} from '../shared/login-progress.mjs'
export async function loginOrCheck(job){
  if(!['check','login'].includes(job.action))fail('invalid_request')
  // New sessions have to survive a full close and reopen before Rust stores them.
  const prior=job.action==='login'?await authenticate(job):null
  if(prior){
    job.credentials=null
    job.shop=prior.name
    job.shopId=prior.id
  }
  progress('restore')
  const session=await openProfile(job)
  let page
  try{
    page=await newPage(session)
    const checked=await verifySession(page,job,prior)
    const {runHttp}=await import('./pdd-http.mjs')
    progress('identity')
    await runHttp({transport:'http',action:'verify_identity',shop:checked.after.name,
      shopId:checked.after.id,httpSession:checked.httpSession})
    return checked
  }finally{
    if(session.attached)await page?.close().catch(()=>{})
    await session.close().catch(()=>{})
  }
}
export async function verifySession(page,job,prior=null){
  const w=await watch(page,job)
  await w.goto(home)
  const before=await w.guard(home)
  await w.settle()
  const httpSession=(await page.context().cookies(origin+'/')).filter(c=>
    ['mms.pinduoduo.com','.mms.pinduoduo.com','.pinduoduo.com'].includes(c.domain)&&
    (c.expires===-1||c.expires>Date.now()/1000))
  if(!httpSession.length)fail('login_required')
  const after=await w.guard(home)
  if(before.name!==after.name||before.id!==after.id)fail('wrong_shop')
  return {before:prior??before,after,verified:true,complete:true,httpSession}
}
