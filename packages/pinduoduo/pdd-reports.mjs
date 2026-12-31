import {fail,verifyOwner} from './pdd-protocol.mjs'
import {windowFor} from '../douyin/workbench-values.mjs'

export const overviewPath='/desert/stat/mallServiceOverviewData'
const fields={
  trade:{
    payOrdrAmt:['成交金额','元'],payOrdrCnt:['成交订单数','单'],payOrdrUsrCnt:['成交买家数','人'],payOrdrAup:['客单价','元'],
    sucRfOrdrAmt1d:['成功退款金额','元'],sucRfOrdrCnt1d:['成功退款订单数','单'],mallFavCnt:['关注用户数','人'],
    payUvRto:['成交转化率','%',100],rpayUsrRtoDth:['成交老买家占比','%',100],uvCfmVal:['平均访客价值','元']
  },
  quality:{
    sucRfOrdrAmt1d:['成功退款金额','元'],sucRfOrdrCnt1d:['成功退款订单数','单'],
    rfSucRto1m:['近30日成功退款率','%',100],pltInvlOrdrRto1m:['近30日平台介入率','%',100],
    qurfOrdRto1m:['近30日品质退款率','%',100],dsptRfSucRto1m:['近30日纠纷退款率','%',100]
  },
  service:{
    in3minRplyUsrRto1d:['3分钟人工回复率','%',100],avgRplyTime1d:['平均人工响应时长','秒'],
    cfmOrdrAmt3d:['客服销售额','元',0.01],inqorUsrCnt1dRatio:['询单转化率','%',100]
  },
  score:{
    cstmrServScore:['消费者服务体验分','原值'],attiLmScore:['服务态度体验分','原值'],jcfwLmScore:['基础服务体验分','原值'],
    spLmScore:['商品服务体验分','原值'],fhLmScore:['发货服务体验分','原值'],wlLmScore:['物流服务体验分','原值']
  },
  stars:{mallStarTomms:['综合体验星级','星'],scoreRk:['综合体验排名','原值']},
  dsr:{mallUnfkUndfltRevCnt3m:['近90日评价数','条'],mallAvgAntiDescDsrctRevScrPct3m:['店铺评价分排名','原值']},
  overview:{
    consultUserCnt:['咨询人数','人'],needManuReplyConsultUserCnt:['需人工回复人数','人'],receiveUserCnt:['接待人数','人'],
    manuReplyRate3Min:['3分钟人工回复率','%',100],manuReplyRate30s:['30秒应答率','%',100],
    artificialResponseTime:['平均人工响应时长','秒'],unsatisfiedServeScoreCnt:['不满意评价数','条'],
    serveRefundCnt:['服务退款数','单'],complainCsUserCnt:['投诉人数','人']
  }
}
const staffFields={
  recv_user:['接待人数','人'],consult_user_cnt:['咨询人数','人'],inquiry_user:['询单人数','人'],
  final_group_user:['成团人数','人'],inquiry_group_rate:['询单转化率','%'],
  cs_sales_amount:['客服销售额','元',0.01],nrfnd_ordr_amt_3d:['去退销售额','元',0.01],
  reply_rate_3_min:['3分钟人工回复率','%',100],reply_30s_rate:['30秒应答率','%',100],
  avg_reply_time:['平均人工响应时长','秒'],unsatisfied_serve_score_cnt:['不满意评价数','条'],
  serve_score_cnt:['评价数','条'],complain_user_cnt:['投诉人数','人']
}
const numeric=x=>typeof x==='number'&&Number.isFinite(x)?x:
  typeof x==='string'&&/^-?\d+(?:\.\d+)?$/.test(x)&&Number.isFinite(Number(x))?Number(x):null
function value(v,scale){
  const num=numeric(v)
  if(num===null)return null
  return scale?Math.round(num*scale*1e6)/1e6:num
}
export function dated(rows,key,date){
  if(!Array.isArray(rows))return null
  const match=rows.filter(x=>x?.[key]===date)
  if(match.length>1)fail('invalid_response')
  return match[0]??null
}
function ratioState(row,code){
  if(!row)return 'no_day_row'
  if(!Object.hasOwn(row,code))return 'absent'
  if(row[code]===null)return 'null'
  const n=numeric(row[code])
  if(n===null)return 'invalid_number'
  return n<0||n>1?'out_of_range':'valid'
}
function metricNumber(code,raw){
  const n=numeric(raw)
  if(code==='cfmOrdrAmt3d'&&!Number.isSafeInteger(n))return null
  if(['inqorUsrCnt1dRatio','in3minRplyUsrRto1d','reply_rate_3_min','reply_30s_rate',
      'manuReplyRate3Min','manuReplyRate30s'].includes(code)&&n!==null&&(n<0||n>1))return null
  if(code==='inquiry_group_rate'&&n!==null&&(n<0||n>100))return null
  return n
}
function metrics(key,row){
  return Object.entries(fields[key]).map(([code,[label,unit,factor]])=>({code,label,unit,value:value(metricNumber(code,row[code]),factor)}))
}
export function shopConversion(hit,date,owner){
  if(!hit||hit.path!==overviewPath||hit.args?.startDate!==date||hit.args?.endDate!==date||hit.code)return null
  const row=hit.data
  if(row?.statDate!=null&&row.statDate!==date)fail('date_unverified')
  verifyOwner(row,owner)
  const ratio=numeric(row?.inquiryOrderTransformRate)
  if(ratio===null||ratio<0||ratio>1)return null
  return {code:'inquiryOrderTransformRate',label:'多多客服全店询单转化率',date,source:overviewPath,unit:'%',value:value(ratio,100)}
}
export function daily(key,hit,extra,date,owner){
  const d=hit?.data
  let row,fallback,conversionSources,source=hit,checks=[]
  if(key==='trade')row=dated(d?.dayList,'stateDate',date)
  if(key==='quality'||key==='service'){
    const primary=key==='quality'?d:d?.customerServiceTrendVO
    if(primary?.statDate===date)row=primary
    if(!extra?.code)fallback=dated(key==='quality'?extra?.data:extra?.data?.customerServiceTrendVOList,'statDate',date)
    if(key==='service'){
      const code='inqorUsrCnt1dRatio'
      conversionSources={daily:ratioState(row,code),trend:!extra||extra.code?'unavailable':ratioState(fallback,code)}
    }
    if(row&&fallback){
      for(const code of Object.keys(fields[key])){
        const a=metricNumber(code,row[code]),b=metricNumber(code,fallback[code])
        if(a!==null&&b!==null)checks.push({code,daily:a,trend:b,matched:a===b,
          ...(code==='cfmOrdrAmt3d'?{sourceUnit:'分'}:{})})
      }
    }
    if(!row){row=fallback;source=extra}
  }
  if(key==='stars')row=dated(d,'pt',date)
  if(key==='dsr'||key==='overview')row=dated(d?.data??d,'statDate',date)
  if(key==='overview'&&extra&&!extra.code&&extra.path===overviewPath&&
      extra.args?.startDate===date&&extra.args?.endDate===date){
    fallback=extra.data
    if(fallback?.statDate&&fallback.statDate!==date)fail('date_unverified')
    if(row&&fallback){
      for(const code of Object.keys(fields.overview)){
        const a=metricNumber(code,row[code]),b=metricNumber(code,fallback[code])
        if(a!==null&&b!==null){
          // Multi-day trend is displayed at hundredth-second precision;
          // the single-day card can report four decimal places.
          const timed=code==='artificialResponseTime'
          const same=timed?Math.round(a*100)===Math.round(b*100):a===b
          checks.push({code,trend:a,summary:b,matched:same,...(timed?{precisionSeconds:0.01,exact:a===b}:{})})
        }
      }
    }
    if(!row){row=fallback;source=extra}
  }
  if(key==='score')row=d
  if(!row||!source||source.code)fail('no_data')
  verifyOwner(row,owner)
  const items=metrics(key,row)
  if(fallback&&fallback!==row&&!extra?.code){
    verifyOwner(fallback,owner)
    for(const item of items){
      if(item.value!==null)continue
      const v=value(metricNumber(item.code,fallback[item.code]),fields[key][item.code][2])
      if(v!==null){item.value=v;item.source=extra.path}
    }
  }
  if(!items.some(m=>m.value!==null))fail('no_data')
  const isDay=key!=='score'
  const missing=items.filter(m=>m.value===null).map(m=>m.code)
  if(conversionSources){
    const conflict=checks.some(c=>c.code==='inqorUsrCnt1dRatio'&&!c.matched)
    conversionSources.selected=conflict?'conflict':conversionSources.daily==='valid'?'daily':
      conversionSources.trend==='valid'?'trend':null
  }
  return {status:items.every(m=>m.value!==null)&&checks.every(x=>x.matched)?'ok':'partial',
    source:source.path,method:source.method,http:source.http,period:isDay?'day':'latest',
    date:isDay?date:row.readyDate??null,metrics:items,checks,missing,
    ...(conversionSources?{conversionSources}:{}),
    ...(key==='overview'?{shopConversion:shopConversion(extra,date,owner)}:{})}
}
export function staff(hit,date,owner){
  const a=hit.args,{start}=windowFor(date)
  if(Number(a.starttime)!==start||Number(a.endtime)!==start)fail('date_unverified')
  const list=hit.data?.data??hit.data
  if(!Array.isArray(list))fail('invalid_response')
  verifyOwner(list,owner)
  const missingCounts={},rows=[]
  const notApplicableCounts={}
  const missingReplyByReception={zero:0,positive:0,unknown:0}
  const missingReplyReasons={}
  let total=null
  for(const r of list){
    if(typeof r?.cs_name!=='string'||!r.cs_name.trim())fail('invalid_response')
    const mapped=Object.fromEntries(Object.entries(staffFields).map(([k,[,,scale]])=>[k,value(metricNumber(k,r[k]),scale)]))
    // The platform adds a store-wide summary row with uid 999999.
    if(Number(r.uid)===999999||r.cs_name.trim()==='店铺总计'){
      if(total)fail('invalid_response')
      total={name:r.cs_name,...mapped}
      continue
    }
    if(mapped.reply_rate_3_min===null){
      const reason=ratioState(r,'reply_rate_3_min')
      missingReplyReasons[reason]=(missingReplyReasons[reason]??0)+1
      const n=mapped.recv_user
      missingReplyByReception[n===0?'zero':Number.isSafeInteger(n)&&n>0?'positive':'unknown']++
    }
    // 接待人数为 0 的客服没有可计算的 3 分钟回复率（平台返回 null），属不适用而非缺值。
    const zeroReception=mapped.recv_user===0
    for(const [code,v] of Object.entries(mapped)){
      if(v===null){
        if(code==='reply_rate_3_min'&&zeroReception){notApplicableCounts[code]=(notApplicableCounts[code]??0)+1;continue}
        missingCounts[code]=(missingCounts[code]??0)+1
      }
    }
    rows.push({name:r.cs_name,...mapped})
  }
  const hasValues=rows.some(row=>Object.keys(staffFields).some(k=>row[k]!==null))||
    total&&Object.keys(staffFields).some(k=>total[k]!==null)
  if(list.length&&!hasValues)fail('no_data')
  const missing=Object.keys(missingCounts)
  return {status:missing.length?'partial':rows.length||total?'ok':'empty',missing,missingCounts,missingReplyByReception,missingReplyReasons,period:'day',date,source:hit.path,method:hit.method,http:hit.http,
    ...(Object.keys(notApplicableCounts).length?{notApplicableCounts}:{}),
    columns:Object.fromEntries(Object.entries(staffFields).map(([k,[label,unit]])=>[k,{label,unit}])),total,rows}
}
