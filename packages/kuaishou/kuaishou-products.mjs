import {needsVerification} from './kuaishou-protocol.mjs'
import {parse} from '../pinduoduo/pdd-protocol.mjs'

// Public frontend chunk 678.a71fd165.async.js: N posts this relative path;
// _t merges timeParam, queryParam and pagination, then reads s.data.
export const KUAISHOU_PRODUCT_ANALYSIS_PATH = '/rest/business/analysis/commodity/list/itemList'
const scope = 'commodity_performance_analysis'
const pageSize = 10
const dayMs = 86_400_000
const fail = reason => { throw new Error(reason) }
const record = value => value !== null && typeof value === 'object' && !Array.isArray(value)
const identifier = value => typeof value === 'string' && /^[1-9]\d*$/.test(value)

function calendarDay(value) {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)) fail('invalid_date')
  const time = Date.parse(`${value}T00:00:00Z`)
  if (!Number.isFinite(time) || new Date(time).toISOString().slice(0, 10) !== value) fail('invalid_date')
  return time
}

// A bounded historical single-day subset of the UI. Dates are reporting-day
// labels in Asia/Shanghai, including the caller's explicit reference day.
function buildPeriod(day, referenceDay, compareDay) {
  const reference = calendarDay(referenceDay)
  const target = calendarDay(day)
  if (target >= reference || reference - target > 180 * dayMs) fail('date_out_of_range')
  const period = {timeRange: 'ONE_DAY', currentStartDay: day, currentEndDay: day}
  if (compareDay === undefined) return period
  const compare = calendarDay(compareDay)
  if (compare >= target || reference - compare > 180 * dayMs) fail('date_out_of_range')
  return {...period, compareStartDay: compareDay, compareEndDay: compareDay}
}

export function parseKuaishouProductAnalysisPage(body) {
  if (!record(body)) fail('invalid_response')
  const message = [body.message, body.msg, body.errorMsg, body.error_msg]
    .filter(value => typeof value === 'string').join(' ')
  if (/未登录|登录失效|登录过期|重新登录|请登录/.test(message)) fail('login_required')
  if (needsVerification(body)) fail('verification_required')
  if (/频繁|频率|限流|too many requests/i.test(message)) fail('rate_limited')
  if (/无权限|权限不足|拒绝|forbidden/i.test(message)) fail('permission_denied')
  // The live endpoint returns {result:1,data:{total,data,columns}}. Accept
  // only that successful status shape; a missing status is also accepted
  // because the pure HTTP client used by tests strips the outer envelope.
  if (body.success === false) fail('platform_error')
  for (const key of ['code', 'result', 'errorCode', 'error_code']) {
    if (!Object.hasOwn(body, key)) continue
    const value = body[key]
    if (![0, 1, 200, '0', '1', '200'].includes(value)) fail('platform_error')
  }
  const {data} = body
  if (!record(data) || !Array.isArray(data.data) || !Number.isSafeInteger(data.total) ||
      data.total < 0 || data.data.length > data.total || data.data.length > pageSize) fail('invalid_response')
  const rows = data.data.map(row => {
    if (!record(row)) fail('invalid_response')
    const itemId = Number.isSafeInteger(row.itemId) ? String(row.itemId) : row.itemId
    if (!identifier(itemId)) fail('invalid_response')
    return {...row, itemId}
  })
  return {total: data.total, rows}
}

async function readPage(fetch, params) {
  let response
  try {
    response = await fetch(KUAISHOU_PRODUCT_ANALYSIS_PATH, {
      method: 'POST', redirect: 'manual', headers: {'content-type': 'application/json'},
      body: JSON.stringify(params)
    })
  } catch { fail('network_error') }
  const status = response?.status
  if (response?.redirected || response?.type === 'opaqueredirect' || status >= 300 && status < 400 || status === 401) fail('login_required')
  if (status === 403) fail('permission_denied')
  if (status === 429) fail('rate_limited')
  if (status !== 200) fail('platform_error')
  let body
  try { body = parse(await response.text()) } catch { fail('invalid_response') }
  return parseKuaishouProductAnalysisPage(body)
}

// fetch owns the authorized HTTP origin/session and the independently verified
// outer envelope. verifyIdentity must verify a canonical shopId for that same
// session, never substitute a seller ID or a merchant display name.
export async function queryKuaishouProductAnalysis({
  fetch, verifyIdentity, shopId, day, referenceDay, compareDay, queryParam, maxPages = 1
}) {
  if (typeof fetch !== 'function' || typeof verifyIdentity !== 'function') fail('http_dependencies_required')
  if (!identifier(shopId)) fail('invalid_shop_id')
  if (!Number.isSafeInteger(maxPages) || maxPages < 1) fail('invalid_max_pages')
  if (!record(queryParam)) fail('verified_query_param_required')
  // Snapshot the caller's reviewed queryParam so every page uses the same scope.
  const query = JSON.parse(JSON.stringify(queryParam))
  if (!record(query)) fail('verified_query_param_required')
  const period = buildPeriod(day, referenceDay, compareDay)
  const rows = []
  const seen = new Set()
  let total = null
  async function verify() {
    let identity
    try { identity = await verifyIdentity(fetch) } catch { fail('identity_unverified') }
    if (!identifier(identity?.shopId)) fail('identity_unverified')
    if (identity.shopId !== shopId) fail('wrong_shop')
  }

  await verify()
  for (let pageNum = 1; pageNum <= maxPages; pageNum++) {
    let page
    try {
      page = await readPage(fetch, {...period, queryParam: query, pageNum, pageSize})
    } catch (error) {
      return {scope, shopId, day, total, rows, complete: false, failure: {pageNum, reason: error.message}}
    }
    await verify()
    try {
      const expectedCount = Math.min(pageSize, page.total - rows.length)
      if ((total !== null && page.total !== total) || page.rows.length !== expectedCount) fail('inconsistent_pagination')
      for (const row of page.rows) {
        if (seen.has(row.itemId)) fail('inconsistent_pagination')
        seen.add(row.itemId)
      }
    } catch (error) {
      return {scope, shopId, day, total, rows, complete: false, failure: {pageNum, reason: error.message}}
    }
    total = page.total
    rows.push(...page.rows)
    if (rows.length === total) return {scope, shopId, day, total, rows, complete: true}
  }
  return {scope, shopId, day, total, rows, complete: false, failure: {pageNum: maxPages + 1, reason: 'page_limit'}}
}
