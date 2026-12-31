import {fail,verifyOwner} from './pdd-protocol.mjs'
import {calendarDay,dayArgs} from './pdd-controls.mjs'
import {windowFor,count} from '../douyin/workbench-values.mjs'

const config={
  orders:{page:'pageNumber',list:['pageItems','orderList','list'],total:['totalItemNum','total'],tab:'全部订单',range:['groupStartTime','groupEndTime']},
  aftersales:{page:'pageNumber',list:['list'],total:['total'],range:['startCreatedTime','endCreatedTime']},
  products:{page:'page',list:['goods_list','goodsList','list'],total:['total','totalCount','total_count','totalSize','totalNum','count'],tab:'在售中'},
  reviews:{page:'pageNo',list:['data','list'],total:['totalRows','total'],range:['startTime','endTime']},
  parcels:{page:'pageNumber',list:['orderListDTO'],total:['count','total'],tab:'发货包裹',range:['shippingTimeStart','shippingTimeEnd']},
  invoices:{page:'page_no',list:['list','data','invoice_list'],total:['total','total_count','count'],tab:'待开票',range:['apply_time_start','apply_time_end']}
}
config.pending=config.invoices
const pick=(r,keys)=>keys.map(k=>r?.[k]).find(v=>v!=null)??null
const id=x=>typeof x==='string'&&x.trim()||typeof x==='number'&&Number.isSafeInteger(x)?String(x):null
const text=x=>typeof x==='string'?x:null
const yuan=x=>count(x)===null?null:Number(x)/100
const bj=t=>new Date(t*1000+28800000).toISOString().slice(0,-1)+'+08:00'
function seconds(x){
  const n=count(x)
  if(n!==null)return n>=1e12?Math.floor(n/1000):n
  if(typeof x==='string'&&/^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(x)){
    const time=Date.parse(x.replace(' ','T')+'+08:00')
    if(Number.isFinite(time))return time/1000
  }
  return null
}
function show(key,r,t){
  const orderId=id(pick(r,['orderSn','order_sn','orderId','order_id']))
  const goodsId=id(pick(r,['goodsId','goods_id'])),goodsName=text(pick(r,['goodsName','goods_name','title']))
  const time=t==null?null:bj(t)
  switch(key){
    case 'products':return {goodsId:goodsId??id(r.id),goodsName,quantity:count(pick(r,['quantity','total_quantity','totalQuantity','stock','total_stock'])),
      soldQuantity:count(r.sold_quantity??r.soldQuantity)}
    case 'reviews':return {reviewId:id(r.reviewId),orderId,goodsId,goodsName,time,rating:r.descScore??null,comment:text(r.comment),reply:text(r.reply)}
    case 'pending':
    case 'invoices':return {applicationId:id(r.serial_no),orderId,time,invoiceAmountYuan:yuan(r.invoice_amount)}
    case 'aftersales':return {aftersaleId:id(pick(r,['afterSalesId','after_sales_id','id','afterSaleId'])),orderId,goodsId,goodsName,
      time,type:r.afterSalesType??r.after_sales_type??null,typeName:text(r.afterSalesTypeName??r.after_sales_type_name),
      status:r.afterSalesStatus??r.after_sales_status??null,statusName:text(r.afterSalesTitle??r.after_sales_title),
      reasonCode:r.afterSalesReasonCode??r.after_sales_reason_code??null,reason:text(r.afterSalesReasonDesc??r.after_sales_reason_desc??r.questionDesc),
      requestedRefundYuan:yuan(r.refundAmount??r.refund_amount)}
    case 'orders':return {orderId,time,status:r.orderStatus??r.order_status??null,orderAmountYuan:yuan(r.orderAmount??r.order_amount),
      payAmountYuan:yuan(r.payAmount??r.pay_amount)}
    case 'parcels':return {orderId,time,trackingNumber:id(pick(r,['trackNo','trackingNumber','track_no','tracking_number'])),
      carrier:text(pick(r,['shipName','shippingName','ship_name','shipping_name']))}
  }
}
const rawTime={
  // The all-orders page filters by order placement, including unpaid rows.
  orders:['order_time','orderTime','groupTime','group_time'],reviews:['createTime'],aftersales:['createdAt','created_at','createdTime','created_time','recreatedTime','applyTime'],
  invoices:['apply_time'],pending:['apply_time'],parcels:['shippingTime','shipping_time'],products:[]
}
function identifier(key,row){
  if(key==='parcels')return row.orderId&&row.trackingNumber&&row.orderId+'/'+row.trackingNumber
  return row[{products:'goodsId',reviews:'reviewId',aftersales:'aftersaleId',orders:'orderId',invoices:'applicationId',pending:'applicationId'}[key]]
}
function constrained(x){
  return x!=null&&x!==false&&String(x)!==''&&String(x)!=='0'&&String(x)!=='-1'
}
export function filterOk(key,a,n,date){
  const c=config[key]
  if(Number(a[c.page])!==n)return false
  if(['keywords','keyword','searchText','goodsIds','goods_id_list','goods_name','orderSn','order_sn','serial_no',
    'orderSnList','batchSearchList','afterSalesStatusList','afterSalesType','quickSearchType','quickFilter','descScore','replyStatus',
    'pictureStatus','appendStatus','videoStatus','trackingNumber','trackNo','exceptionStatus','packStatus','orderType','afterSaleType',
    'mallRemarkStatus','mallRemarkTag','goodsId','queryType','sold_out'].some(k=>constrained(a[k])))return false
  if(key==='products')return a.is_onsale===1&&a.sold_out===0&&a.pre_sale_type===4&&a.shipment_time_type===3
  if(key==='orders'){
    // Ignore the single-row count request and any list narrowed by extra filters.
    if(![0,'0'].includes(a.orderType)||!(count(a.pageSize)>1))return false
    if(a.afterSaleType!=null&&![0,'0'].includes(a.afterSaleType))return false
    if([a.remarkStatus,a.urgeShippingStatus].some(v=>v!=null&&![-1,'-1'].includes(v)))return false
    if(a.hideRegionBlackDelayShipping!=null&&a.hideRegionBlackDelayShipping!==false)return false
    if(a.mobile!=null&&a.mobile!==''||constrained(a.goodsName))return false
  }
  if(['invoices','pending'].includes(key)){
    if(a.invoice_display_status==null||Number(a.invoice_display_status)!==0||constrained(a.subsidy_type))return false
    if(key==='pending'){
      const start=count(a.apply_time_start),end=count(a.apply_time_end)
      return start!==null&&end!==null&&start>=1e9&&end<1e10&&start<=end&&
        (start+28800)%86400===0&&(end+28801)%86400===0
    }
  }
  if(key==='parcels'){
    const {start,end}=windowFor(date)
    return Math.abs(Number(a.shippingTimeStart)-start)<=60&&Math.abs(Number(a.shippingTimeEnd)-end)<=60
  }
  return dayArgs(a,...c.range,date)
}
export function readPage(key,hit,num,date,owner){
  const c=config[key],a=hit.args,d=hit.data
  if(hit.method!=='POST'||!filterOk(key,a,num,date))fail('filter_unverified')
  verifyOwner(d,owner)
  if(key==='orders'||key==='products'){
    const echoed=d?.[c.page]
    if(echoed!=null&&count(echoed)!==num)fail('page_changed')
  }
  const total=count(pick(d,c.total))
  const raw=pick(d,c.list)??(total===0?[]:null)
  const capacity=count(a.pageSize??a.size??a.page_size)
  if(!Array.isArray(raw)||!capacity||capacity>500||raw.length>capacity||total===null)fail('list_incomplete')
  if(raw.length!==Math.max(0,Math.min(capacity,total-(num-1)*capacity)))fail('list_incomplete')
  verifyOwner(raw,owner)
  return {total,raw,capacity}
}
// The day is based on application time, not the refund completion timestamp.
// Only a complete unfiltered list can be used to derive the total locally.
export function returnCount(hits,date,owner){
  const {start,end}=windowFor(date)
  const seen=new Set(),byStatus=new Map()
  let countReturns=0,total
  for(const [i,hit] of hits.entries()){
    const part=readPage('aftersales',hit,i+1,date,owner)
    if(i&&part.total!==total)fail('page_changed')
    total=part.total
    for(const r of part.raw){
      const row=show('aftersales',r,null),key=row.aftersaleId
      const t=seconds(pick(r,rawTime.aftersales))
      const kind=count(row.type)
      if(!key||seen.has(key)||kind===null)fail('list_incomplete')
      if(t===null||t<start||t>end)fail('date_unverified')
      seen.add(key)
      const label=row.typeName
      if(label&&(kind===2)!==['退货退款','退款退货'].includes(label.trim()))fail('filter_unverified')
      if(kind===2){
        countReturns++
        const status=count(row.status)
        byStatus.set(status,(byStatus.get(status)??0)+1)
      }
    }
  }
  if(total!==seen.size)fail('list_incomplete')
  return {status:countReturns?'ok':'empty',date,period:'day',basis:'申请时间',afterSalesType:2,
    scanned:total,total:countReturns,byStatus:Array.from(byStatus,([status,count])=>({status,count})),
    pages:hits.length,source:hits[0].path,http:hits[0].http,method:'POST',
    metrics:[{code:'return_applications',label:'退货退款申请数',unit:'笔',value:countReturns}]}
}
export function listResult(key,hits,job,owner){
  const {date,limit}=job
  const rows=[],seen=new Set(),a=hits[0].args
  const {start,end}=key==='pending'?{start:count(a.apply_time_start),end:count(a.apply_time_end)}:windowFor(date)
  let expected,scanned=0,excluded=0,duplicates=0,missing=0
  for(const [i,hit] of hits.entries()){
    const {total,raw,capacity}=readPage(key,hit,i+1,date,owner)
    if(!expected)expected={total,capacity}
    if(expected.total!==total||capacity!==expected.capacity)fail('page_changed')
    if(key==='pending'&&(start!==count(hit.args.apply_time_start)||end!==count(hit.args.apply_time_end)))fail('page_changed')
    if(key==='parcels'&&(a.shippingTimeStart!==hit.args.shippingTimeStart||a.shippingTimeEnd!==hit.args.shippingTimeEnd))fail('page_changed')
    for(const r of raw){
      scanned++
      const t=seconds(pick(r,rawTime[key]))
      if(key!=='products'){
        if(t===null){missing++;continue}
        if(key==='parcels'){
          if(t<a.shippingTimeStart||t>a.shippingTimeEnd)fail('date_unverified')
          if(t<start||t>end){excluded++;continue}
        }else if(t<start||t>end)fail('date_unverified')
      }
      const row=show(key,r,t),identifierKey=identifier(key,row)
      if(!identifierKey){missing++;continue}
      if(seen.has(identifierKey)){duplicates++;continue}
      seen.add(identifierKey)
      if(rows.length<limit)rows.push(row)
    }
  }
  const parcel=key==='parcels'
  const fullScan=scanned===expected.total
  const coverage=parcel?{start:Number(a.shippingTimeStart),end:Number(a.shippingTimeEnd),
    requestedStart:start,requestedEndExclusive:end+1,fullScan,complete:fullScan&&!duplicates&&!missing&&
    a.shippingTimeStart<=start&&a.shippingTimeEnd>=end&&end<Date.now()/1000}:undefined
  const good=parcel?coverage.complete:!duplicates&&!missing
  const total=good?(parcel?seen.size:expected.total):null
  const truncated=!fullScan||seen.size>limit
  return {status:!good||truncated?'partial':total===0?'empty':'ok',total,rows,scanned,duplicates,excluded,missing,
    pages:hits.length,truncated,timeCoverage:coverage,period:key==='products'?'snapshot':key==='pending'?'default_window':'day',
    date:key==='products'||key==='pending'?null:date,
    ...(key==='pending'?{start:calendarDay(start),end:calendarDay(end)}:{}),
    method:hits[0].method,http:hits[0].http,source:hits[0].path}
}

// Ordinary pending applications already include their billing details.
// The national-subsidy confirmation modal is not a generic detail page.
export function invoiceDetail(hits,job,owner){
  const summary=listResult('invoices',hits,{...job,limit:100000},owner)
  if(summary.status==='partial')fail('list_incomplete')
  const entries=[]
  for(const hit of hits){
    for(const r of pick(hit.data,config.invoices.list)??[]){
      if(id(r.order_sn)!==job.orderId)continue
      const deadline=seconds(r.promise_invoicing_time)
      entries.push({...show('invoices',r,seconds(r.apply_time)),displayStatus:'待开票',rawStatus:r.status??null,
        title:text(r.letterhead),taxNumber:text(r.payer_register_no),invoiceKind:r.invoice_kind??null,
        invoiceType:r.invoice_type??null,businessType:r.business_type??null,invoiceWay:r.invoice_way??null,
        deadline:deadline>0?bj(deadline):null,orderStatus:r.order_status??null,
        afterSalesStatus:r.after_sales_status??null,goodsName:text(r.goods_name),spec:text(r.spec),
        quantity:count(r.goods_number),otherInfo:text(r.other_info)})
    }
  }
  if(!entries.length)fail('invoice_not_found')
  return {source:hits[0].path,sourceType:'pending_application_row',verified:true,
    complete:entries.every(r=>r.invoiceAmountYuan!==null&&r.title&&r.applicationId&&r.time),
    applications:entries,pages:hits.length}
}
