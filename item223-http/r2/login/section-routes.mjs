import {readFileSync} from 'node:fs'
export const origin='https://compass.jinritemai.com'
const catalog=JSON.parse(readFileSync(new URL('./section-catalog.json',import.meta.url),'utf8'))
export const sections=catalog.map(s=>({...s,api:s.endpoints.map(e=>e.path)}))
export function dateMatches(key,qs,day){
 const dt=day.replaceAll('-','/')+' 00:00:00'
 if(key==='marketing'||key==='experience')return true
 if(key==='audience')return qs.get('user_scope')==='pay'&&qs.get('date_type')==='2'&&qs.get('begin_date')===String(Date.parse(day+'T00:00:00Z')/1000)
 if(key==='card'){
  const d=new Date(day+'T00:00:00Z'); d.setUTCDate(d.getUTCDate()-6)
  return qs.get('date_type')==='21' && qs.get('end_date')===dt && qs.get('begin_date')===d.toISOString().slice(0,10).replaceAll('-','/')+' 00:00:00'
 }
 return qs.get('date_type')==='20' && qs.get('end_date')===dt && qs.get('begin_date')===dt
}
