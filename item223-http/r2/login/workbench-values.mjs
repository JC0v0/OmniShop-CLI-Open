// Extract aggregate values only. A missing count is never equivalent to a platform zero.
export function windowFor(date){
 const start=Date.parse(date+'T00:00:00+08:00')/1000
 if(!Number.isSafeInteger(start))throw Error('invalid_request')
 return {start,end:start+86399}
}
export function count(v){
 if(typeof v==='string' && /^\d+$/.test(v))v=Number(v)
 return Number.isSafeInteger(v)&&v>=0?v:null
}
const metric=(code,label,value,unit='条')=>({code,label,value,unit})
const statusKeys={
 'orders.pending':{unpaid:'待支付',stock_up:'待发货',have_aftersale:'售后中',ship_and_logistics_delay:'超时未发货及揽收'},
 'aftersales.pending':{all_audit:'全部待审核',refund_audit:'待退款审核',return_audit:'待退货审核',return_for_receive:'退货待收货',wait_user_delivery:'等待买家发货',arbitrate_pending:'仲裁平台处理中'},
 'reviews.pending':{neutral_comment_count:'待回复中评',negative_comment_count:'待回复差评'},
 'invoices.pending':{total_wait_count:'当前待处理合计',wait_blue:'待开票',wait_red:'待红冲'}
}
const dateKeys={
 orders:['create_time_start','create_time_end','create_time','下单时间','昨日下单量'],
 aftersales:['apply_time_start','apply_time_end','apply_time','售后申请时间','昨日售后申请量'],
 reviews:['comment_time_from','comment_time_to','comment_time','评价时间','昨日订单评价数'],
 invoices:['create_time_start','create_time_end','apply_time','开票申请时间','昨日开票申请量']
}
function itemTime(v){
 if(typeof v==='string'&&/^\d{4}-\d{2}-\d{2} \d\d:\d\d:\d\d$/.test(v))return Date.parse(v.replace(' ','T')+'+08:00')/1000
 return count(v)
}
export function validBody(j){
 return !!j && (j.st===0||j.code===0||j.errno===0) && [j.st,j.code,j.errno].every(c=>c===undefined||c===0)
}
function listData(section,j){
 return section==='aftersales'?j.data?.items?.map(x=>x.after_sale_info):j.data
}
export function dailyScope(key,args,date){
 const [section,what]=key.split('.')
 const [from,to]=dateKeys[section]
 const {start,end}=windowFor(date)
 if(count(args[from])!==start||count(args[to])!==end)return false
 if(section==='aftersales'){
   if(args.after_sale_status!=='')return false
   return args.after_sale_type===(what==='returns'?'return':'')
 }
 if(section==='reviews')return String(args.status_filter??'0')==='0'
 return true
}
export function readDaily(key,args,j,date){
 const section=key.split('.')[0]
 const {start,end}=windowFor(date)
 if(!dailyScope(key,args,date))return {status:'unavailable',reason:'range_mismatch'}
 const [, ,time,label,title]=dateKeys[section]
 const total=count(j.total),first=listData(section,j)
 if(total===null || (total>0 && (!Array.isArray(first)||!first.length)) ||
    (Array.isArray(first)&&first.length>total))return {status:'unavailable',reason:'invalid_total'}
 if(first?.some(row=>{const t=itemTime(row?.[time]);return t==null||t<start||t>end}))return {status:'unavailable',reason:'unexpected_item_time'}
 return {status:total===0?'empty':'ok',period:'day',date,timeField:label,start,end,checkedRows:first?.length??0,
 metrics:[metric('total',key==='aftersales.returns'?'昨日退货退款申请量':title,total,section==='orders'?'单':'条')]}
}
export function readMetrics(key,args,j,date){
 if(!validBody(j))return {status:'unavailable',reason:'platform_error'}
 if(key.endsWith('.daily')||key==='aftersales.returns')return readDaily(key,args,j,date)
 const d=j.data
 if(!d)return {status:'unavailable',reason:'missing_body'}
 let metrics=[],scope={period:'snapshot'}
 if(key==='reviews.summary'){
   const stamp=String(d.latestDate??'')
   if(!/^\d{8}$/.test(stamp))return {status:'unavailable',reason:'missing_period'}
   scope={period:'rolling_30d',asOf:stamp.slice(0,4)+'-'+stamp.slice(4,6)+'-'+stamp.slice(6)}
   for(const [code,title] of Object.entries({positive_commnet_count_30d:'近30天好评',neutral_comment_count_30d:'近30天中评',negative_comment_count_30d:'近30天差评'})){
     metrics.push(metric(code,title,count(d[code])))
   }
   for(const [code,title] of Object.entries({positive_comment_rate:'近30天好评率',neutral_comment_rate:'近30天中评率',negative_comment_rate:'近30天差评率',detailed_comment_rate:'近30天详细评价率',order_comment_rate:'近30天订单评价率'})){
     const s=d[code]?.last_30days_value
     metrics.push(metric(code,title,typeof s==='string'&&/^\d+(\.\d+)?%$/.test(s)?Number(s.slice(0,-1)):null,'%'))
   }
 }else if(key==='invoices.list'){
   const start=count(args.create_time_start),end=count(args.create_time_end)
   if(!start||!end||start>end||!Array.isArray(d)||count(j.total)===null||d.length>j.total||(!d.length&&j.total>0))return {status:'unavailable',reason:'invalid_list'}
   if(d.some(r=>r.invoice_status!==0&&r.invoice_status!==1&&r.invoice_status_info==null))return {status:'unavailable',reason:'unknown_status'}
   scope={period:'default_window',start,end}
   metrics=[metric('total','默认时段待开票申请',count(j.total))]
 }else{
   metrics=Object.entries(statusKeys[key]??{}).map(([code,label])=>metric(code,label,count(d[code])))
 }
 return {...scope,metrics,status:!metrics.some(m=>m.value!==null)?'unavailable':metrics.every(m=>m.value!==null)?'ok':'partial'}
}
