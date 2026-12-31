import {windowFor} from '../douyin/workbench-values.mjs'
export function calendarDay(sec){return new Date(sec*1000+28800000).toISOString().slice(0,10)}
export function dayArgs(a,startKey,endKey,date){
  const {start,end}=windowFor(date)
  return Number(a[startKey])===start&&Number(a[endKey])===end
}
