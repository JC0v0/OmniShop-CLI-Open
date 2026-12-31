import {httpFailure} from '../shared/http-status.mjs'
// Parcel Center uses a shared count query for both tabs. Its return tab
// calls the range deliveryTime*, but the independent list uses returnTime*.
import {windowFor,validBody,count} from './workbench-values.mjs'
const site='https://fxg.jinritemai.com'
const pagePath='/ffa/logistics/parcelCenter'
const counters='/shopuser/power/getPackageFastTagInfo'
const types={
 'parcels.daily':{action:'0',title:'发货包裹',time:'deliveryTime',label:'发货时间',list:'/shopuser/power/getPackageList'},
 'parcels.returns':{action:'1',title:'退货包裹',time:'returnTime',label:'退货时间',list:'/shopuser/power/queryReturnPackage'}
}
const states={
 ShippedCount:'已发货',ReceivedCount:'已揽收',TransitCount:'运输中',DeliveryCount:'派送中',
 ReadyPickCount:'待取件',SignedCount:'已签收',RejectionCount:'已退回',CancelCount:'已取消'
}
const bad=reason=>({status:'unavailable',reason})
const clock=()=>new Date().toISOString()
const inRange=(args,key,range)=>count(args[key+'Start'])===range.start&&count(args[key+'End'])===range.end
export function totals(data,type){
 const total=count(data?.Total)
 if(total===null)return bad('parcel_total_missing')
 const breakdown=Object.entries(states).map(([code,title])=>({
   code,label:code==='ShippedCount'&&type.action==='1'?'已退货':title,
   value:count(data[code]),unit:'件'
 }))
 if(breakdown.some(m=>m.value===null))return bad('parcel_state_missing')
 const sum=breakdown.reduce((s,m)=>s+m.value,0)
 if(sum!==total)return bad('parcel_state_mismatch')
 return {status:total===0?'empty':'ok',stateSum:sum,
   metrics:[{code:'Total',label:'昨日'+type.title+'总数',value:total,unit:'件'},...breakdown]}
}
export function listCheck(key,args,data,range,ids){
 const t=types[key]
 if(!t||!inRange(args,t.time,range)||String(args.page)!=='1')return null
 // The initial tab can show only a warning such as imminent pickup timeout.
 if(['exceptionStatus','dealState','packageState','exceptionSubType'].some(k=>args[k]))return null
 if(['specialTag','onlyComment','immunityTrue'].some(k=>args[k]&&args[k]!=='0'))return null
 const total=count(data?.total)
 const rows=data?.list
 if(total===null || (total>0&&!Array.isArray(rows)) || (rows!=null&&!Array.isArray(rows)))return bad('invalid_list')
 const size=count(args.pageSize)
 if(!size||(rows?.length??0)!==Math.min(total,size))return bad('parcel_page_incomplete')
 for(const row of rows??[]){
   const at=count(row[t.time])
   if(at===null||at<range.start||at>range.end)return bad('unexpected_item_time')
   const id=String(row.shopId??'')
   if(!/^[1-9]\d{3,19}$/.test(id))return bad('parcel_owner_missing')
   ids.add(id)
 }
 return {total,checkedRows:rows?.length??0}
}

export async function readParcels(api,key,date,ids){
 const type=types[key],range=windowFor(date)
 const query=async(path,params)=>{
   const res=await api.get(site+path,{params,headers:{Accept:'application/json',Referer:site+pagePath},maxRedirects:0,timeout:13000})
   try{
     if(!res.ok())throw Error(httpFailure(res.status?.()))
     const j=await res.json()
     if(!validBody(j))throw Error('platform_error')
     return j.data
   }finally{await res.dispose()}
 }
 const data=totals(await query(counters,{action:type.action,deliveryTimeStart:range.start,deliveryTimeEnd:range.end}),type)
 if(!data.metrics)return data
 const args={page:1,pageSize:10,[type.time+'Start']:range.start,[type.time+'End']:range.end}
 const list=listCheck(key,args,await query(type.list,args),range,ids)
 if(!list||list.reason||list.total!==data.metrics[0].value)return bad(list?.reason??'parcel_total_mismatch')
 return {...data,period:'day',date,...range,timeField:type.label,transport:'http',action:type.action,
   statusPeriod:'snapshot',listPath:type.list,listTotal:list.total,checkedRows:list.checkedRows,asAt:clock()}
}
