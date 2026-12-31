// Local validation only. Keep labels, counts and dates, never request bodies, IDs or buyer text.
import {appendFileSync} from 'node:fs'
const file=new URL('../build-tmp/pdd-live-shape.jsonl',import.meta.url)
export function signal(step,detail={}){
 if(process.env.XSF_PDD_AUDIT!=='1')return
 try{appendFileSync(file,JSON.stringify({at:new Date().toISOString(),step,...detail})+'\n')}catch{}
}
