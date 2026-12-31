// Embedded by shop-data. The private stdin is the only input channel.
let line=''
process.stdin.setEncoding('utf8')
for await(const part of process.stdin)line+=part
const job=JSON.parse(line)
line=''
const timer=setTimeout(()=>process.exit(1),(Number(job.timeout??600)+120)*1000)
try{
  let result
  const {runKuaishou,reason}=await import('./kuaishou.mjs')
  try{
    const output=await runKuaishou(job)
    result={...output,transport:job.transport,action:job.action,date:job.date,target:job.shop}
  }catch(e){
    result={verified:false,complete:false,transport:job.transport,action:job.action,target:job.shop,date:job.date,
      reason:reason(e),retryAfterSeconds:e.retryAfterSeconds,http:e.http,businessCode:e.businessCode,failure:e.failure}
  }
  process.stdout.write(JSON.stringify(result))
}catch{
  process.stdout.write(JSON.stringify({status:'browser',verified:false,complete:false,reason:'browser'}))
}finally{clearTimeout(timer)}
