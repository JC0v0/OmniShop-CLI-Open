// Pure-Node generator for the merchant-backend `anti-content` header (0as).
// Runs Pinduoduo's own risk SDK inside an isolated vm context. No browser,
// no page, no network. The caller supplies the request context (UA, cookie,
// page URL, screen size) so the token matches the HTTP request it is sent with.
import {existsSync,readFileSync} from 'node:fs'
import vm from 'node:vm'

const SDK_SOURCE = existsSync(new URL('./pdd-anti-sdk.js', import.meta.url)) ? readFileSync(new URL('./pdd-anti-sdk.js', import.meta.url), 'utf8') : null
const PROCESS_SOURCE = existsSync(new URL('./pdd-anti-process.js', import.meta.url)) ? readFileSync(new URL('./pdd-anti-process.js', import.meta.url), 'utf8') : null

export const DEFAULT_UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36'
const FLAGS = {touchEventData: true, clickEventData: true, focusblurEventData: true, changeEventData: true,
  locationInfo: true, referrer: true, browserSize: true, browserInfo: true, token: true, fingerprint: true}

function storage() {
  const m = new Map()
  return {getItem: k => m.get(String(k)) ?? null, setItem: (k, v) => { m.set(String(k), String(v)) },
    removeItem: k => { m.delete(String(k)) }, clear: () => m.clear(), key: () => null,
    get length() { return m.size }}
}

function makeElement(tag) {
  const el = {tagName: String(tag).toUpperCase(), nodeName: String(tag).toUpperCase(), style: {}, children: [],
    attributes: {}, className: '', id: '',
    canPlayType: () => 'probably', getContext: () => null, toDataURL: () => 'data:image/png;base64,',
    getBoundingClientRect: () => ({x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0}),
    setAttribute() {}, getAttribute: () => null, removeAttribute() {}, appendChild(c) { this.children.push(c); return c },
    removeChild(c) { return c }, addEventListener() {}, removeEventListener() {}, focus() {}, blur() {}, click() {},
    getElementsByTagName: () => [], querySelector: () => null, querySelectorAll: () => []}
  return el
}

// Build the browser environment the SDK reads: document.cookie, referrer,
// navigator, location, screen, history, storage and a few DOM stubs.
function makeSandbox(env) {
  const href = env.href || 'https://mms.pinduoduo.com/goods/goods_list?msfrom=mms_sidenav&activeKeyNew=key_2'
  const u = new URL(href)
  const location = {href, origin: u.origin, protocol: u.protocol, host: u.host, hostname: u.hostname, port: u.port,
    pathname: u.pathname, search: u.search, hash: u.hash, assign() {}, replace() {}, reload() {}}
  const document = {cookie: env.cookie || '', referrer: env.referrer ?? 'https://mms.pinduoduo.com/',
    title: '', characterSet: 'UTF-8', compatMode: 'CSS1Compat', visibilityState: 'visible', hidden: false,
    readyState: 'complete', location, documentElement: {scrollTop: 0, scrollLeft: 0, clientWidth: 1920, clientHeight: 960},
    body: {scrollTop: 0, scrollLeft: 0, clientWidth: 1920, clientHeight: 960}, head: makeElement('head'),
    createElement: tag => makeElement(tag), createTextNode: () => ({}), createEvent: () => ({initEvent() {}}),
    getElementById: () => null, querySelector: () => null, querySelectorAll: () => [], getElementsByTagName: () => [],
    getElementsByClassName: () => [], addEventListener() {}, removeEventListener() {}, dispatchEvent: () => true}
  const navigator = {userAgent: env.userAgent || DEFAULT_UA, appVersion: (env.userAgent || DEFAULT_UA).replace('Mozilla/', ''),
    appName: 'Netscape', appCodeName: 'Mozilla', platform: 'Win32', language: env.language || 'zh-CN',
    languages: env.languages || ['zh-CN', 'zh'], hardwareConcurrency: env.hardwareConcurrency || 8,
    deviceMemory: env.deviceMemory || 8, maxTouchPoints: env.maxTouchPoints ?? 0, vendor: 'Google Inc.',
    product: 'Gecko', productSub: '20030107', vendorSub: '', webdriver: false, cookieEnabled: true, onLine: true,
    plugins: [], mimeTypes: [], doNotTrack: null}
  const screen = {width: env.screenWidth || 1920, height: env.screenHeight || 1080,
    availWidth: env.screenWidth || 1920, availHeight: env.screenHeight || 1080, colorDepth: 24, pixelDepth: 24,
    orientation: {type: 'landscape-primary', angle: 0}}
  const w = env.innerWidth || 1920, h = env.innerHeight || 960
  const sandbox = {
    document, navigator, location, screen, history: {length: 2, state: null, scrollRestoration: 'auto', pushState() {}, replaceState() {}, back() {}, forward() {}, go() {}},
    localStorage: storage(), sessionStorage: storage(), innerWidth: w, innerHeight: h, outerWidth: w, outerHeight: h + 120,
    devicePixelRatio: 1, screenX: 0, screenY: 0, screenLeft: 0, screenTop: 0, scrollX: 0, scrollY: 0, pageXOffset: 0, pageYOffset: 0,
    name: '', closed: false, status: '', origin: u.origin, isSecureContext: true,
    addEventListener() {}, removeEventListener() {}, dispatchEvent: () => true,
    getComputedStyle: () => ({getPropertyValue: () => ''}),
    matchMedia: () => ({matches: false, media: '', addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {}}),
    setTimeout, clearTimeout, setInterval, clearInterval,
    requestAnimationFrame: cb => setTimeout(() => cb(Date.now()), 16), cancelAnimationFrame: id => clearTimeout(id),
    performance: {now: () => performance.now(), timeOrigin: Date.now(), getEntriesByType: () => [], getEntries: () => []},
    crypto: globalThis.crypto,
    atob: s => Buffer.from(String(s), 'base64').toString('binary'), btoa: s => Buffer.from(String(s), 'binary').toString('base64'),
    chrome: {runtime: {}, loadTimes: () => ({}), csi: () => ({}), app: {isInstalled: false}},
    XMLHttpRequest: class {}, WebSocket: class {}, Image: class {}, Element: class {}, HTMLElement: class {},
    HTMLCanvasElement: class {}, HTMLVideoElement: class {}, Node: class {}, Event: class {}, MouseEvent: class {}, KeyboardEvent: class {}
  }
  return sandbox
}

// Load the SDK factory inside the vm context and return its constructor.
function loadSdk(sandbox) {
  const ctx = vm.createContext(sandbox)
  sandbox.window = sandbox
  sandbox.self = sandbox
  sandbox.top = sandbox
  sandbox.parent = sandbox
  sandbox.globalThis = sandbox
  const boot = [
    '(function(){',
    'var procMod={exports:{}};',
    '(' + PROCESS_SOURCE + ')(procMod,procMod.exports);',
    'var mod={exports:{}};',
    '(' + SDK_SOURCE + ')(mod,mod.exports,function(id){if(id==="8oxB")return procMod.exports;throw new Error("missing "+id)});',
    'globalThis.__PDD_ANTI_SDK=mod.exports;',
    '})();'
  ].join('\n')
  vm.runInContext(boot, ctx, {filename: 'pdd-anti-sdk'})
  return sandbox.__PDD_ANTI_SDK
}

/**
 * Generate an `anti-content` token for one merchant-backend HTTP request.
 * @param {object} [env] Request context: userAgent, cookie, href, referrer,
 *   screenWidth, screenHeight, innerWidth, innerHeight, language.
 * @returns {Promise<string>} token, e.g. `0as...`
 */
export async function antiContent(env = {}) {
  if(!SDK_SOURCE || !PROCESS_SOURCE) throw Error('anti_content_unavailable')
  const sandbox = makeSandbox(env)
  const SDK = loadSdk(sandbox)
  const sdk = new SDK({serverTime: Date.now(), _2827c887a48a351a: false})
  sdk.init(null)
  const token = await sdk.messagePackSync(FLAGS)
  sdk.clearCache?.()
  if (typeof token !== 'string' || !/^0as[A-Za-z0-9_-]{100,}$/.test(token)) throw new Error('anti_content_generation_failed')
  return token
}

// CLI: node pdd-anti.mjs [userAgent] -> prints the token only.
if (import.meta.url === `file:///${process.argv[1]?.replace(/\\/g, '/')}`) {
  antiContent({userAgent: process.argv[2] || DEFAULT_UA}).then(t => process.stdout.write(t + '\n')).catch(e => {
    process.stderr.write(String(e && e.stack || e) + '\n')
    process.exit(1)
  })
}
