// Never substitute a neighbouring day's score for the requested business date.
export function scoreDay(value){
  if(typeof value!=='string'&&!Number.isSafeInteger(value))return null
  const m=/^(\d{4})([-/]?)(\d{2})\2(\d{2})$/.exec(String(value))
  if(!m)return null
  const day=m[1]+'-'+m[3]+'-'+m[4]
  const ts=Date.parse(day+'T00:00:00Z')
  return Number.isFinite(ts)&&new Date(ts).toISOString().slice(0,10)===day?day:null
}

export function scoreTrend(data,date){
  if(data?.has_data===false)return {reason:'no_score_data',latestDate:null,pointCount:null}
  const rows=data?.experience_score
  if(!Array.isArray(rows))return {reason:rows==null?'no_dated_score':'unexpected_schema',latestDate:null,pointCount:null}
  const matching=[]
  let latestDate=null
  for(const row of rows){
    const day=scoreDay(row?.date)
    if(!day)continue
    if(!latestDate||day>latestDate)latestDate=day
    if(day===date)matching.push(row)
  }
  if(matching.length===1&&Number.isFinite(matching[0].score))return {score:matching[0].score}
  return {reason:matching.length>1?'duplicate_score_date':matching.length?'invalid_score':'no_dated_score',
    latestDate,pointCount:rows.length}
}

export function scoreOverview(data,date){
  const reportedDate=scoreDay(data?.done_info?.done_date)
  if(data?.has_data===false)return {reason:'no_score_data',reportedDate}
  if(!reportedDate||reportedDate!==date)return {reason:'no_dated_score',reportedDate}
  const details=data?.formal_score_info
  if(!Number.isFinite(details?.experience_score?.score))return {reason:'invalid_score',reportedDate}
  return {details,reportedDate}
}
