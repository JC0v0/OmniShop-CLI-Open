import {readFileSync} from 'node:fs'
import {fail,fatal} from './pdd-protocol.mjs'
import {signal} from './pdd-audit.local.mjs'

export const catalog=JSON.parse(readFileSync(new URL('./pdd-catalog.json',import.meta.url),'utf8'))
const reasons=new Set([...fatal,'browser','chrome_login_required','profile_busy','network_error','form','invalid_credentials','login_timeout','invalid_request',
  'http_staff_id_required','pdd_http_session_required','unsafe_identifier','platform_error','invalid_response','control_unavailable','date_unavailable','date_unverified','response_unverified',
  'time_incomplete','list_incomplete','filter_unverified','no_data','staff_not_found','staff_ambiguous','chat_mismatch','invalid_offset',
  'session_not_found','invoice_not_found','message_invalid','chat_empty','page_out_of_range','page_limit','chat_too_large','page_changed','settings_page',
  'anti_content_unavailable'])
export const reason=e=>reasons.has(e.message)?e.message:e.name==='TimeoutError'?'control_unavailable':'pdd_failed'

const discardBatch=new Set(['wrong_shop','shop_identity_unverified','wrong_page','window_interrupted','browser_not_visible'])
const stopInfo=e=>({reason:e.message,http:e.http,businessCode:e.businessCode,retryAfterSeconds:e.retryAfterSeconds,failure:e.failure})

export async function reports(w,job){
  const endpoints=[]
  let stop,group,confirmed=0
  async function confirm(stage){
    try{
      await w.confirm(stage)
      confirmed=endpoints.length
    }catch(e){
      if(!fatal.has(e.message)||discardBatch.has(e.message))throw e
      stop=stopInfo(e)
    }
  }
  for(const key of job.selection){
    const item=catalog.find(x=>x.key===key)
    if(!item)fail('invalid_request')
    const next=['staff','overview','history'].includes(key)?'service':
      ['trade','quality','service','score','stars','dsr'].includes(key)?'reports':'lists'
    if(!stop&&group&&next!==group)await confirm('identity_between')
    if(stop){
      endpoints.push({...item,status:'unavailable',reason:'not_attempted'})
      continue
    }
    group=next
    try{
      const row=await w.report(item)
      signal('report',{key,status:row.status,total:row.total,scanned:row.scanned,returned:row.rows?.length,missing:row.missing,pages:row.pages})
      endpoints.push({...item,transport:'http',asAt:new Date().toISOString(),...row})
    }catch(e){
      if(discardBatch.has(e.message))throw e
      const code=reason(e)
      signal('business_error',{key,code,atFrame:String(e.stack??'').split('\n').slice(1,5).map(s=>s.match(/pdd-[a-z]+\.mjs:\d+/)?.[0]).filter(Boolean)})
      if(fatal.has(code)){
        stop=stopInfo(e)
        if(key==='orders'&&e.failure){
          const {stage,targetDateMatched}=e.failure
          stop.orderFailure={stage,targetDateMatched,http:e.http,businessCode:e.businessCode}
        }
      }
      endpoints.push({...item,status:'unavailable',reason:code,http:e.http,businessCode:e.businessCode,failure:e.failure})
    }
  }
  if(!stop)await confirm('identity_after')
  if(stop)for(let i=confirmed;i<endpoints.length;i++){
    const row=endpoints[i]
    if(row.status!=='unavailable')endpoints[i]={key:row.key,status:'unavailable',reason:'identity_after_missing'}
  }
  const verified=endpoints.some(e=>['ok','empty','partial'].includes(e.status))
  const checks=[]
  for(const code of ['sucRfOrdrAmt1d','sucRfOrdrCnt1d']){
    const values=['trade','quality'].map(k=>endpoints.find(x=>x.key===k)?.metrics?.find(y=>y.code===code)?.value)
    if(values.every(Number.isFinite)){
      checks.push({code,trade:values[0],quality:values[1],matched:Math.abs(values[0]-values[1])<0.005})
    }
  }
  return {verified,complete:endpoints.every(e=>['ok','empty'].includes(e.status))&&checks.every(c=>c.matched),checks,endpoints,...stop,
    ...(!verified&&!stop?{reason:endpoints[0].reason}:{})}
}
export async function runPdd(job){
  if(!['login','check'].includes(job.action)){
    if(job.transport!=='http')fail('invalid_request')
    return (await import('./pdd-http.mjs')).runHttp(job)
  }
  return (await import('./pdd-session.mjs')).loginOrCheck(job)
}
