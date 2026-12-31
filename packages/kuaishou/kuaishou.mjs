import {readFileSync} from 'node:fs'
export const catalog=JSON.parse(readFileSync(new URL('./kuaishou-catalog.json',import.meta.url),'utf8'))
const reasons=new Set(['browser','profile_busy','network_error','form','invalid_credentials','login_timeout','invalid_request',
  'kuaishou_http_session_required','kuaishou_http_session_required','platform_error','invalid_response','date_unverified','response_unverified',
  'login_required','permission_denied','rate_limited','verification_required','platform_rejected','parameter_error',
  'risk_controlled','shop_identity_unverified','wrong_shop','identity_mismatch','shop_selector_required','window_interrupted',
  'identity_unverified','identity_changed','invalid_date','date_out_of_range','http_context_required','page_limit',
  'inconsistent_pagination','kuaishou_failed','csrf_invalid','page_changed'])
export const reason=e=>reasons.has(e?.message)?e.message:e?.name==='TimeoutError'?'timeout':'kuaishou_failed'
export async function runKuaishou(job){
  if(job.action==='cs')return (await import('./kuaishou-http.mjs')).runCs(job)
  if(!['login','check'].includes(job.action)){
    if(job.transport!=='http')return {verified:false,complete:false,reason:'invalid_request'}
    return (await import('./kuaishou-http.mjs')).runHttp(job)
  }
  return (await import('./kuaishou-session.mjs')).loginOrCheck(job)
}
