export const origin='https://mms.pinduoduo.com'

export const fail=code=>{throw new Error(code)}
export const normalize=s=>typeof s==='string'?s.replace(/[\u200b\ufeff]/g,'').trim():''
export function parse(text){
  return JSON.parse(text,(_,v,c)=>{
    if(typeof v==='number'&&Number.isInteger(v)&&!Number.isSafeInteger(v)){
      if(!/^-?\d+$/.test(c?.source??''))fail('unsafe_identifier')
      return c.source
    }
    return v
  })
}

// Only fixed labels leave this function. Error text can contain private data.
export function platformStatus(v,http,retryHeader){
  const msg=[v?.error_msg,v?.errorMsg,v?.errorMessage,v?.message,v?.msg].filter(x=>typeof x==='string').join('\n')
  const raw=v?.error_code??v?.errorCode??v?.code
  const businessCode=/^-?\d{1,10}$/.test(String(raw))?Number(raw):null
  const failed=http!==200||!v||v.success===false||
    raw!=null&&businessCode!==0&&!(businessCode===1000000&&v.success===true)
  const signals=[]
  if(http===401||http===403||http===429)signals.push('http_'+http)
  if(/登录失效|未登录|请重新登录|登录已过期/.test(msg))signals.push('login')
  if(/频繁|频率过高|too many requests/i.test(msg))signals.push('frequency')
  if(/稍后|稍候|再试|重试|try again later/i.test(msg))signals.push('retry_later')
  if(v?.check_spam_resp?.verify_type||/滑块|验证码|安全验证|人机验证|captcha/i.test(msg))signals.push('verification')
  if(v?.check_spam_resp?.decision&&v.check_spam_resp.decision!=='PASS')signals.push('risk_decision')
  if(/无权限|权限不足|没有权限|无权访问/.test(msg))signals.push('permission')
  if(/请先上线|请先开启接待/.test(msg))signals.push('online')
  if(failed&&/参数.{0,6}(?:错误|不正确|无效|缺失|不合法|为空|异常)|缺少.{0,6}参数|invalid param/i.test(msg))signals.push('parameter')
  const has=s=>signals.includes(s)
  let code=null
  if(http===401||has('login'))code='login_required'
  else if(has('verification'))code='verification_required'
  else if(has('risk_decision'))code='risk_controlled'
  else if(has('permission'))code='permission_denied'
  else if(has('online'))code='online_required'
  else if(http===429||has('frequency'))code='rate_limited'
  else if(http===403)code='permission_denied'
  else if(has('parameter'))code='parameter_error'
  else if(failed)code='platform_error'
  let retryAfterSeconds
  if(code){
    const header=/^\d+$/.test(retryHeader)?Number(retryHeader):
      /^[A-Za-z]{3}, /.test(retryHeader)?Math.ceil((Date.parse(retryHeader)-Date.now())/1000):NaN
    if(Number.isSafeInteger(header)&&header>0){
      signals.push('retry_header')
      retryAfterSeconds=header
    }
    const match=msg.match(/(?<!\d)(\d{1,6})\s*(秒|分钟|小时)后(?:再|重|尝试|操作|访问|查询)/)
    if(match&&Number(match[1])>0){
      signals.push('retry_message')
      const seconds=Number(match[1])*({'秒':1,'分钟':60,'小时':3600})[match[2]]
      retryAfterSeconds=Math.max(seconds,retryAfterSeconds??0)
    }
    // Keep stopping on known refusals without inventing a cause from a number.
    if(code==='platform_error'&&([40002,54001].includes(businessCode)||retryAfterSeconds))code='platform_rejected'
  }
  return {code,businessCode,signals,retryAfterSeconds}
}
export const platformCode=(v,http)=>platformStatus(v,http).code

export function identity(data){
  const m=data?.mall??data
  const name=normalize(m?.mall_name??m?.mallName)
  const id=String(m?.mall_id??m?.mallId??'')
  if(!name||name.length>128||!/^[1-9]\d{1,19}$/.test(id))fail('shop_identity_unverified')
  return {name,id}
}
export const fatal=new Set(['login_required','verification_required','rate_limited','risk_controlled','permission_denied','online_required','platform_rejected','parameter_error','wrong_page','wrong_shop','shop_identity_unverified','window_interrupted','browser_not_visible'])

export function verifyOwner(data,owner){
  if(!data||!owner)return
  for(const x of Array.isArray(data)?data:[data]){
    for(const k of ['mallId','mall_id']){
      if(x?.[k]!=null&&String(x[k])!==owner.id)fail('wrong_shop')
    }
    for(const k of ['mallName','mall_name','shopName']){
      if(x?.[k]&&normalize(x[k])!==owner.name)fail('wrong_shop')
    }
  }
}
