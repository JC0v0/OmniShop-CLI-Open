// Test process only. This marker is never sent to a platform.
import {registerHooks} from 'node:module'
import {existsSync} from 'node:fs'
export const testOnly=!['pdd-anti-sdk.js','pdd-anti-process.js'].every(name=>existsSync(new URL(name,import.meta.url)))
if(testOnly){
 const target=new URL('pdd-anti.mjs',import.meta.url).href
 registerHooks({load(url,ctx,next){
  if(url!==target)return next(url,ctx)
  return {format:'module',shortCircuit:true,source:"export const DEFAULT_UA='local-test';export async function antiContent(){return 'offline-fixture'}"}
 }})
}
