import assert from 'node:assert/strict'
import {readChat} from '../packages/feige/feige-chat.mjs'

const id='123456',cid='9007199254740993',start=1798300800000
const row={shopId:id,conversationId:cid,staffName:'客服甲',userName:'买***',security_userId:'private',
  conversationStartTime:start,conversationEndTime:start+5000}
const original=' 12345678901 a@example.com https://example.org/路径\n买*** 😊 '
const msg={ServerMessageId:'101',ext:{shop_id:id,talk_id:cid,type:'text','s:sender_biz_role':'Buyer'},
  security_userId:'private',content:original,create_time:start+1}
const reply={...msg,ServerMessageId:'102',create_time:start+2000,content:'您好',ext:{...msg.ext,'s:sender_biz_role':'CurrentServer'}}
const make=(rows=[row],total=rows.length)=>({code:0,st:0,total,data:rows})
const fixture=(opts={})=>{
  const {list=make(),messages=[reply,msg],chat={},detail={st:0,code:0,data:{msgList:messages}}}=opts
  const calls=[]
  const request={post:async(url,options)=>{
    calls.push({url,...options})
    const result=url.endsWith('/fuzzySearchConversation')?list:detail
    return {ok:()=>true,headers:()=>({'content-type':'application/json'}),json:async()=>result,dispose:async()=>{}}
  }}
  const run=()=>readChat(request,{date:'2026-12-27',chat:{page:1,size:1,withMessages:true,offset:0,...chat}},id,'https://test.invalid','https://test.invalid/page')
  return {run,calls}
}
const basic=fixture({list:make([row],4),chat:{withMessages:false,page:2,staff:'甲',keyword:'示例商品'}})
const page=await basic.run()
assert.equal(page.hasMore,true)
assert.equal(page.sessions[0].messages,undefined)
assert.equal(basic.calls.length,1)
const params=basic.calls[0].data
assert.deepEqual([params.page,params.startTime,params.endTime,params.staffQuery,params.content],[2,start,start+86399999,'甲','示例商品'])
const detail=fixture({chat:{conversationId:cid}})
const report=await detail.run(),s=report.sessions[0]
assert.equal(s.conversationId,cid)
assert.equal(s.buyerName,'买***')
assert.equal(s.startedAt,'2026-12-27T00:00:00.000+08:00')
assert.deepEqual(s.messages.map(m=>m.role),['buyer','staff'])
assert.equal(s.messages[0].text,original)
assert.equal(s.messages[1].staffName,null)
assert.equal(JSON.stringify(report).includes('private'),false)
assert.equal(detail.calls[1].data.subConversationId,cid)
assert.deepEqual(detail.calls[1].data.subConversationIds,[cid])
assert.ok(detail.calls.every(c=>c.maxRedirects===0))
const empty=await fixture({list:make([])}).run()
assert.deepEqual(empty.sessions,[])
for(const [options,code] of [
  [{list:make([]),chat:{conversationId:cid}},'session_not_found'],
  [{chat:{conversationId:'9007199254740994'}},'chat_mismatch'],
  [{list:make([{...row,shopId:'9'}])},'wrong_shop'],
  [{list:make([{...row,conversationStartTime:start+86400000}])},'chat_page_invalid'],
  [{list:make([],1)},'chat_page_invalid'],
  [{list:{...make(),st:1}},'chat_platform_error'],
  [{detail:{code:9,st:0}},'chat_platform_error'],
  [{messages:[]},'chat_empty'],
  [{messages:[msg,msg]},'chat_message_invalid'],
  [{messages:[{...msg,security_userId:'other'}]},'chat_mismatch'],
  [{messages:[{...msg,ext:{...msg.ext,shop_id:'9'}}]},'wrong_shop'],
  [{messages:[{...msg,ext:{...msg.ext,talk_id:'1'}}]},'chat_mismatch'],
  [{chat:{offset:2}},'invalid_offset']
]){
  await assert.rejects(fixture(options).run(),e=>e.message===code)
}
const long=[reply,msg].map(m=>({...m,content:'字'.repeat(20000)}))
const part=await fixture({messages:long}).run()
assert.equal(part.complete,false)
assert.equal(part.sessions[0].nextOffset,1)
assert.equal(part.sessions[0].messages.length,1)
assert.ok(Buffer.byteLength(JSON.stringify(part))<131072)
const rest=await fixture({messages:long,chat:{offset:1,conversationId:cid}}).run()
assert.equal(rest.sessions[0].messages[0].role,'staff')
assert.equal(rest.sessions[0].nextOffset,null)
assert.equal(rest.complete,true)
console.log('Feige chat read-only tests passed')
