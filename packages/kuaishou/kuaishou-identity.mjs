import {needsVerification} from './kuaishou-protocol.mjs'
// Candidate endpoints observed in the public merchant frontend; response semantics
// and the relationship between sellerId and shopId require live verification.
import {parse} from '../pinduoduo/pdd-protocol.mjs'

const origin='https://syt.kwaixiaodian.com'
const paths=['/rest/business/analysis/account/info','/rest/business/gateway/shop/evaluationV3']
const fail=code=>{throw new Error(code)}

function identifier(value){
  if(typeof value==='number'&&!Number.isSafeInteger(value))fail('invalid_response')
  const id=typeof value==='string'||typeof value==='number'?String(value):''
  if(!/^[1-9]\d*$/.test(id))fail('identity_unverified')
  return id
}

async function read(api,path){
  let response
  try{
    try{response=await api.post(origin+path,{data:{},timeout:15000,maxRedirects:0,maxRetries:0})}
    catch{fail('network_error')}
    const status=response.status()
    if(status>=300&&status<400||status===401)fail('login_required')
    if(status===403)fail('permission_denied')
    if(status===429)fail('rate_limited')
    if(status!==200)fail('platform_error')
    let body
    try{body=parse(await response.text())}catch{fail('invalid_response')}
    if(!body||typeof body!=='object'||Array.isArray(body))fail('invalid_response')
    const message=[body.message,body.msg,body.error_msg].filter(v=>typeof v==='string').join(' ')
    if(/未登录|登录失效|登录过期|重新登录|请登录/.test(message))fail('login_required')
    if(needsVerification(body))fail('verification_required')
    if(/频繁|频率|限流/.test(message))fail('rate_limited')
    if(/无权限|权限不足|拒绝/.test(message))fail('permission_denied')
    const hasResult=Object.hasOwn(body,'result')
    const hasCode=Object.hasOwn(body,'code')
    if(!hasResult&&!hasCode)fail('invalid_response')
    if([109,-401,6001,6002].some(code=>body.result===code||body.result===String(code)))fail('login_required')
    const validResult=[1,200,'1','200'].includes(body.result)
    if((hasResult&&!validResult)||(hasCode&&body.code!==0&&body.code!=='0')||body.success===false)fail('platform_error')
    if(!body.data||typeof body.data!=='object'||Array.isArray(body.data))fail('invalid_response')
    return body.data
  }finally{
    try{await response?.dispose()}catch{}
  }
}

// api must be a caller-created standalone HTTP request context. expected, when
// supplied, is the previously observed candidate identity, not a shop binding.
export async function probeKuaishouIdentity(api,expected){
  if(!api||typeof api.post!=='function')fail('http_context_required')
  const account=await read(api,paths[0])
  const userId=identifier(account.userInfo?.user_id)
  if(expected!=null&&expected.userId!==userId)fail('identity_changed')
  const seller=await read(api,paths[1])
  const sellerId=identifier(seller.sellerId)
  const username=typeof seller.username==='string'?seller.username.trim():''
  if(!username||username.length>256)fail('identity_unverified')
  const identity={userId,sellerId,username}
  if(expected!=null){
    if(typeof expected!=='object'||Array.isArray(expected)||
      ['userId','sellerId','username'].some(key=>typeof expected[key]!=='string'||expected[key]!==identity[key]))fail('identity_changed')
  }
  return identity
}
