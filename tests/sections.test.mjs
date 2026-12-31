import assert from 'node:assert/strict'
import {sections,dateMatches} from '../packages/compass/section-routes.mjs'
import {paged,summarizeSection} from '../packages/compass/section-values.mjs'
import {publicQuery} from '../packages/compass/section-http.mjs'
import {selectedSections,collectSections,sectionArgs} from '../packages/compass/sections.mjs'
import {selectEndpoints} from '../packages/compass/section-endpoints.mjs'
const date='2026-12-27'
const trendArgs=sectionArgs(sections[0].endpoints.find(e=>e.id==='trade.trend'),date)
assert.equal(trendArgs.trend_type,'1')
assert.equal(trendArgs.trend_benchmark_type,'1')
assert.equal(trendArgs.date_type,'20')
const cardArgs=sectionArgs(sections.find(s=>s.key==='card').endpoints[0],date)
assert.equal(cardArgs.date_type,'21')
assert.equal(cardArgs.begin_date,'2026/12/21 00:00:00')
assert.equal(cardArgs.end_date,'2026/12/27 00:00:00')
assert.equal(cardArgs.only_abnormal,false)
assert.equal(dateMatches('card',new URLSearchParams(Object.entries(cardArgs).map(([k,v])=>[k,String(v)])),date),true)
const calls=[]
const sample={apply_activity_cnt:3,apply_live_cnt:0,apply_product_cnt:28}
const apiStub={async get(url,{params}){
 calls.push({url,params})
 const cell_info=Object.fromEntries(Object.entries(sample).map(([k,value])=>[k,{index_values:{value:{unit:5,value}}}]))
 const body=url.endsWith('participate_trend')?{st:0,BaseResp:{StatusCode:40002}}:{st:0,data:[{cell_info}]}
 return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),json:async()=>body,dispose:async()=>{}}
}}
const query=async(selection,id='1234',marketCategories={})=>(await collectSections({api:apiStub,date,id,selection,marketCategories}))[0]
assert.equal((await query(['marketing.participation'])).status,'ok')
delete sample.apply_live_cnt
assert.equal((await query(['marketing.participation'])).status,'partial')
const failedTrend=(await query(['marketing.trend'])).endpoints[0]
assert.equal(failedTrend.reason,'platform_error')
assert.equal(failedTrend.st,40002)
assert.deepEqual(calls.at(-1).params,{index_name:'pay_amt'})
const searchDef=sections.find(s=>s.key==='search')
const searchEp=searchDef.endpoints.find(e=>e.id==='search.trend')
const searchParams=sectionArgs(searchEp,date)
assert.equal(searchParams.index_name,'pay_amt')
assert.equal(searchParams.trend_type,'pay_amt')
assert.equal(searchParams.operate_type,0)
assert.equal(searchParams.version,'1')
assert.equal(sectionArgs(searchDef.endpoints.find(e=>e.id==='search.overview'),date).operate_type,0)
const searchOptimizeArgs=sectionArgs(searchDef.endpoints.find(e=>e.id==='search.optimize'),date)
assert.deepEqual([searchOptimizeArgs.tab_type,searchOptimizeArgs.source_biz_type,searchOptimizeArgs.sort_type,
 searchOptimizeArgs.activity_id,searchOptimizeArgs.is_activity],[2,1,1,'','false'])
function searchSeries(points,unit=3){
 const chart={axis_data:{pay_amt:points},unit_type:{pay_amt:unit}}
 const j={st:0,data:{module_data:{mall_search_core_data_trend:{unify_chart_info:chart}}}}
 return selectEndpoints(searchDef,[{route:searchEp.path,http:200,j}],{date,sources:[]},[searchEp.id],date).endpoints[0]
}
assert.equal(searchSeries([{x_str:'12/27',y:0}]).value.series[0][1],0)
assert.equal(searchSeries([{x_str:'2026/12/27',y:12345}]).value.series[0][1],123.45)
assert.equal(searchSeries([{x_str:'12/26',y:100}]).status,'unavailable')
assert.equal(searchSeries([{x_str:'12/27',y:null}]).reason,'invalid_amount')
assert.equal(searchSeries([{x_str:'12/27',y:1}],5).status,'unavailable')
assert.equal(searchSeries([{x_str:'12/27',y:1},{x_str:'12/27',y:2}]).status,'unavailable')
const searchCell=(unit,value)=>({index_value:{value:{unit,value}}})
const searchOverviewResult=row=>summarizeSection(searchDef,[{route:searchDef.api[0],http:200,qs:new URLSearchParams(),
  j:{st:0,data:{module_data:{mall_search_core_data:{compass_general_multi_index_card_value:{data:[row]}}}}}}],date,'1234')
const searchZero={pay_amt:searchCell(3,0),pay_cnt:searchCell(5,0),search_show_ucnt:searchCell(5,0),
  search_click_ratio:searchCell(4,0),search_click_pay_ucnt_ratio:searchCell(4,0)}
const searchZeroResult=searchOverviewResult(searchZero)
assert.equal(searchZeroResult.status,'ok')
assert.equal(searchZeroResult.metrics.find(m=>m.code==='pay_amt').value,0)
assert.equal(searchZeroResult.metrics.find(m=>m.code==='search_click_ratio').value,0)
const searchBadUnit=searchOverviewResult({...searchZero,pay_amt:searchCell(5,12345),pay_cnt:searchCell(4,3)})
assert.equal(searchBadUnit.status,'partial')
assert.equal(searchBadUnit.metrics.find(m=>m.code==='pay_amt').value,null)
assert.equal(searchBadUnit.metrics.find(m=>m.code==='pay_cnt').value,null)
const {pay_cnt:droppedSearchField,...searchMissing}=searchZero
assert.ok(droppedSearchField&&searchOverviewResult(searchMissing).metrics.find(m=>m.code==='pay_cnt').value===null)
const optimizeEp=searchDef.endpoints.find(ep=>ep.id==='search.optimize')
const optimize=(total,rows,page=1,size)=>selectEndpoints(searchDef,[
  {route:optimizeEp.path,http:200,j:{st:0,data:{page_result:{total,page_no:page,page_size:size},product_list:rows}}}
],{date,sources:[]},[optimizeEp.id],date).endpoints[0]
assert.equal(optimize(0,[]).status,'empty')
assert.equal(optimize(5,[]).reason,'count_unverified')
assert.equal(optimize(0,[{}]).reason,'count_unverified')
assert.equal(optimize(5,[{}],2).reason,'wrong_page')
assert.equal(optimize(5,[{}]).value.total,5)
assert.equal(optimize(null,[{}]).reason,'missing_total')
assert.equal(optimize(15,new Array(10).fill({}),1,10).status,'ok')
assert.equal(optimize(15,new Array(9).fill({}),1,10).reason,'count_unverified')
assert.equal(optimize(15,new Array(11).fill({}),1,10).reason,'count_unverified')
assert.equal(optimize(5,new Array(5).fill({}),1,10).status,'ok')
assert.equal(optimize(5,[{}]).value.pageSize,null)
assert.deepEqual(optimize(5,[{}]).value.range,{begin:date,end:date})
const searchAmount=(overviewYuan,trendFen)=>{
  const row={...searchZero,pay_amt:searchCell(3,Math.round(overviewYuan*100))}
  const chart={axis_data:{pay_amt:[{x_str:date.replaceAll('-','/').slice(5),y:trendFen}]},unit_type:{pay_amt:3}}
  const hits=[
    {route:searchDef.api[0],http:200,qs:new URLSearchParams(),j:{st:0,data:{module_data:{mall_search_core_data:{compass_general_multi_index_card_value:{data:[row]}}}}}},
    {route:searchDef.api[1],http:200,qs:new URLSearchParams(),j:{st:0,data:{module_data:{mall_search_core_data_trend:{unify_chart_info:chart}}}}}
  ]
  const result=summarizeSection(searchDef,hits,date,'1234')
  return {result,items:selectEndpoints(searchDef,hits,result,['search.overview','search.trend'],date).endpoints}
}
const searchConsistent=searchAmount(31.04,3104)
assert.equal(searchConsistent.result.status,'ok')
assert.deepEqual(searchConsistent.items.map(x=>x.status),['ok','ok'])
const searchAmountConflict=searchAmount(31.04,3105)
assert.equal(searchAmountConflict.result.reason,'search_amount_conflict')
assert.ok(searchAmountConflict.items.every(x=>x.status==='unavailable'&&x.reason==='search_amount_conflict'))
const videoDef=sections.find(s=>s.key==='video')
const videoEp=videoDef.endpoints.find(e=>e.id==='video.overview')
const codes=sectionArgs(videoEp,date).index_selected.split(',')
assert.equal(new Set(codes).size,10)
const videoRow=Object.fromEntries(codes.map(k=>[k,{index_value:{value:{unit:k.endsWith('_cnt')?5:3,value:0}}}]))
const videoCard={core_data_0:{compass_general_multi_index_card_value:{data:[videoRow]}}}
const videoResult=()=>summarizeSection(videoDef,[{route:videoEp.path,http:200,qs:new URLSearchParams(),j:{st:0,data:{module_data:videoCard}}}],date,'1234')
assert.equal(videoResult().status,'ok')
for(const k of ['trans_amt','settle_amt','ad_costed'])assert.ok(Reflect.deleteProperty(videoRow,k))
assert.equal(videoResult().status,'partial')
assert.deepEqual(videoResult().metrics.filter(m=>m.value===null).map(m=>m.code),['trans_amt','settle_amt','ad_costed'])
const listArgs=id=>sectionArgs(sections.flatMap(s=>s.endpoints).find(e=>e.id===id),date)
const productArgs=listArgs('product.list')
assert.equal(productArgs.sale_type,1)
assert.equal(productArgs.terminal_type,0)
assert.equal(productArgs.sort_field,'trans_amt')
assert.ok(productArgs.index_selected.split(',').includes('pay_refund_success_amt'))
assert.equal(listArgs('marketing.activities').sort_field,'project_start_time')
const videoArgs=listArgs('video.list')
assert.deepEqual([videoArgs.account_type,videoArgs.cart_type,videoArgs.ad_type,videoArgs.sort_field],[1,0,0,'watch_cnt'])
const videoList=(total,data)=>{
 const table={page_result:{total,page_no:1},data}
 const j={st:0,data:{module_data:{core_data_0:{compass_general_table_value:table}}}}
 const route=videoDef.endpoints.find(ep=>ep.id==='video.list').path
 return selectEndpoints(videoDef,[{route,http:200,j}],{date,sources:[]},['video.list'],date).endpoints[0]
}
assert.equal(videoList(0,[]).status,'empty')
assert.equal(videoList(1,[]).reason,'count_unverified')
assert.equal(videoList(null,[]).reason,'missing_total')
assert.equal(videoList(0,[{}]).reason,'count_unverified')
const itemRow={cell_info:{lead_shop_pay_amt:{index_values:{value:{unit:3,value:1234}}},watch_cnt:{index_values:{value:{unit:5,value:0}}},video_title:'hidden'}}
assert.deepEqual(videoList(1,[itemRow]).value.rows,[{lead_shop_pay_amt:{unit:'元',value:12.34},watch_cnt:{unit:'数值',value:0}}])
calls.length=0
assert.equal((await query(['market.range'])).reason,'market_category_required')
assert.equal(calls.length,0)
const categories={'1234':{industry_id:'42',category_id:'123456'}}
assert.equal((await query(['market.range'],'5678',categories)).reason,'market_category_required')
assert.equal((await query(['market.range'],'1234',{'1234':{industry_id:'42',category_id:'bad'}})).reason,'market_category_required')
assert.equal(calls.length,0)
await query(['market.ranking','market.range'],'1234',categories)
assert.equal(calls.length,3)
assert.ok(calls.every(({params:p})=>p.category_id==='123456'&&p.industry_id==='42'&&p.page_size===20))
assert.deepEqual(sections.map(s=>s.name),'交易 直播 短视频 商品卡 搜索 商品 营销 体验 人群 市场'.split(' '))
assert.equal(new Set(sections.map(s=>s.path)).size,10)
assert.ok(sections.every(s=>s.path.startsWith('/shop/')&&!s.api.some(p=>p.includes('/homepage/'))))
assert.equal(selectedSections({section:'all',selection:null}).length,10)
assert.equal(selectedSections({selection:['all']}).length,10)
assert.deepEqual(selectedSections({selection:['trade','trade.terminals','search.overview']}).map(s=>s.key),['trade','search'])
assert.deepEqual(selectedSections({section:'product'}).map(s=>s.key),['product'])
assert.equal(selectedSections({selection:['homepage']}).length,0)
assert.equal(new Set(sections.flatMap(s=>s.endpoints.map(e=>e.id))).size,26)
for(const s of sections)for(const endpoint of s.endpoints){
  assert.equal(endpoint.id.split('.')[0],s.key)
  assert.equal(selectedSections({selection:[endpoint.id]}).length,1)
  const missing=selectEndpoints(s,[],{sources:[],status:'ok',date,metrics:[{code:'other'}]},[endpoint.id],date)
  assert.equal(missing.status,'unavailable')
  assert.equal(missing.endpoints[0].reason,'not_observed')
  assert.equal(missing.metrics,undefined)
}
const audience=sections.find(s=>s.key==='audience')
const selected=selectEndpoints(audience,[{route:audience.api[0],http:200,j:{st:0,data:{account_list:[{is_disable:false,nick_name:'hidden'}]}}}],
  {status:'ok',sources:[],date},['audience.accounts'],date)
assert.deepEqual(selected.endpoints[0].value,{choices:1,enabled:1})
assert.ok(!JSON.stringify(selected).includes('hidden'))
const market=sections.find(s=>s.key==='market')
const checkRange=extra_value=>selectEndpoints(market,[{route:market.api[2],http:200,j:{st:0,range_list:{pay_amt:[{index_values:{extra_value}}]}}}],
  {sources:[],date},['market.range'],date).endpoints[0]
assert.equal(checkRange({lower:{unit:0,value:0},upper:{unit:0,value:10}}).value.bands[0].lower.raw,0)
assert.equal(checkRange({lower:{unit:0,value:1}}).status,'unavailable')
assert.deepEqual(audience.endpoints.map(e=>e.id),['audience.accounts'])
assert.equal(selectedSections({selection:['video.authors']})[0].key,'video')
for(const id of ['creator','creator.overview','creator.search','creator.audience','creator.keywords','audience.core']){
  assert.deepEqual(selectedSections({selection:[id]}),[])
}
const qs=new URLSearchParams({date_type:'20',begin_date:'2026/12/27 00:00:00',end_date:'2026/12/27 00:00:00',extra:'ignore',signature:'ignore'})
assert.equal(dateMatches('video',qs,date),true)
assert.equal(dateMatches('trade',qs,'2026-12-26'),false)
assert.equal(dateMatches('search',qs,date),true)
assert.equal(dateMatches('card',qs,date),false)
const sevenDay=new URLSearchParams({date_type:'21',begin_date:'2026/12/21 00:00:00',end_date:'2026/12/27 00:00:00'})
assert.equal(dateMatches('search',sevenDay,date),false)
assert.equal(publicQuery(qs).signature,undefined)
const crowd=new URLSearchParams({date_type:'2',begin_date:'1798329600'})
assert.equal(dateMatches('audience',crowd,date),false)
crowd.set('user_scope','pay')
assert.equal(dateMatches('audience',crowd,date),true)
assert.equal(dateMatches('audience',crowd,'2026-12-28'),false)
assert.deepEqual(new URLSearchParams(listArgs('audience.accounts')).get('user_scope'),'pay')
for(const [list,status,expected] of [
  [null,'unavailable'],[[],'empty'],[[{is_disable:'false'}],'unavailable'],
  [[{is_disable:true},{is_disable:true},{is_disable:true}],'ok',{choices:3,enabled:0}],
  [[{is_disable:true},{is_disable:false},{is_disable:false}],'ok',{choices:3,enabled:2}]
]){
 const response={st:0,data:{account_list:list}}
 const api={get:async(url,{params})=>{
   assert.equal(url,'https://compass.jinritemai.com'+audience.api[0])
   assert.equal(params.user_scope,'pay')
   return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),json:async()=>response,dispose:async()=>{}}
 }}
 const [section]=await collectSections({date,id:'1234',selection:['audience.accounts'],api})
 assert.equal(section.sources[0].params.user_scope,'pay')
 assert.equal(section.endpoints[0].status,status)
 if(expected)assert.deepEqual(section.endpoints[0].value,expected)
}
const expDef=sections.find(s=>s.key==='experience')
// The same period and score rules apply to both section and endpoint reads.
const experienceRows=(points,overview)=>{
 const hits=[{experience_score:points},overview].map((data,index)=>({
   route:expDef.api[index],http:200,qs:new URLSearchParams(),j:{st:0,data}
 }))
 const result=summarizeSection(expDef,hits,date,'1234')
 return {result,items:selectEndpoints(expDef,hits,result,['experience.trend','experience.overview'],date).endpoints}
}
const overviewFor=(done_date,score)=>({has_data:true,done_info:{done_date},formal_score_info:{experience_score:{score}}})
for(const raw of [20261227,'20261227','2026/12/27','2026-12-27']){
 const {result,items}=experienceRows([{date:raw,score:0}],overviewFor(raw,0))
 assert.equal(result.metrics[0].value,0)
 assert.deepEqual(items.map(x=>x.status),['ok','ok'])
 assert.equal(items[1].value.date,'20261227')
}
const previous=experienceRows([{date:'20261226',score:88},{date:'20260231',score:98}],overviewFor('2026-12-26',87))
assert.equal(previous.items[0].latestDate,'2026-12-26')
assert.equal(previous.items[1].reportedDate,'2026-12-26')
assert.ok(previous.items.every(x=>x.status==='unavailable'&&!('value' in x)))
assert.equal(previous.result.metrics.length,0)
const conflict=experienceRows([{date,score:83}],overviewFor('20261227',85))
assert.ok(conflict.items.every(x=>x.reason==='score_conflict'&&!('value' in x)))
const badScore=experienceRows([{date,score:0},{date,score:10}],overviewFor('20261227',null))
assert.deepEqual(badScore.items.map(x=>x.reason),['duplicate_score_date','invalid_score'])
const noScore=experienceRows({}, {...overviewFor(date,88),has_data:false})
assert.equal(noScore.items[0].reason,'unexpected_schema')
assert.equal(noScore.items[1].reason,'no_score_data')
assert.equal(noScore.result.metrics.length,0)
for(const [hint,kind] of [['数据未产出','data_not_ready'],['无权限访问','permission_denied'],['请求过于频繁','rate_limited']]){
 let requested=0
  const checkApi={get:async url=>{
   if(url.includes('/config_center/data_range_v2'))return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),
     json:async()=>({st:0,data:{max_date:1893456000}}),dispose:async()=>{}}
   requested++
   return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),
     json:async()=>({st:0,BaseResp:{StatusCode:621100702,StatusMessage:hint+' private-marker'}}),dispose:async()=>{}}
 }}
 const [section]=await collectSections({api:checkApi,id:'1234',date,selection:['search.overview','search.trend'],verifySection:async()=>{}})
 assert.ok(!JSON.stringify(section).includes('private-marker'))
 if(kind==='data_not_ready'){
   assert.equal(section.endpoints[0].errorKind,kind)
   assert.equal(section.endpoints[0].st,621100702)
 }else{
   assert.equal(requested,1)
   assert.equal(section.reason,kind)
  assert.equal(section.stoppedAt,'search.overview')
 }
}
let rangeCalls=0, endpointCalls=0
const behindApi={get:async url=>{
 if(url.includes('/config_center/data_range_v2')){
  rangeCalls++
  return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),
    json:async()=>({st:0,data:{max_date:Math.floor(Date.parse('2026-12-26T00:00:00Z')/1000)}}),dispose:async()=>{}}
 }
 endpointCalls++
 return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),json:async()=>({st:0}),dispose:async()=>{}}
}}
const [blocked]=await collectSections({api:behindApi,id:'1234',date,selection:['search.overview'],verifySection:async()=>{}})
assert.equal(rangeCalls,1)
assert.equal(endpointCalls,0)
assert.equal(blocked.status,'unavailable')
assert.equal(blocked.reason,'data_not_ready')
assert.equal(blocked.maxDate,'2026-12-26')
assert.equal(blocked.endpoints[0].reason,'data_not_ready')
let tradeFpParams=null
const fpApi={get:async(url,o)=>{
 if(url.endsWith('core_index_v3')){tradeFpParams=o.params
  return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),json:async()=>({st:0,data:{}}),dispose:async()=>{}}}
 throw Error('unexpected '+url)
}}
await collectSections({api:fpApi,id:'1234',date,selection:['trade.overview'],fingerprint:{verifyFp:'verify_x',fp:'verify_x'}})
assert.equal(tradeFpParams.verifyFp,'verify_x')
assert.equal(tradeFpParams.fp,'verify_x')
assert.ok(/^\d{12}$/.test(tradeFpParams._lid))
const rightsEp=expDef.endpoints.find(e=>e.id==='experience.rights')
const rightsResult=data=>selectEndpoints(expDef,[{route:rightsEp.path,http:200,j:{st:0,data}}],{date,sources:[]},[rightsEp.id],date).endpoints[0]
assert.equal(rightsResult({}).reason,'empty_response')
assert.equal(rightsResult(null).status,'unavailable')
assert.equal(rightsResult({ecologyOrder:{},ecologyRights:{rights:[]}}).value.rights,0)
const hit=(i,id,amount,shop='22')=>({route:'demo',http:200,qs:new URLSearchParams({page_no:i}),j:{
 st:0,page_result:{page_no:i,total:2,page_size:1},data:[{cell_info:{
 product_info:{product_id_value:{value:{value_str:id}},shop_id_value:{value:{value_str:shop}}},
 pay_amt:{pay_amt_index_values:{index_values:{value:{unit:3,value:amount}}}}
 }}]}})
const first=hit(1,'101',1250)
assert.equal(paged('product',[first],'22').reason,'incomplete_pages')
assert.equal(paged('product',[first,hit(2,'101',0)],'22').reason,'unverified_product')
assert.throws(()=>paged('product',[first,hit(2,'102',50,'11')],'22'),/wrong_shop/)
const result=paged('product',[first,hit(2,'102',0)],'22')
assert.equal(result.metrics.find(m=>m.code==='pay_amt').value,12.5)
assert.equal(result.metrics.find(m=>m.code==='trans_amt').value,null)
const live=paged('live',[{http:200,qs:new URLSearchParams(),j:{st:0,data:{module_data:{shop_live_list_room_detail:{compass_general_table_value:{page_result:{page_no:1,total:0,page_size:10},data:[]}}}}}}],'22')
assert.equal(live.metrics[0].value,0)
assert.equal(live.metrics.length,1)
const accounts=account_list=>summarizeSection(audience,[{route:audience.api[0],http:200,qs:crowd,j:{st:0,data:{account_list}}}],date,'22')
assert.deepEqual(accounts([{is_disable:false},{is_disable:true}]).metrics.map(m=>m.value),[2,1])
assert.equal(accounts([]).status,'empty')
assert.equal(accounts(undefined).status,'unavailable')
const bad=summarizeSection(market,[{route:market.api[0],http:200,qs,j:{st:11001}}],date,'22')
assert.equal(bad.reason,'platform_11001')
assert.equal(bad.metrics.length,0)
console.log('PASS 10 section routes, date rules, pagination, identity mismatch, zero and unavailable')
