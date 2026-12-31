// Kuaishou seller HTTP protocol. Business requests use only the independent
// HTTP context prepared from a verified local session.
export const origin='https://syt.kwaixiaodian.com'
export const sellerOrigin='https://s.kwaixiaodian.com'
export const loginUrl='https://login.kwaixiaodian.com/?biz=zone&redirect_url=https%3A%2F%2Fsyt.kwaixiaodian.com%2F'
export const home='https://syt.kwaixiaodian.com/'
export const identityPaths=['/rest/business/analysis/account/info','/rest/business/analysis/account/seller']
export const fatal=new Set(['login_required','permission_denied','rate_limited','verification_required','platform_rejected','platform_error','parameter_error','network_error','invalid_response','wrong_shop','shop_identity_unverified','identity_mismatch','risk_controlled','csrf_invalid','page_changed'])
export const fail=reason=>{throw Object.assign(new Error(reason),{reason})}
export function parse(text){
  if(typeof text!=='string')fail('invalid_response')
  try{return JSON.parse(text)}catch{fail('invalid_response')}
}
const textOf=v=>[v?.error_msg,v?.msg,v?.message,v?.errorMsg].filter(Boolean).join(' ')
export function needsVerification(body){
  return (Number(body?.result??body?.code)===400002 && typeof body.error_url==='string' && !!body.error_url.trim())
    || /滑块|图形验证|安全验证|人机验证|请完成.*验证|验证码|captcha/i.test(textOf(body))
}
export function platformStatus(body,http=200,headers={}){
  const clues=textOf(body)
  let code=null
  if(http===401||http===403)code=http===401?'login_required':'permission_denied'
  else if(needsVerification(body))code='verification_required'
  else if(http===429)code='rate_limited'
  else if(body?.result===109||body?.result===-401||body?.result===6001||body?.result===6002)code='login_required'
  else if(body?.result===7210)code='csrf_invalid'
  else if(body?.result===21)code='parameter_error'
  else if(body?.result===400002&&/操作太快|休息一下|验证/.test(clues))code='rate_limited'
  else if(/登录.*(失效|过期)|重新登录|未登录|鉴权失败/.test(clues))code='login_required'
  else if(/频繁|稍后.*(试|重试)|限流|请求过快/.test(clues))code='rate_limited'
  else if(/无权限|权限不足|没有权限/.test(clues))code='permission_denied'
  else if(/参数.*(错误|异常|无效)|非法参数/.test(clues))code='parameter_error'
  else if(/风控|风险/.test(clues))code='risk_controlled'
  let businessCode=body?.result??body?.code??null
  let retryAfterSeconds=0
  const header=headers['retry-after']??headers['Retry-After']
  if(header&&/^\d+$/.test(String(header)))retryAfterSeconds=Number(header)
  const m=clues.match(/(\d+)\s*(秒|分钟|小时)后?再?试/)
  if(m)retryAfterSeconds=Math.max(retryAfterSeconds,Number(m[1])*({秒:1,分钟:60,小时:3600}[m[2]]))
  if(!code&&body&&typeof body==='object'&&Object.hasOwn(body,'result')&&![0,1,200].includes(Number(body.result)))code='platform_rejected'
  if(!code&&body&&typeof body==='object'&&Object.hasOwn(body,'code')&&typeof body.code==='number'&&![0,1,200].includes(body.code))code='platform_rejected'
  return {code,businessCode,retryAfterSeconds}
}
export function envelope(body,http=200,headers={}){
  const status=platformStatus(body,http,headers)
  if(status.code)fail(status.code)
  if(!body||typeof body!=='object')fail('invalid_response')
  const ok=body.result===1||body.result===200||body.result===0||body.code===0||body.code===200||body.success===true
  if(!ok||!Object.hasOwn(body,'data')||body.data==null)fail('invalid_response')
  return body.data
}
function findKey(value,keys,want='any'){
  if(!value||typeof value!=='object')return undefined
  for(const key of keys){
    const v=value[key]
    if(v==null)continue
    if(want==='id'&&((typeof v==='string'&&/^\d{2,24}$/.test(v))||(typeof v==='number'&&Number.isInteger(v)&&v>0)))return String(v)
    if(want==='name'&&typeof v==='string'&&v.trim()&&v.trim().length<=128&&!v.includes('\n'))return v.trim()
  }
  for(const v of Object.values(value)){
    if(v&&typeof v==='object'){
      const found=findKey(v,keys,want)
      if(found!==undefined)return found
    }
  }
}
export function identityFrom(body){
  const data=body?.data??body?.result??body
  const id=findKey(data,['sellerId','seller_id','shopId','shop_id'],'id')
  const name=findKey(data,['username','userName','shopName','shop_name','sellerName','seller_name','storeName','store_name'],'name')
  if(!id)return null
  return {id,name:name??''}
}
export function requireIdentity(body){
  const who=identityFrom(body)
  if(!who||!who.id||!who.name)fail('shop_identity_unverified')
  return who
}
