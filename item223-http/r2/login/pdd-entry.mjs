// Embedded by shop-data. The private stdin is the only input channel.
import {runPdd,reason} from './pdd.mjs'
let line=''
process.stdin.setEncoding('utf8')
for await(const part of process.stdin)line+=part
const job=JSON.parse(line)
line=''
const timer=setTimeout(()=>process.exit(1),job.action==='login'?(job.timeout+90)*1000:480000)
try{
  const result=await runPdd(job)
  process.stdout.write(JSON.stringify({...result,transport:job.transport,action:job.action,date:job.date,target:job.shop}))
}catch(e){
  process.stdout.write(JSON.stringify({verified:false,complete:false,transport:job.transport,action:job.action,target:job.shop,date:job.date,
    reason:reason(e),retryAfterSeconds:e.retryAfterSeconds,http:e.http,businessCode:e.businessCode,failure:e.failure}))
}finally{clearTimeout(timer)}
