// PDD groups a date range by buyer, not by a Feige sub-conversation number.
import {setTimeout as delay} from 'node:timers/promises'
import {parse,verifyOwner,fail} from './pdd-protocol.mjs'
import {dayArgs} from './pdd-controls.mjs'
import {windowFor,count} from '../douyin/workbench-values.mjs'


const users='/latitude/search/message/getMessagesUsers'
const detail='/latitude/search/message/getMessages'
const orders='/latitude/message/getHistoryMessage'
const key=x=>String(x??'')
const valid=n=>/^[1-9]\d{0,19}$/.test(key(n))
const bj=t=>new Date(t+28800000).toISOString().slice(0,-1)+'+08:00'
const size=x=>Buffer.byteLength(JSON.stringify(x))
const userId=r=>key(r?.uid)
const listTime=(a,d)=>dayArgs(a,'startTime','endTime',d)
function rows(data,field){
  if(data?.[field]==null&&count(data?.total)===0)return []
  if(!Array.isArray(data?.[field]))fail('invalid_response')
  return data[field]
}
function sender(m){
  if(m.mallContext?.source===1||m.mall_context?.source===1)return 'robot'
  if(String(m.from?.uid)==='-1')return 'system'
  if(m.from?.role==='user')return 'buyer'
  if(m.from?.role==='mall_cs')return 'staff'
  if(m.from?.role==='mall')return 'merchant'
  if(['system','robot'].includes(m.from?.role))return m.from.role
  if(m.direction===0||m.direction===false)return 'buyer'
  if(m.direction===true)return m.type===0&&m.csname?'staff':'merchant'
  if(m.direction===1&&(m.csname||m.csId))return 'staff'
  return 'unknown'
}
function samePage(a,expected,anchor){
  if(a.msgId==null)return Number(a.pageNum)===expected
  return expected===1&&valid(anchor)&&key(a.msgId)===key(anchor)&&a.pageNum==null
}
export function normalizeMessages(events,owner,date,uid,orderId,anchor){
  const {start,end}=windowFor(date),seen=new Set(),out=[]
  let total,buyer=uid,echoed=false
  const warnings=new Set()
  for(const [i,e] of events.entries()){
    const {args:a,data:d}=e,expected=orderId?i:i+1
    if(!listTime(a,date)||!d||!samePage(a,expected,anchor)||d.pageNum!=null&&Number(d.pageNum)!==expected)fail('chat_mismatch')
    verifyOwner(d,owner)
    verifyOwner(d.mallInfo,owner)
    if(orderId?key(a.orderSn)!==orderId:key(a.uid)!==uid)fail('chat_mismatch')
    if(orderId&&(d.orderSn??d.order_sn)!=null){
      if(key(d.orderSn??d.order_sn)!==orderId)fail('chat_mismatch')
      echoed=true
    }
    if(d.userInfo?.uid!=null){
      if(buyer&&key(d.userInfo.uid)!==buyer)fail('chat_mismatch')
      buyer=key(d.userInfo.uid)
    }
    const n=count(d.total)
    if(i&&n!==total)fail('page_changed')
    total=n
    const source=rows(d,orderId?'messageList':'contentList')
    if(!count(a.pageSize)||source.length>Number(a.pageSize))fail('list_incomplete')
    for(const v of source){
      let m
      try{m=typeof v==='string'?parse(v):v}catch{fail('message_invalid')}
      if(!m||typeof m!=='object'||Array.isArray(m)||!['from','direction','type','content','msgId'].some(k=>Object.hasOwn(m,k)))fail('message_invalid')
      verifyOwner(m,owner)
      if(orderId&&(m.orderSn??m.order_sn)!=null&&key(m.orderSn??m.order_sn)!==orderId)fail('chat_mismatch')
      const role=sender(m)
      const party=role==='buyer'?m.from?.uid:m.to?.role==='user'||role==='staff'||role==='merchant'?m.to?.uid:null
      if(party!=null){
        if(buyer&&key(party)!==buyer)fail('chat_mismatch')
        buyer=key(party)
      }
      const t=count(m.ts??m.time??m.sendTime??m.createTime??m.msgTime??m.timestamp)
      const ms=t===null?null:t>=1e12?t:t*1000
      if(ms===null){warnings.add('message_time_missing');continue}
      if(ms<start*1000||ms>=(end+1)*1000){warnings.add('message_outside_day');continue}
      const id=key(m.msgId??m.msg_id)
      if(id&&seen.has(id)){warnings.add('duplicate_message');continue}
      if(id)seen.add(id)
      const staff=m.from?.csname??m.csname
      if((m.type===0||m.type==='0')&&typeof m.content!=='string')warnings.add('message_text_missing')
      out.push({time:bj(ms),role,staffName:role==='staff'&&typeof staff==='string'?staff:null,
        type:typeof m.type==='number'||typeof m.type==='string'?m.type:null,
        text:typeof m.content==='string'?m.content:null})
    }
  }
  if(total!==null&&out.length>total)fail('list_incomplete')
  if(total===null||total!==out.length)warnings.add('message_count_unverified')
  out.sort((a,b)=>a.time.localeCompare(b.time))
  return {messageCount:total,messages:out,complete:warnings.size===0,warnings:[...warnings],
    ...(orderId?{orderEchoed:echoed}:{})}
}
export function userPage(e,pageNo,date,owner,staff){
  const {args:a,data:d}=e
  if(!listTime(a,date)||Number(a.pageNum)!==pageNo||!count(a.pageSize)||
    (staff?key(a.mmsId)!==staff:!!a.mmsId&&key(a.mmsId)!=='0')||a.keywords||a.goodsId)fail('filter_unverified')
  verifyOwner(d,owner)
  verifyOwner(d.mallInfo,owner)
  const list=rows(d,'convUsers'),total=count(d.total)
  const size=Number(a.pageSize)
  if(total===null||list.length!==Math.min(size,Math.max(0,total-(pageNo-1)*size)))fail('list_incomplete')
  if(d.pageNum!=null&&Number(d.pageNum)!==pageNo)fail('page_changed')
  const seen=new Set()
  for(const item of list){
    verifyOwner(item,owner)
    const id=userId(item)
    if(!valid(id)||seen.has(id))fail('chat_mismatch')
    seen.add(id)
  }
  return {list,total,size}
}
async function pageOf(w,job,n,staff){
  const e=await w.chat(users,{pageNum:n,pageSize:25,...(staff?{mmsId:staff}:{})})
  return userPage(e,n,job.date,w.owner(),staff)
}
export async function historyTotal(w,item,job){
  const {total}=await pageOf(w,job,1,null)
  return {status:total?'ok':'empty',period:'day',date:job.date,source:item.path,total,
    metrics:[{code:'history_users',label:'历史聊天对象数',value:total,unit:'人'}]}
}
async function fillThread(w,job,s,uid,budget){
  const path=job.orderId?orders:detail
  // The message endpoint uses numeric IDs. Keep exact decimal text for IDs
  // that cannot make a lossless round trip through JavaScript numbers.
  const requestUid=Number.isSafeInteger(Number(uid))&&String(Number(uid))===uid?Number(uid):uid
  const events=[]
  let scanned=0,thread
  for(let n=0;n<20;n++){
    const index=job.orderId?n:n+1
    const hit=await w.chat(path,{pageNum:index,pageSize:20,...(job.orderId?{orderSn:job.orderId}:{uid:requestUid})})
    if(!samePage(hit.args,index))fail('chat_mismatch')
    events.push(hit)
    // Check ownership and page identity before requesting another page.
    thread=normalizeMessages(events,w.owner(),job.date,uid,job.orderId)
    const page=rows(hit.data,job.orderId?'messageList':'contentList')
    scanned+=page.length
    if(!page.length||thread.messageCount===null||scanned>=thread.messageCount||thread.warnings.includes('duplicate_message'))break
  }
  const {messages,...metadata}=thread
  const offset=job.offset??0
  if(offset>0&&offset>=messages.length)fail('invalid_offset')
  Object.assign(s,metadata,{offset,nextOffset:null,messages:[]})
  for(let i=offset;i<messages.length;i++){
    const bytes=size(messages[i])+1
    if(budget.left<bytes){
      if(!s.messages.length&&(job.conversationId||job.orderId))fail('chat_too_large')
      s.nextOffset=i
      s.complete=false
      s.warnings.push('output_limit')
      break
    }
    s.messages.push(messages[i])
    budget.left-=bytes
  }
}
export async function readChat(w,job){
  const sessions=[],budget={left:1500000}
  const base={verified:true,complete:true,withMessages:job.withMessages,sessions}
  const owner=w.owner()
  if(job.conversationId?.includes(':')){
    const [id,date,uid]=job.conversationId.split(':')
    if(id!==owner.id||date!==job.date.replaceAll('-','')||!valid(uid))fail('session_not_found')
  }
  const staff=job.staff||null
  if(staff&&!valid(staff))fail('http_staff_id_required')
  if(job.orderId){
    const s={orderId:job.orderId}
    await fillThread(w,job,s,null,budget)
    sessions.push(s)
    return {...base,complete:s.complete,source:orders}
  }
  const seen=new Set(),start=(job.page-1)*job.size
  const first=await pageOf(w,job,1,staff)
  const {total,size:native}=first
  if(start>=total&&job.page>1)fail('page_out_of_range')
  const end=Math.min(start+job.size,total)
  const pages=Math.ceil(end/native)
  if(pages>50)fail('page_limit')
  for(let pageNum=1;pageNum<=pages;pageNum++){
    const group=pageNum===1?first:await pageOf(w,job,pageNum,staff)
    if(group.total!==total||group.size!==native)fail('page_changed')
    for(const [index,row] of group.list.entries()){
      const uid=userId(row)
      if(seen.has(uid))fail('page_changed')
      seen.add(uid)
      const pos=(pageNum-1)*native+index
      const cid=owner.id+':'+job.date.replaceAll('-','')+':'+uid
      if(pos<start||pos>=end||job.conversationId&&![uid,cid].includes(job.conversationId))continue
      const session={conversationId:cid,buyerName:row.nickname??row.nickName??null}
      if(job.withMessages){
        if(budget.left<1500)Object.assign(session,{complete:false,nextOffset:0,warnings:['output_limit']})
        else{
          await delay(700)
          await fillThread(w,job,session,uid,budget)
        }
      }
      sessions.push(session)
    }
  }
  if(job.conversationId&&!sessions.length)fail('session_not_found')
  if(!job.conversationId&&sessions.length!==end-start)fail('list_incomplete')
  const filtered=job.keyword?matchKeyword(sessions,job.keyword):{}
  return {...base,...filtered,source:users,detailSource:job.withMessages?detail:undefined,
    grouping:'buyer_per_day',total,page:job.page,pageSize:job.size,hasMore:end<total,
    complete:sessions.every(s=>s.complete!==false)}
}
export function matchKeyword(sessions,keyword){
  const needle=keyword.toLowerCase(),matched=[],unverified=[]
  for(const s of sessions){
    if(!s.complete)unverified.push({conversationId:s.conversationId,nextOffset:s.nextOffset??null,warnings:s.warnings})
    const n=s.messages?.filter(m=>m.text?.toLowerCase().includes(needle)).length
    if(n)matched.push({...s,matchingMessages:n})
  }
  return {sessions:matched,keywordScope:'current_page',checkedOnPage:sessions.length,matchedOnPage:matched.length,unverified}
}
