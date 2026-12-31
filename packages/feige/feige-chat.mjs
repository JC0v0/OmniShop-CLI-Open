import {httpFailure} from '../shared/http-status.mjs'
// Only the explicit Feige chat commands enter this module. Never forward raw rows.
import {windowFor,count} from '../douyin/workbench-values.mjs'

const fail=code=>{throw Error(code)}
const bj=ms=>new Date(ms+28800000).toISOString().slice(0,-1)+'+08:00'
const validId=v=>typeof v==='string'&&/^[1-9]\d{0,19}$/.test(v)
const bytes=x=>Buffer.byteLength(JSON.stringify(x))
export function search(date,q){
  const {start,end}=windowFor(date)
  return {
    page:q.page,size:q.size,startTime:start*1000,endTime:(end+1)*1000-1,
    staffQuery:q.staff??'',userQuery:'',conversationId:q.conversationId??'',content:q.keyword??'',
    commentType:[-1,0,2],sessionTypeList:[],conversation_server_type:[3,1,2,0],
    evaluationLabelList:[],workTimeType:0,isFirstResolutionConversation:false,
    inquiryOrderTypes:[],isInquiryOrders:[-1,0,1],turn2_labor_type_agg:[],
    robot_evaluation_type:[],humanEvaluationType:[],conv_source:[],dispatch_group_id:[],
    startSceneTypeList:[1,2,3,4,5,8,0],endSceneTypeList:[1,2,6,7,8,9,10,11]
  }
}
async function post(request,url,referer,data){
  let res,j
  try{
    res=await request.post(url,{data,headers:{Referer:referer,Accept:'application/json'},timeout:12000,maxRedirects:0})
    if(!res.ok()||!res.headers()['content-type']?.includes('json'))fail('chat_request_failed')
    j=await res.json()
  }catch{fail(res&&!res.ok()?httpFailure(res.status?.()):'chat_request_failed')}
  finally{await res?.dispose().catch(()=>{})}
  if(j?.code!==0||j?.st!==0)fail('chat_platform_error')
  return j
}

function staffName(s){
  return typeof s==='string'&&s.trim()&&s!=='-'?s:null
}
function list(j,params,id){
  const total=count(j.total),rows=j.data,{page,size,startTime,endTime,conversationId}=params
  if(total===null||!Array.isArray(rows)||rows.length!==Math.min(size,Math.max(0,total-(page-1)*size)))fail('chat_page_invalid')
  if(conversationId&&total===0)fail('session_not_found')
  if(conversationId&&total!==1)fail('chat_mismatch')
  const seen=new Set()
  return rows.map(row=>{
    if(String(row?.shopId)!==id)fail('wrong_shop')
    const cid=row.conversationId,t=count(row.conversationStartTime),end=count(row.conversationEndTime)
    if(!validId(cid)||seen.has(cid)||conversationId&&cid!==conversationId)fail('chat_mismatch')
    if(t===null||t<startTime||t>endTime)fail('chat_page_invalid')
    seen.add(cid)
    return {conversationId:cid,staffName:staffName(row.staffName),buyerName:typeof row.userName==='string'?row.userName:null,startedAt:bj(t),
      endedAt:end&&end>=t&&end<1e13?bj(end):null}
  })
}
function sender(ext,kind){
  if(kind==='close'||['allocated_service','invite_comment'].includes(kind))return 'system'
  const role=ext['s:sender_biz_role']
  if(role==='Buyer')return 'buyer'
  if(ext.biz_sender==='robot'||kind==='robot')return 'robot'
  if(ext.flow_sys==='1')return 'system'
  if(role==='CurrentServer')return 'staff'
  return role==='Shop'?'merchant':'unknown'
}
function messages(j,row,id){
  // data.total counts conversations, not messages. The UI returns newest first.
  const raw=j.data?.msgList
  if(!Array.isArray(raw))fail('chat_message_invalid')
  if(!raw.length)fail('chat_empty')
  const seen=new Set()
  return [...raw].reverse().map(m=>{
    const e=m?.ext
    if(String(e?.shop_id)!==id||m.shopId&&m.shopId!=='0'&&String(m.shopId)!==id)fail('wrong_shop')
    if(e.talk_id!==row.conversationId||m.security_userId&&row.security_userId&&m.security_userId!==row.security_userId)fail('chat_mismatch')
    const t=count(m.create_time)
    if(!validId(m.ServerMessageId)||seen.has(m.ServerMessageId)||t===null||t<1e12||t>=1e13)fail('chat_message_invalid')
    seen.add(m.ServerMessageId)
    const kind=m.msg_type===1005?'close':typeof e.type==='string'&&e.type?e.type:'other'
    const role=sender(e,kind)
    // Preserve the platform's display content verbatim, including its own masking.
    const body=typeof m.content==='string'?m.content:null
    return {time:bj(t),role,staffName:role==='staff'?staffName(e.cname):null,type:kind,text:body}
  }).sort((a,b)=>a.time.localeCompare(b.time))
}

// Leave room for IPC metadata under the Rust worker's 128 KiB limit.
export async function readChat(request,job,id,server,referer){
  const q=job.chat,params=search(job.date,q)
  const j=await post(request,server+'/backstage/fuzzySearchConversation',referer,params)
  const sessions=list(j,params,id),total=count(j.total)
  const result={mode:'feige_chat',timezone:'Asia/Shanghai',verified:true,complete:true,
    page:q.page,pageSize:q.size,total,hasMore:q.page*q.size<total,withMessages:q.withMessages,sessions}
  let budget=110000-bytes(result)
  if(q.withMessages)for(const [i,s] of sessions.entries()){
    if(budget<1024){
      result.complete=false
      s.nextOffset=0
      s.reason='chat_too_large'
      continue
    }
    const cid=s.conversationId
    const detail=await post(request,server+'/backstage/get_history_msg_sub',referer,{
      subConversationId:cid,subConversationIds:[cid],page:1,size:1,total:1,
      fuzzySearchRequest:{...params,page:1,size:1,conversationId:cid}
    })
    const rows=messages(detail,j.data[i],id)
    if(q.offset>=rows.length)fail('invalid_offset')
    s.messageCount=rows.length
    s.offset=q.offset
    s.messages=[]
    s.nextOffset=null
    for(let n=q.offset;n<rows.length;n++){
      const cost=bytes(rows[n])+1
      if(cost>budget){
        if(!s.messages.length&&q.conversationId)fail('chat_too_large')
        result.complete=false
        s.nextOffset=n
        break
      }
      s.messages.push(rows[n])
      budget-=cost
    }
  }
  if(bytes(result)>125000)fail('chat_too_large')
  return result
}
