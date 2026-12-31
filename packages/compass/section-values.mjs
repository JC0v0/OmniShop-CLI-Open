// The same units have different meanings on different Compass pages.
// Retain source fields, scale money from fen exactly once, and never fill a missing value.
import {scoreTrend,scoreOverview} from './compass-score.mjs'
const root=(j,module)=>j?.data?.module_data?.[module]
const card=(j,module)=>root(j,module)?.compass_general_multi_index_card_value?.data?.[0]
const table=(j,module)=>root(j,module)?.compass_general_table_value
export function tableFor(key,j){
  if(key==='live')return table(j,'shop_live_list_room_detail')
  if(key==='card'||key==='product')return j
}
const cell=(row,k)=>row?.[k]?.index_value?.value??row?.[k]?.index_values?.value??
  row?.[k]?.[k+'_index_values']?.index_values?.value??row?.[k]?.value
function metric(value,unit){
  if(value?.unit!==unit || !Number.isFinite(value.value))return null
  if(unit===3)return Number((value.value/100).toFixed(2))
  if(unit===4)return Number((value.value*100).toFixed(4))
  return value.value
}
const fields={
 trade:{
  income_amt:['成交金额',3],pay_amt:['用户支付金额',3],pay_cnt:['成交订单数',5],pay_ucnt:['成交人数',5],
  net_income_amt:['净成交金额',3],settlement_amt_pay_time:['结算金额（支付时间）',3],
  rfndsuc_amt_pay_time:['退款成功金额（支付时间）',3],refund_order_cnt_pay_time:['退款订单数（支付时间）',5],
  refund_amt_rate:['退款率（支付时间）',4],product_show_ucnt:['商品曝光人数',5],product_click_ucnt:['商品点击人数',5]
 },
 video:{
  trans_amt:['短视频直接成交金额',3],pay_amt:['用户支付金额',3],pay_cnt:['成交订单数',5],product_show_cnt:['商品曝光次数',5],
  refund_success_amt:['退款金额',3],settle_amt:['结算金额',3],live_pay_amt:['引流直播间用户支付金额',3],
  search_pay_amt:['看后搜用户支付金额',3],lead_shop_pay_amt:['引流店铺页用户支付金额',3],ad_costed:['投放消耗',3]
 },
 search:{pay_amt:['搜索用户支付金额',3],pay_cnt:['搜索订单量',5],search_show_ucnt:['搜索曝光人数',5],
  search_click_ratio:['搜索点击率',4],search_click_pay_ucnt_ratio:['搜索点击成交率',4]},
 live:{new_pay_amt:['直播间成交金额',3],pay_amt:['直播间用户支付金额',3],pay_cnt:['直播间成交订单数',5],
  net_pay_cnt:['净成交订单数',5],watch_cnt:['直播间观看次数',5]},
 card:{pay_amt:['商品卡用户支付金额',3],pay_cnt:['商品卡成交订单数',5]},
 product:{trans_amt:['商品成交金额',3],pay_amt:['用户支付金额',3],pay_cnt:['商品成交订单数',5],
  net_trans_amt:['净成交金额',3],receive_amt:['结算金额',3],pay_refund_success_amt:['退款金额（支付时间）',3]},
 marketing:{apply_activity_cnt:['累计参与活动',5],apply_live_cnt:['累计参与直播间',5],apply_product_cnt:['累计参与商品',5],
   pay_amt:['累计用户支付金额',3],pay_cnt:['累计成交订单数',5],prod_show_cnt:['累计商品曝光次数',5]}
}
export const videoOverviewCodes=Object.keys(fields.video).join(',')
function item(code,label,unit,value){
 return {code,label,unit:({3:'元',4:'%',5:'数值',6:'分',7:'名'})[unit],value:Number.isFinite(value)?value:null}
}
function project(row,map){
 return Object.entries(map).map(([k,[label,unit]])=>item(k,label,unit,metric(cell(row,k),unit)))
}
const num=x=>Number.isFinite(x)?x:null
const valid=h=>h&&h.http===200&&h.j?.st===0
export function paged(key,hits,shopId){
 const pages=new Map()
 for(const hit of hits.filter(valid)){
  const t=tableFor(key,hit.j),page=t?.page_result
  if(!Number.isSafeInteger(page?.page_no)||!Number.isSafeInteger(page?.total)||!Number.isSafeInteger(page?.page_size)||page.page_size<=0)continue
  if(page.page_no!==Number(hit.qs.get('page_no')??1))continue
  pages.set(page.page_no,t)
 }
 if(!pages.has(1))return {status:'unavailable',reason:'no_page_total'}
 const {total,page_size:size}=pages.get(1).page_result
 const info={total,pageSize:size,pages:pages.size,required:Math.max(1,Math.ceil(total/size))}
 if(total===0 && !pages.get(1).data?.length)return {status:'empty',reason:'empty_list',pagination:info,metrics:[item('records',key==='live'?'直播场次':'商品条数',5,0)]}
 const seen=new Set(),rows=[]
 for(let i=1;i<=info.required;i++){
  const t=pages.get(i)
  if(!t||!Array.isArray(t.data)||t.page_result.total!==total||t.page_result.page_size!==size
    || t.data.length!==Math.min(size,total-(i-1)*size))return {status:'unavailable',reason:'incomplete_pages',pagination:info}
  for(const record of t.data){
   const row=record.cell_info
   if(key!=='live'){
    const entity=row?.product_info??row?.product
    const id=entity?.product_id_value?.value?.value_str
    const owner=entity?.shop_id_value?.value?.value_str
    if(owner&&owner!=='0'&&String(owner)!==shopId)throw Error('wrong_shop')
    if(!id||seen.has(id))return {status:'unavailable',reason:'unverified_product',pagination:info}
    seen.add(id)
   }
   rows.push(row)
  }
 }
 const metrics=[item('records',key==='live'?'直播场次':'商品条数',5,total)]
 for(const [code,[label,unit]] of Object.entries(fields[key])){
   const cells=rows.map(row=>cell(row,code))
   const usable=cells.filter(c=>c?.unit===unit&&Number.isSafeInteger(c.value))
   const sum=usable.length===total?usable.reduce((sum,c)=>sum+c.value,0):null
   metrics.push({...item(code,label+'（列表合计）',unit,sum===null?null:unit===3?sum/100:sum),validRows:usable.length})
 }
 return {pagination:info,metrics,status:metrics.some(m=>m.value===null)?'partial':'ok'}
}
export function audienceCounts(body){
 const rows=body?.data?.account_list
 if(!Array.isArray(rows)||rows.some(r=>!r||typeof r.is_disable!=='boolean'))return null
 return {choices:rows.length,enabled:rows.filter(r=>!r.is_disable).length}
}
export function summarizeSection(def,hits,date,id){
 const key=def.key
  const queryKeys=['begin_date','end_date','date_type','terminal_code','content_type','rank_type','a_type','page_no','page_size','account_type','category_id','industry_id','channel','product_tab','range_type','begin_date_format','index_selected','sort_field','sale_type','terminal_type','cart_type','ad_type','user_scope','module_id','page_id','exp_version','trend_type','time','index_name','operate_type','version','expVersion','needOrderInfo','needRightsInfo','tab_type','source_biz_type','sort_type','activity_id','is_activity']
 const sources=hits.map(h=>({path:h.route,http:h.http,st:Number.isInteger(h.j.st)?h.j.st:null,
   ...(h.errorKind?{errorKind:h.errorKind}:{}),
   params:Object.fromEntries([...h.qs].filter(([k,v])=>queryKeys.includes(k)&&/^[a-zA-Z0-9_,\/: .-]{0,160}$/.test(v)))}))
 const out={status:'unavailable',date:key==='marketing'?null:date,sources,metrics:[]}
 const get=n=>hits.find(h=>h.route===def.api[n]&&valid(h))?.j
 const main=get(0)
 if(!main && key!=='experience')return {...out,reason:hits.some(h=>h.j?.st===11001)?'platform_11001':hits.length?'platform_error':'no_date_match'}
 if(['product','live','card'].includes(key))return {...out,...paged(key,hits.filter(h=>h.route===def.api[0]),id)}
 let values=[]
 if(['trade','video','search'].includes(key)){
   const module=({trade:'homepage_core_index',video:'core_data_0',search:'mall_search_core_data'})[key]
   values=project(card(main,module),fields[key])
   if(key==='video'){
     const count=table(get(2),'core_data_0')?.page_result?.total
     if(Number.isSafeInteger(count))values.push(item('video_list_total','视频列表条数',5,count))
   }
   if(key==='search'){
     // Same shop, same day, same scope: the trend single point must equal the overview pay amount.
     const g=get(1)?.data?.module_data?.mall_search_core_data_trend?.unify_chart_info
     const points=g?.axis_data?.pay_amt
     const day=date.replaceAll('-','/')
     if(Array.isArray(points)&&points.length===1&&g.unit_type?.pay_amt===3&&Number.isSafeInteger(points[0]?.y)
       &&[day,day.slice(5),date].includes(points[0]?.x_str)){
       const overview=values.find(v=>v.code==='pay_amt')?.value
       if(overview!=null&&Math.round(overview*100)!==points[0].y)return {...out,reason:'search_amount_conflict'}
     }
   }
 }else if(key==='experience'){
   const trend=scoreTrend(main?.data,date)
   const overview=scoreOverview(get(1)?.data,date)
   const details=overview.details
   if(main||get(1))out.scoreDates={requested:date,trend:trend.latestDate??(trend.score!=null?date:null),overview:overview.reportedDate??null}
   if(trend.score!=null&&details&&trend.score!==details.experience_score.score)return {...out,reason:'score_conflict'}
   for(const [k,name] of Object.entries({experience_score:'商家体验分',goods_score:'商品体验分',service_score:'服务体验分',logistics_score:'物流体验分'})){
    values.push(item(k,name,6,details?.[k]?.score??(k==='experience_score'?trend.score:null)))
   }
 }else if(key==='audience'){
   const accounts=audienceCounts(main)
   if(!accounts)return {...out,reason:'invalid_account_list'}
   if(!accounts.choices)return {...out,status:'empty'}
   values=[item('choices','可选账号数',5,accounts.choices),item('enabled','可用账号数',5,accounts.enabled)]
 }else if(key==='market'){
   const rank=main.rank_map?.self_rank?.value?.value
   const rows=table(get(1),'search_shop_rank')?.data??[]
   const self=rows.filter(r=>cell(r.cell_info,'is_self')?.value===1)
   values.push(item('self_rank','本店类目排名',7,rank>0?rank:null))
   if(self.length===1){
     const info=self[0].cell_info
     const tableRank=cell(info,'rank')?.value
     if(tableRank>0&&rank>0&&tableRank!==rank)return {...out,reason:'rank_conflict'}
     values.push(...project(info,{pay_amt:['本店类目用户支付金额',3],pay_cnt:['本店类目成交订单数',5],pay_ucnt:['本店类目成交人数',5],product_show_ucnt:['本店类目商品曝光人数',5]}))
   }
 }else if(key==='marketing'){
   const r={...main.data?.[0]?.cell_info,...get(1)?.data?.[0]?.cell_info}
   const points=get(2)?.data?.[0]?.cell_info?.pay_amt?.pay_amt_chart?.chart?.axis_data?.pay_amt
   if(Array.isArray(points)&&points.length){
    const days=points.map(p=>p.x_str).filter(x=>/^\d{4}\/\d{2}\/\d{2}$/.test(x)).sort()
    if(days.length)out.range=[days[0],days.at(-1)]
    const target=points.filter(x=>x.x_str===date.replaceAll('-','/'))
    const unit=get(2)?.data?.[0]?.cell_info?.pay_amt?.pay_amt_chart?.chart?.unit_type?.pay_amt
    if(target.length===1&&unit===3&&Number.isSafeInteger(target[0].y))out.dailyPayment={date,yuan:target[0].y/100}
   }
   out.note='campaign_total'
   values=project(r,fields.marketing)
 }
 const available=values.filter(m=>m.value!==null)
 if(!available.length)return {...out,reason:'no_verified_values'}
 return {...out,status:available.length===values.length?'ok':'partial',metrics:values}
}
