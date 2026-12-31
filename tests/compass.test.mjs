import assert from 'node:assert/strict'
import {probe,parseCard,metrics} from '../packages/compass/compass.mjs'
import {safeParams,eligible,trend,project,reportParams} from '../packages/compass/observe.mjs'

const date='2026-12-27',shop='示例店'
const cookies=JSON.stringify([{domain:'.jinritemai.com',expires:-1}])
const cfg={index_group_list:[{index_list:[
  {index_name:'成交金额',index_unit:'price',index_code:'income_amt'},
  {index_name:'成交订单数',index_unit:'number',index_code:'pay_cnt'}
]}]}
const sample={module_data:{homepage_core_index:{compass_general_multi_index_card_value:{data:[
  {income_amt:{index_value:{value:{unit:3,value:0}}}}
]}}}}
const columns=metrics(cfg.index_group_list)
const values=parseCard(sample,columns)
assert.equal(values[0].display,'0.00')
assert.equal(values[1].raw,null)
async function run(mode) {
  let count=0,daily=0
  const result=await probe({shop,date,cookies,report:'trade'},async()=>({
    async get(url,opts){
      assert.equal(new URL(url).origin,'https://compass.jinritemai.com')
      assert.equal(opts.maxRedirects,0)
      let data
      if(url.endsWith('/get_account_info')){
        count++
        assert.equal(opts.params.login_source,'compass')
        data={account_id:mode==='switch'&&count===2?'2':'1',account_name:mode==='wrong'?'其他店':shop}
      }else if(url.endsWith('/getSubScoreMetricsV10')){
        data={shop_id:mode==='switch'&&count===2?2:1}
      }else if(url.endsWith('/index_config'))data=cfg
      else{
        assert.ok(url.endsWith('/core_index_v3'))
        daily++
        assert.equal(opts.params.begin_date,'2026/12/27 00:00:00')
        assert.equal(opts.params.begin_date,opts.params.end_date)
        assert.equal(opts.params.terminal_code,'all')
        data=sample
      }
      return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),
        json:async()=>mode==='risk'&&daily?{code:'10001010A'}:{st:0,data}}
    },
    async dispose(){}
  }))
  if(mode==='wrong')assert.equal(daily,0)
  return result
}
for(const [test,reason] of [['wrong','wrong_shop'],['switch','identity_changed'],['risk','platform_risk']]){
  const r=await run(test)
  assert.equal(r.reason,reason)
  assert.equal(r.verified,false)
  assert.equal(r.metrics,undefined)
}
assert.equal((await run('ok')).verified,true)
console.log('PASS Compass date, scope, missing vs zero, wrong store, changed store and risk response')

for(const [mode,reason] of [['risk','platform_risk'],[429,'rate_limited'],[401,'login_required'],[403,'permission_denied'],['changed','identity_changed']]){
  let checks=0,closed=0
  const calls=[]
  const result=await probe({shop,date,cookies,selection:['trade.overview','live.rooms','search.overview']},async()=>({
    async get(url){
      const route=url.split('/').at(-1)
      calls.push(route)
      let body,http=200
      if(route==='get_account_info'){
        checks++
        body={st:0,data:{account_name:shop,account_id:mode==='changed'&&checks>1?'2':'1'}}
      }else if(route==='getSubScoreMetricsV10')body={st:0,data:{shop_id:mode==='changed'&&checks>1?2:1}}
      else if(route==='core_index_v3')body={st:0,data:sample}
      else if(route==='live_room_detail_v2'){
        if(mode==='risk')body={code:'10001010A'}
        else http=mode
      }else throw Error('unexpected request')
      return {status:()=>http,ok:()=>http===200,headers:()=>({'content-type':'application/json'}),json:async()=>body,dispose:async()=>{closed++}}
    },dispose:async()=>{}
  }))
  assert.equal(result.reason,reason)
  assert.equal(checks,2)
  if(mode==='changed'){
    assert.equal(result.verified,false)
    assert.equal(result.sections,undefined)
    assert.equal(calls.length,5)
  }else{
    assert.equal(result.verified,true)
    assert.equal(result.complete,false)
    assert.equal(result.sections[0].endpoints[0].metrics[0].value,0)
    assert.equal(result.sections[1].stoppedAt,'live.rooms')
    assert.equal(result.sections[2].reason,'not_attempted')
    assert.equal(calls.length,6)
    assert.equal(calls.at(-1),'live_room_detail_v2')
    assert.equal(closed,2)
  }
}

const q=new URLSearchParams({date_type:'20',begin_date:'2026/12/27 00:00:00',end_date:'2026/12/27 00:00:00',
  terminal_code:'all',activity_id:'',index_selected:'pay_cnt,income_amt',operate_type:'0',
  unknown:'private',signature:'private',token:'private'})
assert.equal(JSON.stringify(safeParams(q)).includes('private'),false)
assert.ok(eligible('daily',safeParams(q),date))
assert.ok(!eligible('daily',safeParams(q),'2026-12-26'))
q.append('date_type','1')
assert.ok(!eligible('daily',safeParams(q),date))
assert.equal(project('experience',{experience_score:[{date:'20261227',score:85}]},date),85)
assert.equal(project('experience',{experience_score:[{date:'20261226',score:85}]},date),null)
const hours=Array.from({length:24},(_,i)=>({x_str:String(i).padStart(2,'0')+':00',y:i>15?null:i*1000}))
const chart={axis_config:[{index_name:'income_amt',index_display:'今日成交金额'},{index_name:'income_amt_last_value',index_display:'昨日成交金额'}],
  unit_type:{income_amt:3,income_amt_last_value:3},axis_data:{income_amt:hours,income_amt_last_value:hours}}
const response={module_data:{trade_core_index_trend:{unify_chart_info:chart}}}
assert.deepEqual(trend(response).rows[0],['00:00',0,0])
assert.deepEqual(trend(response).rows[23],['23:00',null,null])
hours[1].x_str='00:00'
assert.equal(trend(response),null)
console.log('PASS parameter allowlist, date boundaries, score, hourly amount and missing time slots')
for(const kind of ['trend','trade','daily','experience']){
  const params=reportParams(kind,date)
  assert.ok(eligible(kind,params,date))
  assert.deepEqual(safeParams(new URLSearchParams(params)),params)
}
assert.equal(reportParams('trend','2026-12-31').begin_date,'2027/01/01 00:00:00')
assert.equal(reportParams('daily',date).index_selected.split(',').length,19)
assert.equal(reportParams('trade',date).index_selected.split(',').length,31)
assert.equal(reportParams('trade',date).traffic_channel,'1')
assert.equal(reportParams('daily',date).traffic_channel,undefined)
hours[1].x_str='01:00'
async function direct(kind,changed=false){
  let calls=0
  return probe({shop,date,cookies,report:kind},async()=>({
    async get(url,opts){
      let data
      if(url.endsWith('/get_account_info')){calls++;data={account_id:'1',account_name:changed&&calls>1?'别家':shop}}
      else if(url.includes('SubScoreMetrics')) data={shop_id:1}
      else{
        assert.deepEqual(opts.params,reportParams(kind,date))
        data=kind==='trend'?response:kind==='trade'?sample:{experience_score:[{date:'20261227',score:87}]}
      }
      return {status:()=>200,ok:()=>true,headers:()=>({'content-type':'application/json'}),json:async()=>({st:0,data})}
    },async dispose(){}
  }))
}
assert.equal((await direct('experience')).score,87)
assert.equal((await direct('trend')).series.rows.length,24)
assert.equal((await direct('trade')).amountFen,0)
const changed=await direct('trend',true)
assert.equal(changed.verified,false)
assert.equal(changed.series,undefined)
console.log('PASS independent GETs, store change discard and year boundary')
