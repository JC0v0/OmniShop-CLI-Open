import {httpFailure} from '../shared/http-status.mjs'
import {windowFor} from '../douyin/workbench-values.mjs'
import {dayMatch,project,invalid} from './feige-values.mjs'
import {search} from './feige-chat.mjs'
const ui='https://im.jinritemai.com'
const server='https://pigeon.jinritemai.com'
const root='/pc_seller_v2/main/'
const pages=[
 ['data/shopData/index',['daily','core','hourly','today','status']],
 ['data/customerService/index',['staff','groups','logs']],
 ['data/serviceDiagnosis/serviceQcWorkbench',['quality','problems']],
 ['data/serviceDiagnosis/voiceOfCustomer',['voice','issues']],
 ['data/historyConversation',['history']],
 ['data/serviceDiagnosis/customerServiceExam',['exam']],
 ['data/goldCustomerService',['gold','ranking']],
 ['task-order/pigeon',['tickets']],
 ['data/robot/robot_chart',['robot','questions','products']]
]
const todayKeys=new Set(['status','robot','questions','products','today'])
const otherKeys=new Set(['gold','ranking'])
const fail=s=>{throw Error(s)}
const utc=()=>new Date().toISOString()
const statusField=(v,k)=>v.metrics?.find(m=>m.code===k)?.value
function selected(job,key){return job.selection.some(t=>['all','feige','feige.'+key].includes(t))}
function validShop(j,shop){
  const d=j?.data
  if(j?.st!==0||j?.code!==0||!d?.ShopId||!d?.ShopName)fail('page_identity')
  const id=String(d.ShopId)
  if(!/^[1-9]\d{3,19}$/.test(id)||d.ShopName.trim()!==shop)fail('wrong_shop')
  return id
}
export async function checkIdentity(ctx,job,ids){
 const res=await ctx.request.get(server+'/backstage/currentuser',{maxRedirects:0,timeout:12000,headers:{Referer:ui+'/'}})
 try{
   if(!res.ok())fail(httpFailure(res.status?.()))
   const id=validShop(await res.json(),job.shop)
   ids.add(id)
   if(ids.size!==1)fail('identity_changed')
   return id
 }finally{await res.dispose()}
}
const keyOf=ep=>ep.id.split('.')[1]
function dateScope(key,date,params){
 if(key==='tickets')return {period:'default_window',start:params.createTimeStart,end:params.createTimeEnd}
 if(todayKeys.has(key))return {period:'realtime'}
 if(key==='exam')return {period:'month_current',month:params.date}
 if(otherKeys.has(key))return {period:'month_current'}
 return {period:'day',date}
}
function selectHit(key,hits){
 if(key==='tickets')return hits.findLast(x=>!Object.hasOwn(x.params,'taskOrderStatus'))??hits.at(-1)
 return hits.at(-1)
}
function parseRecords(key,hits,date,id){
 const hit=selectHit(key,hits)
 if(!hit)return invalid('not_observed')
 let payload=hit.j
 const field=key==='logs'?'shopStaffDetailLogs':'staffDataModel'
 if(['staff','groups','logs'].includes(key)){
   const pages=new Map(hits.map(h=>[Number(h.params.page),h]))
   const first=pages.get(1)
   if(!first||!first.j?.data)return invalid('missing_first_page')
   const total=Number(first.j.data.total??first.j.total),size=Number(first.params.size)
   if(!Number.isSafeInteger(total)||total<0||!Number.isSafeInteger(size)||size<1)return invalid('count_unverified')
   const rows=[],seen=new Set()
   for(let i=1;i<=Math.max(1,Math.ceil(total/size));i++){
     const piece=pages.get(i)?.j
     if(!piece||Number(piece.data?.total??piece.total)!==total||piece.st!==0||piece.code!==0)return invalid('incomplete_pages')
     const part=piece.data[field]??[]
     if(!Array.isArray(part)||part.length!==Math.min(size,total-rows.length))return invalid('incomplete_pages')
     for(const row of part){
       const identifier=key==='logs'?row.staffId:key==='staff'?row.staffUserInfo?.staffId:row.staffName
       if(identifier!=null&&identifier!==''&&String(identifier)!=='0'){
         if(seen.has(String(identifier)))return invalid('duplicate_staff')
         seen.add(String(identifier))
       }
       rows.push(row)
     }
   }
   payload={...first.j,data:{...first.j.data,[field]:rows}}
 }
 const result=project(key,payload,date,id)
 if(key==='issues'){
   const categories={}
   for(const h of hits)if(['1','2'].includes(String(h.params.object_type)))categories[h.params.object_type]=project(key,h.j,date,id).metrics?.[0]?.value??null
   result.objectTypes=categories
   delete result.metrics
 }
 return {...dateScope(key,date,hit.params),...result,asAt:hit.at,http:hit.http,st:hit.j.st??hit.j.code,method:hit.method,transport:'http'}
}

function settings(key,date){
 // job.date is Beijing yesterday. Advance one calendar day, even across a year boundary.
 const day=Number(date.replaceAll('-',''))
 const today=new Date(Date.parse(date+'T00:00:00Z')+86400000).toISOString().slice(0,10).replaceAll('-','')
 const offline={is_offline:true,startDay:day,endDay:day}
 const period={startTime:day,endTime:day,page:1,size:20}
 switch(key){
  case 'daily':case 'hourly':return {...offline,listType:key==='daily'?0:1}
  case 'core':return offline
  case 'today':return {is_offline:false,startDay:Number(today),endDay:Number(today)}
  case 'staff':case 'groups':return {...period,queryType:key==='staff'?1:2}
  case 'logs':return period
  case 'quality':return {startDay:day,endDay:day}
  case 'problems':return {start:day,end:day,page:1,size:10}
  case 'voice':return {start:day,end:day}
  case 'issues':return {start:day,end:day,page:1,size:10,object_type:1}
  case 'history':return search(date,{page:1,size:10})
  case 'exam':return {page:1,pageSize:20,date:today.slice(0,6),serviceGroup:['-1'],problemType:[]}
  case 'tickets':{
    const {start,end}=windowFor(date)
    // Unfiltered merchant status counts. Both bounds are inclusive Unix seconds.
    return {pageSize:10,queryForMixTaskOrder:true,
      createTimeStart:start-28*86400,createTimeEnd:end+86400}
  }
  case 'status':case 'robot':return {biz_type:0}
  case 'products':case 'questions':return {page:1,size:10,biz_type:0}
  case 'gold':case 'ranking':return {}
  default:fail('invalid_request')
 }
}
async function fetchReport(api,ep,date,id){
 const key=keyOf(ep),route=pages.find(([,names])=>names.includes(key))[0]
 const post=['daily','hourly','core','today','exam','tickets','history'].includes(key)
 const robot=['robot','questions','products'].includes(key)
 if(!ep.path.startsWith(robot?'/pigeon_robot/dataBoard/realtime/':'/backstage/'))fail('invalid_request')
 const url=(robot?ui:server)+ep.path
 const hits=[]
 let last=key==='issues'?2:1
 for(let i=1;i<=last;i++){
   const params=settings(key,date)
   if(key==='issues')params.object_type=i
   else if(i>1)params.page=i
   if(!dayMatch(key,params,date))fail('invalid_request')
   const opts={maxRedirects:0,maxRetries:0,timeout:12000,headers:{Referer:ui+root+route,Accept:'application/json'}}
   const res=post?await api.post(url,{...opts,data:params}):await api.get(url,{...opts,params})
   try{
     if(!res.ok())fail(httpFailure(res.status?.()))
     const j=await res.json()
     if(j.code!==0||!robot&&j.st!==0)return invalid('platform_error')
     hits.push({j,params,method:post?'POST':'GET',http:res.status(),at:utc()})
     if(i===1&&['staff','groups','logs'].includes(key)){
       const total=Number(j.data?.total??j.total)
       if(!Number.isSafeInteger(total)||total<0||total>50*params.size)return invalid('count_unverified')
       last=Math.max(1,Math.ceil(total/params.size))
     }
   }finally{await res.dispose()}
 }
 return parseRecords(key,hits,date,id)
}
export async function readFeige(ctx,tab,job,ids){
   const endpoints=[]
   const id=await checkIdentity(ctx,job,ids)
   if(job.chat){
     const {readChat}=await import('./feige-chat.mjs')
     const result=await readChat(ctx.request,job,id,server,ui+root+'data/historyConversation')
     const after=await checkIdentity(ctx,job,ids)
     return {...result,transport:'http',before:{name:job.shop,id},after:{name:job.shop,id:after}}
   }
   for(const ep of tab.endpoints.filter(e=>selected(job,keyOf(e)))){
     endpoints.push({...ep,...await fetchReport(ctx.request,ep,job.date,id)})
   }
   await checkIdentity(ctx,job,ids)
   const checks=[]
   const find=k=>endpoints.find(e=>keyOf(e)===k)
   const eq=(label,a,b)=>{
    if(!Number.isFinite(a)||!Number.isFinite(b))return
    checks.push({label,left:a,right:b,matched:Math.abs(a-b)<0.005})
   }
   const daily=find('daily'),staff=find('staff'),hourly=find('hourly')
   if(daily&&hourly?.rows?.length===24){
    for(const [code,label] of Object.entries({shop_conv_cnt:'咨询量',shop_serv_conv_cnt:'接待会话量',sales_amt:'询单支付金额',settle_amt:'退款后销售额'})){
      if(hourly.rows.every(r=>Number.isFinite(r[code]))){
       const total=hourly.rows.reduce((sum,r)=>sum+Math.round(r[code]*100),0)/100
       eq('24小时合计与日报'+label,total,statusField(daily,code))
      }
    }
   }
   if(daily&&staff?.sums){
    eq('人工接待会话量',statusField(daily,'human_serv_conv_cnt'),staff.sums.servConvCnt)
    eq('人工询单支付金额与客服表汇总',statusField(daily,'human_sales_amt'),staff.platformTotals?.inquiryPayAmount)
    eq('人工退款后销售额与客服表汇总',statusField(daily,'human_settle_amt'),staff.platformTotals?.afterRefundSaleAmount)
    for(const k of ['servConvCnt','servUserCnt','validCommentCnt','validGoodCommentCnt','validBadCommentCnt'])eq(k,staff.sums[k],staff.platformTotals?.[k])
   }
   if(daily&&find('core'))for(const code of ['shop_serv_conv_cnt','sales_amt','settle_amt'])eq(code,statusField(daily,code),statusField(find('core'),code))
   if(staff?.rows && find('logs')?.rows){
     for(const s of staff.rows.filter(r=>r.servConvCnt>0)){
       const matches=find('logs').rows.filter(x=>x.name===s.name)
       if(matches.length===1 && staff.rows.filter(x=>x.name===s.name).length===1){
         eq('客服在线时长 '+s.name,s.staffOnlineTotalDuration,matches[0].onlineSeconds)
         eq('客服小休时长 '+s.name,s.staffNapTotalDuration,matches[0].napSeconds)
       }
     }
   }
   if(find('quality')&&find('problems'))eq('质检命中会话数',statusField(find('quality'),'quality_inspection_hit_session_cnt'),statusField(find('problems'),'total'))
   const status=endpoints.every(e=>e.status==='unavailable')?'unavailable':endpoints.every(e=>['ok','empty'].includes(e.status)&&(!e.check||e.check.status==='matched'))&&checks.every(c=>c.matched)?'ok':'partial'
   return {transport:'http',key:'feige',name:'飞鸽',path:tab.path,status,identity:{before:job.shop,after:job.shop,shopId:[...ids][0]},checks,endpoints}
}
