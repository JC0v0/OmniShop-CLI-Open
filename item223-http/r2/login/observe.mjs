// Record only business fields for the merchant pages. No complete URLs, headers,
// request bodies or arbitrary response data are exported.
import {scoreTrend} from './compass-score.mjs'
const origin='https://compass.jinritemai.com'
const base='/compass_api/shop/common/'
const account='/ecomauth/loginv1/get_account_info'
export const routes={
  daily:base+'homepage/core_index_v3',
  trade:base+'trade/core_index_v3',
  trend:base+'trade/core_trend_v3',
  experience:'/governance/compass/getTrendByVersion'
}
const fields={
  begin_date:/^\d{4}\/\d{2}\/\d{2} 00:00:00$/,end_date:/^\d{4}\/\d{2}\/\d{2} 00:00:00$/,
  date_type:/^\d{1,3}$/,activity_id:/^$/,is_activity:/^(true|false)$/,operate_type:/^\d$/,
  content_type:/^\d$/,terminal_code:/^all$/,traffic_channel:/^\d{1,3}$/,index_selected:/^[a-z][a-z0-9_]*(,[a-z][a-z0-9_]*){0,99}$/,
  trend_type:/^\d$/,trend_benchmark_type:/^\d$/,scene_identity:/^[a-z0-9_]{1,80}$/,
  module_id:/^\d{1,9}$/,page_id:/^\d{1,9}$/,exp_version:/^v\d{1,3}$/,time:/^\d{1,3}$/,login_source:/^compass$/
}
const fail=code=>{throw Error(code)}
export function safeParams(query){
  const selected={}
  for(const [key,valid] of Object.entries(fields)){
    const entries=query.getAll(key)
    if(entries.length===1 && entries[0].length<=4096 && valid.test(entries[0]))selected[key]=entries[0]
  }
  return selected
}
const midnight=date=>date.replaceAll('-','/')+' 00:00:00'
const tomorrow=date=>new Date(Date.parse(date+'T00:00:00Z')+86400000).toISOString().slice(0,10)
// Parameters observed under 全店. Custom historical ranges use the original explicit range query.
const dailyCodes='income_amt,pay_amt,settlement_amt_pay_time,pay_cnt,product_show_ucnt,product_click_ucnt,per_usr_pay_amt,pay_ucnt,rfndsuc_amt,rfndsuc_amt_pay_time,refund_amt_rate,refund_amt,refund_order_cnt,refund_order_cnt_pay_time,product_show_click_ucnt_ratio,product_click_pay_ucnt_ratio,net_income_amt,net_pay_cnt,received_return_good_amt_rate_pay_time'
const tradeCodes='income_amt,pay_amt,pay_cnt,pay_ucnt,per_usr_pay_amt,ship_amt,payin3d_pay_ship_amt_rate,net_income_amt,settlement_amt_pay_time,settlement_amt,refunded_pay_amt_pay_time,refund_pay_qc_plat_coupon_amt_pay_time,refund_pay_plat_cost_amt_pay_time,refund_amt_pay_time,rfndsuc_amt_pay_time,refund_order_cnt_pay_time,refund_amt_rate,refund_amt,rfndsuc_amt,refund_order_cnt,product_show_ucnt,product_click_ucnt,product_show_click_ucnt_ratio,product_click_pay_ucnt_ratio,product_show_pay_ucnt_ratio,gpm,product_show_cnt,product_click_cnt,product_show_click_cnt_ratio,product_click_pay_cnt_ratio,product_show_pay_cnt_ratio'
export function reportParams(kind,date){
  if(kind==='experience')return {module_id:'500229',page_id:'20906',exp_version:'v10',trend_type:'1',time:'30'}
  const day=midnight(kind==='trend'?tomorrow(date):date)
  const params={begin_date:day,end_date:day,date_type:kind==='trend'?'1':'20',activity_id:''}
  if(kind!=='daily')params.is_activity='false'
  params.operate_type='0'
  if(kind!=='daily')params.content_type='0'
  params.terminal_code='all'
  params.index_selected=kind==='daily'?dailyCodes:kind==='trade'?tradeCodes:'income_amt'
  if(kind==='trade')params.traffic_channel='1'
  if(kind==='trend')Object.assign(params,{trend_type:'1',trend_benchmark_type:'0'})
  return params
}
function amount(data){
  const rows=data?.module_data?.homepage_core_index?.compass_general_multi_index_card_value?.data
  const cell=rows?.length===1 && rows[0].income_amt?.index_value?.value
  return cell?.unit===3 && Number.isSafeInteger(cell.value)?cell.value:null
}
function score(data,date){
  return scoreTrend(data,date).score??null
}
export function trend(data){
  const g=data?.module_data?.trade_core_index_trend?.unify_chart_info
  const points=g?.axis_data?.income_amt
  if(!Array.isArray(points)||points.length!==24||g.unit_type?.income_amt!==3)return null
  const prior=g.axis_data.income_amt_last_value
  const hourly=items=>Array.isArray(items)&&items.length===24&&items.every((p,i)=>
    p.x_str===String(i).padStart(2,'0')+':00'&&(p.y==null||Number.isSafeInteger(p.y)))
  if(!hourly(points))return null
  const labels=Object.fromEntries((g.axis_config||[]).map(c=>[c.index_name,c.index_display]))
  const expected=labels.income_amt==='今日成交金额'?'昨日成交金额':labels.income_amt==='昨日成交金额'?'前日成交金额':null
  if(!expected)return null
  const compare=hourly(prior)&&g.unit_type.income_amt_last_value===3 && labels.income_amt_last_value===expected
  return {label:labels.income_amt,comparison:compare?expected:null,unit:'fen',
    rows:points.map((p,i)=>[p.x_str,p.y??null,compare?(prior[i].y??null):null])}
}
export function project(kind,data,date){
  if(kind==='experience')return score(data,date)
  if(kind==='trend')return trend(data)
  return amount(data)
}
export function eligible(kind,params,date){
  if(kind==='experience')return params.trend_type==='1' && params.exp_version==='v10'
  const day=midnight(kind==='trend'?tomorrow(date):date)
  if(params.begin_date!==day||params.end_date!==day||params.terminal_code!=='all'||params.activity_id!==''||params.operate_type!=='0')return false
  if(kind==='trend')return params.date_type==='1'&&params.index_selected==='income_amt'&&params.trend_type==='1'
  return params.date_type==='20'&&params.index_selected?.split(',').includes('income_amt')
}
