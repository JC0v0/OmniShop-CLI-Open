import {existsSync} from 'node:fs'
import assert from 'node:assert/strict'
import {aBogus, DEFAULT_UA} from '../packages/compass/compass-anti.mjs'

const url='https://compass.jinritemai.com/compass_api/shop/common/trade/core_index_v3?date_type=20&begin_date=2026%2F12%2F29+00%3A00%3A00&end_date=2026%2F12%2F29+00%3A00%3A00&traffic_channel=1'
const env={cookie:'s_v_web_id=fixture; sessionid=test', userAgent:DEFAULT_UA}
if(!existsSync(new URL('../packages/compass/compass-anti-sdk.js',import.meta.url))){
 await assert.rejects(aBogus(url,env), /compass_sdk_unavailable/)
 console.log('PASS unavailable SDK stops the request')
}else{
const signed=await aBogus(url, env)
assert.ok(signed.startsWith(url+'&'))
assert.match(signed.split('a_bogus=')[1] || '', /^[A-Za-z0-9_%+-]{20,}$/)
const again=await aBogus(url, env)
assert.match(again.split('a_bogus=')[1] || '', /^[A-Za-z0-9_%+-]{20,}$/)
assert.notEqual(signed, again) // each call re-signs
console.log('PASS compass-anti a_bogus signs a Compass query URL in a pure-Node vm')

}
