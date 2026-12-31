import assert from 'node:assert/strict'
import test from 'node:test'
import {queryKuaishouProductAnalysis} from '../packages/kuaishou/kuaishou-products.mjs'

const shopId = '90071992547409939'
const rows = Array.from({length: 11}, (_, i) => ({itemId: String(i + 1), metric: i}))
const payload = (data, total = 11) => ({data: {data, total}})
const response = (body, status = 200) => ({status, text: async () => JSON.stringify(body)})

function fixture(pages, identities = []) {
  const calls = []
  const fetch = async (path, init) => {
    calls.push(JSON.parse(init.body))
    assert.equal(path, '/rest/business/analysis/commodity/list/itemList')
    assert.equal(init.method, 'POST')
    assert.equal(init.redirect, 'manual')
    return pages.shift()
  }
  const args = {fetch, shopId, referenceDay: '2026-12-29', day: '2026-12-28',
    compareDay: '2026-12-27', queryParam: {}, maxPages: 4,
    verifyIdentity: async transport => {
      assert.equal(transport, fetch)
      calls.push('identity')
      return identities.length ? identities.shift() : {shopId}
    }}
  return {calls, args}
}

test('parses item analysis and paginates with a fixed shop and historical period', async () => {
  const largeId = '900719925474099313'
  const f = fixture([response(payload(rows.slice(0, 10))), {
    status: 200, text: async () => `{"data":{"total":11,"data":[{"itemId":${largeId}}]}}`
  }])
  const result = await queryKuaishouProductAnalysis(f.args)
  assert.deepEqual(result, {scope: 'commodity_performance_analysis', shopId, day: f.args.day,
    total: 11, rows: [...rows.slice(0, 10), {itemId: largeId}], complete: true})
  const request = pageNum => ({timeRange: 'ONE_DAY', currentStartDay: '2026-12-28',
    currentEndDay: '2026-12-28', compareStartDay: '2026-12-27', compareEndDay: '2026-12-27',
    queryParam: {}, pageNum, pageSize: 10})
  assert.deepEqual(f.calls, ['identity', request(1), 'identity', request(2), 'identity'])
})

test('stops on rejection and retains only previously verified pages', async () => {
  for (const [denial, reason] of [
    [response({}, 403), 'permission_denied'], [response({}, 429), 'rate_limited'],
    [response({}, 302), 'login_required'], [response({}, 401), 'login_required'],
    [response({message: '请完成安全验证'}), 'verification_required'],
    [response({...payload(rows.slice(10)), code: 500}), 'platform_error']
  ]) {
    const f = fixture([response(payload(rows.slice(0, 10))), denial])
    const result = await queryKuaishouProductAnalysis(f.args)
    assert.equal(result.complete, false)
    assert.deepEqual(result.rows, rows.slice(0, 10))
    assert.deepEqual(result.failure, {pageNum: 2, reason})
    assert.equal(f.calls.length, 4)
  }
})

test('stops before querying on initial mismatch and discards the batch on post-page mismatch', async () => {
  const other = {shopId: '2'}
  const initial = fixture([], [other])
  await assert.rejects(queryKuaishouProductAnalysis(initial.args), {message: 'wrong_shop'})
  assert.deepEqual(initial.calls, ['identity'])
  const unbound = fixture([], [{sellerId: shopId}])
  await assert.rejects(queryKuaishouProductAnalysis(unbound.args), {message: 'identity_unverified'})
  const switched = fixture([response(payload(rows.slice(0, 10))), response(payload(rows.slice(10)))],
    [{shopId}, {shopId}, other])
  await assert.rejects(queryKuaishouProductAnalysis(switched.args), {message: 'wrong_shop'})
  assert.equal(switched.calls.length, 5)
})

test('validates day, comparison and pagination inputs before using HTTP', async () => {
  for (const [overrides, message] of [
    [{day: '2026-02-30'}, 'invalid_date'], [{day: '2026-12-29'}, 'date_out_of_range'],
    [{day: '2026-01-01'}, 'date_out_of_range'], [{compareDay: '2026-12-28'}, 'date_out_of_range'],
    [{maxPages: 0}, 'invalid_max_pages'], [{queryParam: undefined}, 'verified_query_param_required']
  ]) {
    const f = fixture([])
    await assert.rejects(queryKuaishouProductAnalysis({...f.args, ...overrides}), {message})
    assert.deepEqual(f.calls, [])
  }
})

test('distinguishes empty, truncated, inconsistent and malformed responses', async () => {
  const empty = fixture([response(payload([], 0))])
  assert.equal((await queryKuaishouProductAnalysis(empty.args)).complete, true)
  const bounded = fixture([response(payload(rows.slice(0, 10)))])
  assert.deepEqual((await queryKuaishouProductAnalysis({...bounded.args, maxPages: 1})).failure,
    {pageNum: 2, reason: 'page_limit'})
  for (const body of [payload([], 11), payload([rows[0]], 11), payload(rows.slice(9), 12)]) {
    const f = fixture([response(payload(rows.slice(0, 10))), response(body)])
    assert.deepEqual((await queryKuaishouProductAnalysis(f.args)).failure,
      {pageNum: 2, reason: 'inconsistent_pagination'})
  }
  const malformed = fixture([response({data: {data: []}})])
  const result = await queryKuaishouProductAnalysis(malformed.args)
  assert.equal(result.total, null)
  assert.deepEqual(result.failure, {pageNum: 1, reason: 'invalid_response'})
})

test('accepts the live result=1 empty page envelope', async () => {
  const f = fixture([response({result: 1, data: {total: 0, data: [], columns: []}})])
  const result = await queryKuaishouProductAnalysis(f.args)
  assert.equal(result.complete, true)
  assert.deepEqual(result.rows, [])
  assert.equal(result.total, 0)
})
