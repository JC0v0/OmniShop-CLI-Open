import {run} from './workbench.mjs'
process.stdin.setEncoding('utf8')
let input=''
for await (const chunk of process.stdin)input+=chunk
const job=JSON.parse(input)
input=''
const timer=setTimeout(()=>process.exit(1),420000)
try {
 const result=await run(job)
 process.stdout.write(JSON.stringify({...result,target:job.shop,date:job.date}))
}catch(e){
 const reason=['login_required','permission_denied','rate_limited','network_error','http_status','platform_error','wrong_shop','identity_changed','page_identity','expired','browser','invalid_request','chat_platform_error','chat_request_failed','session_not_found','chat_page_invalid','chat_message_invalid','chat_mismatch','invalid_offset','chat_too_large','chat_empty'].includes(e.message)?e.message:e.name==='TimeoutError'?'timeout':'workbench_failed'
 const identity=/^identity_(?:unverified|code_-?\d{1,10})$/.test(e.message)
 process.stdout.write(JSON.stringify({verified:false,reason:identity?e.message:reason,target:job.shop,date:job.date}))
}finally{clearTimeout(timer)}
