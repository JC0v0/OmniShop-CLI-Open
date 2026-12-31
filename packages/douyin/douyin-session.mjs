import {gunzipSync} from 'node:zlib'
const site='https://fxg.jinritemai.com'
const allowed = c => ['fxg.jinritemai.com','.fxg.jinritemai.com','.jinritemai.com'].includes(c.domain)
  && (c.expires === -1 || c.expires > Date.now()/1000)

export function unpack(str) {
  const data=str.startsWith('v2.')?JSON.parse(gunzipSync(Buffer.from(str.slice(3),'base64'),{maxOutputLength:12*1024*1024})):JSON.parse(str)
  const state=Array.isArray(data)?{cookies:data,origins:[]}:data
  return {cookies:state.cookies.filter(allowed),origins:state.origins.filter(o=>o.origin===site)}
}
