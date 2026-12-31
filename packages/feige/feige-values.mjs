// Projection boundary for Feige. Keep only operational statistics and staff report nicknames.
import {windowFor,count} from '../douyin/workbench-values.mjs'
export const compact=date=>date.replaceAll('-','')
export const invalid=reason=>({status:'unavailable',reason})
export function dayMatch(key,args,date){
 const day=compact(date)
 if(['daily','hourly','core','today','quality'].includes(key)){
   const realtime=key==='today'
   const expected=realtime?compact(new Date(Date.parse(date+'T00:00:00Z')+86400000).toISOString().slice(0,10)):day
   if(String(args.startDay)!==expected||String(args.endDay)!==expected)return false
   if(key!=='quality'&&args.is_offline!==!realtime)return false
   if(key==='hourly'||key==='daily')return String(args.listType)===(key==='hourly'?'1':'0')
   return true
 }
 if(['staff','groups','logs'].includes(key)){
   return String(args.startTime)===day&&String(args.endTime)===day&&(key==='logs'||String(args.queryType)===(key==='groups'?'2':'1'))
 }
 if(['voice','issues','problems'].includes(key))return String(args.start)===day&&String(args.end)===day
 if(key==='history'){
   const range=windowFor(date)
   return Number(args.startTime)===range.start*1000&&Number(args.endTime)===(range.end+1)*1000-1
 }
 return true
}
const number=v=>typeof v==='number'&&Number.isFinite(v)?v:typeof v==='string'&&/^-?\d+(\.\d+)?$/.test(v)?Number(v):null
const money=v=>number(v)===null?null:Number((number(v)/100).toFixed(2))
const ratio=v=>number(v)===null?null:Number((number(v)*100).toFixed(4))
const percent=v=>typeof v==='string'&&/^\d+(\.\d+)?%$/.test(v)?Number(v.slice(0,-1)):null
const round=v=>number(v)===null?null:Number(number(v).toFixed(2))
export function seconds(v){
 if(typeof v!=='string'||!v.trim())return null
 const m=v.match(/^(?:(\d+)小时)?(?:(\d+)分)?(?:(\d+(?:\.\d+)?)秒)?$/)
 return m?Number(m[1]||0)*3600+Number(m[2]||0)*60+Number(m[3]||0):null
}
const value=(code,label,v,unit='次')=>({code,label,value:v,unit})
const packet=(metrics,extra={})=>({status:metrics.some(x=>x.value!=null)?'ok':'unavailable',metrics,...extra})
const allowedName=(s,fallback)=>typeof s==='string'&&s.trim().length&&s.length<=50&&!/[\u0000-\u001f@]|\d{7,}|https?:/i.test(s)?s.trim():fallback
const fields={
 shop_conv_cnt:['店铺咨询量','次'],shop_serv_conv_cnt:['店铺接待会话量','次'],human_serv_conv_cnt:['人工接待会话量','次'],
 only_human_serv_conv_cnt:['纯人工接待会话量','次'],shop_serv_user_cnt:['店铺接待人数','人'],human_serv_user_cnt:['人工客服接待人数','人'],
 lineup_user_cnt:['店铺排队量','次'],leave_msg_cnt:['店铺留言量','次'],
 avg_expt_wel_reply_round_dur:['全天人工平均响应时长','秒'],work_expt_wel_reply_round_dur:['工作时间人工平均响应时长','秒'],
 avg_expt_fst_reply_round_dur:['全天人工首次响应时长','秒'],work_expt_fst_reply_round_dur:['工作时间人工首次响应时长','秒'],
 reply_conv_rate_3min:['全天人工3分钟回复率','%'],work_expt_reply_conv_rate_3min:['工作时间人工3分钟回复率','%'],
 unsatisfied_conv_rate:['全天店铺不满意率','%'],human_unsatisfied_conv_rate:['全天人工不满意率','%'],
 work_human_unsatisfied_conv_rate:['工作时间人工不满意率','%'],work_unsatisfied_conv_rate:['工作时间店铺不满意率','%'],
 work_avg_reply_round_dur:['工作时间平均响应时长','秒'],serve_attd_manner_conv:['服务问题会话量','次'],
 work_consult_transfer_platform_rate:['工作时间咨询转平台率','%'],ask_num:['询单人数','人'],pay_num:['支付人数','人'],
 shop_place_order_serv_u_cnt:['下单人数','人'],shop_refund_serv_u_cnt:['退款人数','人'],
 inquiry_purchase_rate:['询单转化率','%'],sales_amt:['店铺询单支付金额','元'],human_sales_amt:['人工客服询单支付金额','元'],
 settle_amt:['退款后销售额','元'],average_order_value:['客单价','元']
}
function shopMetrics(row){
 return Object.entries(fields).map(([code,[title,unit]])=>{
   const v=row?.[code]?.value
   const parse=unit==='元'?money:unit==='%'?ratio:unit==='秒'?round:count
   return value(code,title,parse(v),unit)
 })
}
const byCode=metrics=>Object.fromEntries(metrics.map(m=>[m.code,m.value]))
const staffFields={
 servConvCnt:['接待会话量','次',count],servUserCnt:['已接待人数','人',count],validCommentCnt:['有效评价数','条',count],
 validGoodCommentCnt:['有效好评数','条',count],validBadCommentCnt:['有效差评数','条',count],
 satisfyRate:['全天满意率','%',percent],workTimeSatisfyRate:['工作时间满意率','%',percent],
 avgRespDuration:['全天平均响应时长','秒',seconds],workTimeAvgRespDuration:['工作时间平均响应时长','秒',seconds],
 firstRespDuration:['全天首次响应时长','秒',seconds],workTimeFirstRespDuration:['工作时间首次响应时长','秒',seconds],
 threeMinRespRate:['全天3分钟回复率','%',percent],workTimeThreeMinRespRate:['工作时间3分钟回复率','%',percent],
 servProblemConvCnt:['问题会话量','次',count],inquiryCnt:['询单人数','人',count],orderCnt:['下单人数','人',count],
 payCnt:['支付人数','人',count],refundCnt:['退款人数','人',count],inquiryOrderRate:['询单转化率','%',percent],
 inquiryPayAmount:['客服询单支付额','元',number],refundAmount:['退款金额','元',number],afterRefundSaleAmount:['退款后销售额','元',number],
 staffOnlineTotalDuration:['在线时长','秒',seconds],staffNapTotalDuration:['小休时长','秒',seconds]
}
function staffMetrics(x){
 return Object.entries(staffFields).map(([k,[label,u,parse]])=>value(k,label,parse(x?.[k]?.fieldValue??x?.[k]),u))
}
const quality={
 quality_inspection_covered_session_cnt:'质检覆盖会话数',quality_inspection_hit_session_cnt:'质检命中会话数',quality_inspection_detection_rate:'质检检出率',
 consultation_to_platform_rate:'咨询转平台率',violation_warning_order_cnt:'违规预警单量',violation_order_cnt:'违规处置单量'
}
function indicators(cards,labels){
 return cards.filter(x=>Object.hasOwn(labels,x.index_name)).map(x=>{
   const k=x.index_name,unit=Array.isArray(labels[k])?labels[k][1]:k.endsWith('_rate')?'%':k.endsWith('order_cnt')?'单':'次'
   return value(k,Array.isArray(labels[k])?labels[k][0]:labels[k],unit==='%'?ratio(x.index_value):round(x.index_value),unit)
 })
}
function rowsPacket(rows,total,code,label){
 if(total===null||rows.length>total||total>0&&!rows.length)return invalid('count_unverified')
 return {status:total===0?'empty':rows.length===total?'ok':'partial',metrics:[value(code,label,total,'条')],total,rows}
}
export function project(key,j,date,id){
 if(!j||!([j.code,j.st,j.statusCode].some(v=>v===0))||[j.code,j.st,j.statusCode].some(v=>v!=null&&v!==0))return invalid('platform_error')
 const d=j.data
 if(key==='history'){
   const n=count(j.total),{start,end}=windowFor(date)
   if(n===null||!Array.isArray(d)||d.length>n||n>0&&!d.length)return invalid('count_unverified')
   for(const x of d){
    if(String(x.shopId)!==id)throw Error('wrong_shop')
    const t=count(x.conversationStartTime)
    if(t===null||t<start*1000||t>=(end+1)*1000)return invalid('time_unverified')
   }
   return packet([value('count','历史会话列表总条数',n,'条')],{checkedRows:d.length})
 }
 if(!d)return invalid('missing_payload')
 if(key==='daily'){
  const match=d.list?.filter(x=>String(x.date)===compact(date))??[]
  if(match.length!==1)return invalid('missing_date')
  return packet(shopMetrics(match[0]))
 }
 if(key==='hourly'){
   if(!Array.isArray(d.list)||!d.list.length)return invalid('missing_hours')
   const slots=new Set()
   const rows=d.list.map(x=>{
     const m=String(x.date).match(/^(\d\d):00 - (\d\d):00$/)
     if(!m||Number(m[1])>=24||Number(m[2])!==Number(m[1])+1||slots.has(m[1]))throw Error('invalid_hours')
     slots.add(m[1])
     return {hour:x.date,...byCode(shopMetrics(x).filter(o=>['shop_conv_cnt','shop_serv_conv_cnt','human_serv_user_cnt','lineup_user_cnt','leave_msg_cnt','sales_amt','settle_amt','ask_num','pay_num','work_expt_reply_conv_rate_3min','work_expt_wel_reply_round_dur'].includes(o.code)))}
   })
   return rowsPacket(rows,24,'hours','小时段数')
 }
 if(key==='core'||key==='today')return packet(indicators([...(d.consult_serve??[]),...(d.serve_response??[]),...(d.sale_convert??[])],fields))
 if(key==='staff'||key==='groups'){
   const total=count(d.total??j.total)
   const rows=(d.staffDataModel??[]).map((x,i)=>({
     name:allowedName(x.staffName||x.staffUserInfo?.staffNickName,key==='groups'?'分组 '+(i+1):'第'+(i+1)+'行'),
     ...byCode(staffMetrics(x))
   }))
   const out=rowsPacket(rows,total,'rows',key==='staff'?'客服记录数':'分组记录数')
   if(key==='staff'&&d.shopSumDetailModel)out.platformTotals=byCode(staffMetrics(d.shopSumDetailModel).filter(m=>m.value!==null))
   if(key==='staff'&&out.status==='ok'){
     out.sums={}
     for(const k of ['servConvCnt','servUserCnt','validCommentCnt','validGoodCommentCnt','validBadCommentCnt','inquiryPayAmount','refundAmount','afterRefundSaleAmount']){
       if(rows.every(r=>r[k]!==null))out.sums[k]=Math.round(rows.reduce((t,r)=>t+r[k],0)*100)/100
     }
   }
   return out
 }
 if(key==='logs'){
   const rows=(d.shopStaffDetailLogs??[]).map((x,i)=>({name:allowedName(x.staffNickName,'第'+(i+1)+'行'),onlineSeconds:count(x.onlineTotalTime),napSeconds:count(x.napTotalTime),offlineSeconds:count(x.offlineTotalTime)}))
   return rowsPacket(rows,count(d.total),'staffLogs','有日志的客服数')
 }
 if(key==='quality')return packet(indicators(d.indicator??[],quality))
 if(key==='problems')return packet([value('total','质检问题会话列表条数',count(j.total),'条')])
 if(key==='voice'){
   const rows=(d.voc_total_items??[]).map((x,i)=>({category:allowedName(x.voc_show_label?.voc_category_name,'分类'+(i+1)),count:count(x.current_num),percent:percent(x.current_percent)}))
   return packet([value('total','消费者问题分类总量',count(j.total),'条')],{rows})
 }
 if(key==='issues')return packet([value('total','问题对象列表总条数',count(j.total),'条')])
 if(key==='exam'){
   return packet(Object.entries({total:'考试总数',waiting:'待考试',expire:'已过期',passed:'已通过'}).map(([k,title])=>value(k,title,count(d.count?.[k]??(k==='total'?d.total:null)),'条')))
 }
 if(key==='status'){
   if(!Array.isArray(d))return invalid('missing_payload')
   const states={}
   for(const x of d){
    if(String(x.shop_id)!==id)throw Error('wrong_shop')
    const code=count(x.online_status)
    if(code!=null)states[code]=(states[code]??0)+1
   }
   return packet([value('returned','返回的客服账号数',d.length,'个')],{statusCodes:states})
 }
 if(key==='tickets'){
   const metrics=(d.taskOrderStatusConfigs??[]).map(x=>{
     const label=allowedName(x.taskOrderStatusDesc,'工单')
     return value('tickets_'+label,label+'工单',count(x.count),'单')
   })
   return packet(metrics)
 }
 if(key==='robot'){
   const flags={}
   for(const k of ['robotEnabled','assistantEnabled'])if(typeof d[k]==='boolean')flags[k]=d[k]
   return {status:Object.keys(flags).length?'ok':'unavailable',flags,metrics:[],hasPerformance:!!(d.robot||d.intelligent||d.assistance),
     ...(!d.robot&&!d.intelligent&&!d.assistance?{note:'settings_only'}:{})}
 }
 if(key==='questions'||key==='products')return packet([value('total',key==='products'?'机器人关联商品条数':'机器人问题条数',count(d.total),'条')])
 if(key==='ranking')return packet([value('rank','当前同行排名',count(d.own_rank?.rank),'名')],{basis:/^[a-z_]{1,55}$/.test(d.selected_key)?d.selected_key:null})
 if(key==='gold'){
   const period=allowedName(d.tabs?.find(t=>t.key===d.active_tab_key)?.name,null)
   const rows=(d.metric_groups??[]).flatMap(g=>(g.metrics??[]).map(m=>({metric:allowedName(m.index_display,null),display:/^[0-9.%秒分小时日 -]{1,22}$/.test(m.index_value)?m.index_value:null}))).filter(x=>x.metric&&x.display)
   return {status:rows.length?'ok':'unavailable',periodLabel:period,rows}
 }
 return invalid('unsupported')
}
