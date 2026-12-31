// Pure-Node generator for the Compass `a_bogus` query signature.
// Runs the page's own bdms SDK (compass-anti-sdk.js, unmodified) inside an
// isolated vm context. No browser, no page, no network. The caller supplies
// the request context (cookie, user agent) so the signature matches the HTTP
// request it is sent with.
import {existsSync,readFileSync} from 'node:fs'
import vm from 'node:vm'
import {execFile} from 'node:child_process'

const SDK_SOURCE = existsSync(new URL('./compass-anti-sdk.js', import.meta.url)) ? readFileSync(new URL('./compass-anti-sdk.js', import.meta.url), 'utf8') : null
export const DEFAULT_UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36'

function storage() {
  const m = new Map()
  return {getItem: k => m.get(String(k)) ?? null, setItem: (k, v) => { m.set(String(k), String(v)) },
    removeItem: k => { m.delete(String(k)) }, clear: () => m.clear(), key: () => null,
    get length() { return m.size }}
}
function el(tag) {
  return {tagName: String(tag).toUpperCase(), nodeName: String(tag).toUpperCase(), style: {}, children: [],
    attributes: {}, className: '', id: '', canPlayType: () => 'probably', getContext: () => null,
    toDataURL: () => 'data:image/png;base64,',
    getBoundingClientRect: () => ({x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0}),
    setAttribute() {}, getAttribute: () => null, removeAttribute() {}, appendChild(c) { this.children.push(c); return c },
    removeChild(c) { return c }, addEventListener() {}, removeEventListener() {}, focus() {}, blur() {}, click() {},
    getElementsByTagName: () => [], querySelector: () => null, querySelectorAll: () => []}
}

function build(env) {
  const ua = env.userAgent || DEFAULT_UA
  const href = env.href || 'https://compass.jinritemai.com/shop/business-part'
  const u = new URL(href)
  const document = {cookie: env.cookie || '', referrer: 'https://compass.jinritemai.com/', title: '',
    characterSet: 'UTF-8', compatMode: 'CSS1Compat', visibilityState: 'visible', hidden: false, readyState: 'complete',
    location: {href, origin: u.origin, protocol: u.protocol, host: u.host, hostname: u.hostname, port: u.port,
      pathname: u.pathname, search: u.search, hash: u.hash, assign() {}, replace() {}, reload() {}},
    documentElement: {scrollTop: 0, scrollLeft: 0, clientWidth: 1920, clientHeight: 960},
    body: {scrollTop: 0, scrollLeft: 0, clientWidth: 1920, clientHeight: 960}, head: el('head'),
    createElement: tag => el(tag), createTextNode: () => ({}), createEvent: () => ({initEvent() {}}),
    getElementById: () => null, querySelector: () => null, querySelectorAll: () => [],
    getElementsByTagName: () => [], getElementsByClassName: () => [],
    addEventListener() {}, removeEventListener() {}, dispatchEvent: () => true}
  const navigator = {userAgent: ua, appVersion: ua.replace('Mozilla/', ''), appName: 'Netscape',
    appCodeName: 'Mozilla', platform: 'Win32', language: 'zh-CN', languages: ['zh-CN', 'zh'],
    hardwareConcurrency: 8, deviceMemory: 8, maxTouchPoints: 0, vendor: 'Google Inc.', product: 'Gecko',
    productSub: '20030107', vendorSub: '', webdriver: false, cookieEnabled: true, onLine: true,
    plugins: [], mimeTypes: [], doNotTrack: null}
  const screen = {width: 1920, height: 1080, availWidth: 1920, availHeight: 1080,
    colorDepth: 24, pixelDepth: 24, orientation: {type: 'landscape-primary', angle: 0}}
  const calls = []
  const sb = {document, navigator, location: document.location, screen,
    history: {length: 2, state: null, scrollRestoration: 'auto', pushState() {}, replaceState() {}, back() {}, forward() {}, go() {}},
    localStorage: storage(), sessionStorage: storage(), innerWidth: 1440, innerHeight: 900,
    outerWidth: 1440, outerHeight: 1020, devicePixelRatio: 1, screenX: 0, screenY: 0, screenLeft: 0, screenTop: 0,
    scrollX: 0, scrollY: 0, pageXOffset: 0, pageYOffset: 0, name: '', closed: false, status: '',
    origin: u.origin, isSecureContext: true, addEventListener() {}, removeEventListener() {}, dispatchEvent: () => true,
    getComputedStyle: () => ({getPropertyValue: () => ''}),
    matchMedia: () => ({matches: false, media: '', addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {}}),
    setTimeout, clearTimeout, setInterval, clearInterval,
    requestAnimationFrame: cb => setTimeout(() => cb(Date.now()), 16), cancelAnimationFrame: id => clearTimeout(id),
    performance: {now: () => performance.now(), timeOrigin: Date.now(), getEntriesByType: () => [], getEntries: () => []},
    crypto: globalThis.crypto,
    atob: s => Buffer.from(String(s), 'base64').toString('binary'),
    btoa: s => Buffer.from(String(s), 'binary').toString('base64'),
    chrome: {runtime: {}, loadTimes: () => ({}), csi: () => ({}), app: {isInstalled: false}},
    XMLHttpRequest: class {}, WebSocket: class {}, Image: class {}, Element: class {}, HTMLElement: class {},
    HTMLCanvasElement: class {}, HTMLVideoElement: class {}, Node: class {}, Event: class {}, MouseEvent: class {},
    KeyboardEvent: class {},
    fetch: async url => { calls.push(String(url)); return {status: 200, text: async () => '',
      headers: {entries: () => [][Symbol.iterator]()}} }}
  sb.window = sb; sb.self = sb; sb.top = sb; sb.parent = sb; sb.globalThis = sb
  const ctx = vm.createContext(sb)
  vm.runInContext(SDK_SOURCE, ctx, {filename: './compass-anti-sdk.js'})
  if (!sb.bdms || typeof sb.bdms.init !== 'function') throw new Error('compass_anti_sdk_missing')
  sb.bdms.init({aid: 4499, boe: false, track: {mode: 1}, paths: ['/compass_api/', '/business_api/', '/']})
  return {sb, calls}
}

let cached = null
function contextFor(env) {
  const cookie = env.cookie || ''
  const ua = env.userAgent || DEFAULT_UA
  if (!cached || cached.cookie !== cookie || cached.ua !== ua) {
    cached = {...build(env), cookie, ua}
  }
  return cached
}

/**
 * Sign one Compass query URL: returns the same URL with `a_bogus` appended.
 * @param {string} url full https URL including query string
 * @param {object} [env] {cookie, userAgent, href}
 * @returns {Promise<string>}
 */
export async function aBogus(url, env = {}) {
  if(!SDK_SOURCE) throw Error('compass_sdk_unavailable')
  const c = contextFor(env)
  c.calls.length = 0
  await c.sb.fetch(url, {})
  const signed = c.calls[0]
  if (typeof signed !== 'string' || !/[?&]a_bogus=/.test(signed)) throw new Error('a_bogus_generation_failed')
  return signed
}

// The bdms SDK runs inside its own vm context but still shares a few host
// objects; in-process use can disturb a caller's globals (observed: Playwright
// header validation breaks afterwards). Run the generator in a child Node
// process so the caller's process stays clean.
const SELF_URL = new URL('./compass-anti.mjs', import.meta.url).href
const WORKER = "let b='';process.stdin.setEncoding('utf8');for await(const c of process.stdin)b+=c;" +
  "const {url,env}=JSON.parse(b);const {aBogus}=await import(" + JSON.stringify(SELF_URL) + ");" +
  "process.stdout.write(await aBogus(url,env));"

export function aBogusIsolated(url, env = {}) {
  if(!SDK_SOURCE) return Promise.reject(Error('compass_sdk_unavailable'))
  return new Promise((resolve, reject) => {
    const child = execFile(process.execPath, ['--input-type=module', '-e', WORKER],
      {timeout: 60000, maxBuffer: 2 * 1024 * 1024}, (err, stdout) => {
        if (err) return reject(new Error('a_bogus_isolated_failed'))
        if (typeof stdout !== 'string' || !/[?&]a_bogus=/.test(stdout)) return reject(new Error('a_bogus_generation_failed'))
        resolve(stdout)
      })
    child.stdin.end(JSON.stringify({url, env}))
  })
}
