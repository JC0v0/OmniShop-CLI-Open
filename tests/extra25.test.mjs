import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {definitions,paramsFor} from '../packages/compass/extra-routes.mjs'
import {isExtra,readExtra,summarize,reconcileTerminals} from '../packages/compass/extra25.mjs'
const date='2026-12-27'
const cli=readFileSync(new URL('../src/args.rs',import.meta.url),'utf8')
assert.equal(definitions.length,25)
assert.equal(new Set(definitions.map(d=>d.name)).size,25)
assert.equal(new Set(definitions.map(d=>d.path)).size,25)
const expected=new Map([
  ['libra',{st:0,value:false}],
  ['portrait-tags',{st:0,has_first_pay_order_pay:false,has_prodsale:true}],
  ['live-rooms',{st:0,data:[]}],
  ['bubble',{st:0,data:{}}],
  ['score-version',{st:0,data:{switch_key:'v10.1',switch:true,preview:false}}],
  ['home-summary',{st:0,data:{module_data:{homepage_core_index:{compass_general_multi_index_card_value:{data:[{income_amt:{index_value:{value:{unit:3,value:0}}}}]}}}}}]
])
for(const d of definitions){
  assert.ok(isExtra(d.name))
  assert.ok(cli.includes('"'+d.name+'"'))
  const params=paramsFor(d,date)
  if(params.date_type){
    assert.equal(params.begin_date,'2026/12/27 00:00:00')
    assert.equal(params.end_date,params.begin_date)
    assert.equal(params.date_type,'20')
  }
  const body=expected.get(d.name)??{st:0,data:null}
  const api={async get(target,opts){
    assert.equal(target,'https://compass.jinritemai.com'+d.path)
    assert.deepEqual(opts.params,params)
    assert.equal(opts.maxRedirects,0)
    return {status:()=>200,headers:()=>({'content-type':'application/json'}),json:async()=>body,dispose:async()=>{}}
  }}
  const result=await readExtra(api,date,d.name)
  assert.equal(result.status,'ok')
  assert.deepEqual(result.value,summarize(d.name,body).value)
}
assert.equal(summarize('home-summary',expected.get('home-summary')).value.income_amt.value,0)
assert.equal(summarize('libra',expected.get('libra')).value.value,false)
assert.throws(()=>summarize('shop-rank',{st:0}),/unexpected_schema/)
await assert.rejects(()=>readExtra({},date,'https://example.invalid/'),/route/)
const risk={async get(){return {status:()=>200,headers:()=>({'content-type':'application/json'}),json:async()=>({code:'10001010A'}),dispose:async()=>{}}}}
assert.equal((await readExtra(risk,date,'terminals')).status,'platform_risk')
const channel=(terminal,value,count)=>({terminal,income_amt:{unit:3,value},pay_cnt:{unit:5,value:count}})
const all=channel('整体',100,3)
assert.deepEqual(reconcileTerminals([all,channel('A',100,3),channel('B',0,0)]),{verified:true,channels:2,fen:100,orders:3})
assert.equal(reconcileTerminals([all,channel('A',90,3)]).verified,false)
assert.equal(reconcileTerminals([all,channel('A',100,null)]).verified,false)
assert.equal(reconcileTerminals([all,channel('A',50,2),channel('A',50,1)]).verified,false)
const rightsQuery=definitions.find(d=>d.name==='rights').query
assert.deepEqual([rightsQuery.expVersion,rightsQuery.needOrderInfo,rightsQuery.needRightsInfo],['v10','true','true'])
console.log('PASS 25 read-only routes, fixed origin, dates, service errors, null, false and zero')
