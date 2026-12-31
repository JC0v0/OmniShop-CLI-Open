// Embedded in the Rust CLI. Production reads a single request from a private pipe.
// An isolated per-account profile is allocated by Rust. No external profile or debug port.
import { appendFileSync, writeFileSync } from 'node:fs'
import { gzipSync,gunzipSync } from 'node:zlib'
import { chromium } from 'playwright-core'
import { setTimeout as sleep } from 'node:timers/promises'
const site = 'https://fxg.jinritemai.com'
const loginURL = site + '/login/common'
const home = site + '/ffa/mshop/homepage/index'
// Only allowlisted stage names and booleans. Never log URLs, values or response bodies.
const diagnostic = '../../target/douyin-stage.log'
function packed(state){
  const raw=JSON.stringify(state)
  const compressed=gzipSync(raw)
  const result='v2.'+compressed.toString('base64')
  if(result.length>110000)fail('too_large')
  return result
}
export function unpack(str) {
  const data=str.startsWith('v2.')?JSON.parse(gunzipSync(Buffer.from(str.slice(3),'base64'),{maxOutputLength:12*1024*1024})):JSON.parse(str)
  const state=Array.isArray(data)?{cookies:data,origins:[]}:data
  return {cookies:state.cookies.filter(allowed),origins:state.origins.filter(o=>o.origin===site)}
}
export async function nativeProfile(profile,opts) {
  const ctx=await chromium.launchPersistentContext(profile,{
    channel:'chromium',chromiumSandbox:true,headless:false,locale:opts.locale,
    acceptDownloads:false,timeout:25000
  }).catch(()=>fail('browser'))
  const prior=opts.storageState.cookies
  if(prior.length){
    const current=await ctx.cookies()
    const sessionOnly=prior.filter(c=>c.expires===-1 && !current.some(d=>d.name===c.name && d.domain===c.domain && d.path===c.path))
    if(sessionOnly.length)await ctx.addCookies(sessionOnly)
    note('opened account profile')
  }
  return ctx
}
let reporting=false
const stages=new Set()
function note(stage) {
  if(!reporting||stages.has(stage))return
  stages.add(stage)
  try {appendFileSync(diagnostic, new Date().toISOString()+' '+stage+'\n')}catch{}
}
const fail = code => { throw new Error(code) }
const allowed = c => ['fxg.jinritemai.com','.fxg.jinritemai.com','.jinritemai.com'].includes(c.domain)
  && (c.expires === -1 || c.expires > Date.now()/1000)

export async function prepare(page, user, password) {
  const email = user.includes('@')
  if (!(email ? /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(user) && password : /^1\d{10}$/.test(user))) fail('invalid')
  if (page.url().split(/[?#]/)[0] !== loginURL) fail('form')
  if (email) await page.getByText('邮箱登录',{exact:true}).first().click({timeout:10000})
  const field = email ? 'email' : 'mobile'
  await page.locator('input[name='+field+']:visible').first().waitFor({timeout:10000})
  // Check the destination inside the same document as both input events.
  const filled = await page.evaluate(({site,field,user,password}) => {
    if (location.origin !== site || location.pathname !== '/login/common' || window.top!==window) return false
    const input = selector => {
      const els = [...document.querySelectorAll(selector)].filter(el=>el.getClientRects().length && !el.disabled && !el.readOnly)
      return els.length===1 ? els[0] : null
    }
    const name = input('input[name='+field+']')
    const pwd = field==='email' && input('input[type=password][name=password]')
    if (!name || (field==='email' && !pwd)) return false
    const set = (el,value) => {
      el.focus()
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,value)
      el.dispatchEvent(new Event('input',{bubbles:true}))
      el.dispatchEvent(new Event('change',{bubbles:true}))
      el.blur()
    }
    set(name,user)
    if (pwd) set(pwd,password)
    return name.value===user && (!pwd || pwd.value===password)
  },{site,field,user,password})
  if (!filled) fail('form')
  return email
}

export async function confirmPolicy(page) {
  // Only the Douyin login agreement, never registration, marketing or other checkboxes.
  return page.evaluate(site=>{
    if(location.origin!==site || location.pathname!=='/login/common') return false
    const boxes=[...document.querySelectorAll('[class*="policyWrapper"] input[type=checkbox]')]
      .filter(box=>{
        const text=box.closest('[class*="policyWrapper"]').innerText.replace(/\s/g,'')
        return box.getClientRects().length && !box.disabled && /^登录即代表同意《?用户协议》?和《?隐私条款》?$/.test(text)
      })
    if(boxes.length!==1) return false
    if(!boxes[0].checked) boxes[0].click()
    return true
  },site)
}
async function submitOnce(page) {
  return page.evaluate(site=>{
    if (location.origin!==site || location.pathname!=='/login/common') return true
    if ([...document.querySelectorAll('input[type=checkbox]')].some(x=>x.getClientRects().length && !x.checked)) return false
    if (document.querySelector('iframe[src*="captcha"],iframe[src*="verifycenter"],[role=alertdialog]')) return true
    const buttons=[...document.querySelectorAll('button.account-center-action-button')]
      .filter(b=>b.innerText.trim()==='登录' && b.getClientRects().length)
    if (buttons.length!==1 || buttons[0].disabled) return false
    buttons[0].click()
    return true
  },site)
}

async function pickNamedShop(page,expected) {
  for (const frame of page.frames()) {
    if(!frame.url().startsWith(site+'/')) continue
    const info=await frame.evaluate(({site,expected})=>{
      if(location.origin!==site)return null
      const text=document.body?.innerText||''
      if(!/请选择.{0,10}店铺|选择店铺|选择登录店铺/.test(text))return null
      const showing=e=>e.getClientRects().length>0 && getComputedStyle(e).visibility!=='hidden'
      const modal=[...document.querySelectorAll('[role=dialog],.auxo-modal-content,[class*=modalContent]')].filter(e=>showing(e)&&/请选择.{0,10}店铺|选择店铺/.test(e.innerText))
      const owner=modal.length===1?modal[0]:document.body
      const all=[...owner.querySelectorAll('div,span,p,a,strong,button,label,li,section,td,h3,h4')].filter(showing)
      const exact=all.filter(e=>e.innerText?.trim()===expected||e.title===expected)
      const leaf=exact.filter(e=>!exact.some(child=>child!==e&&e.contains(child)))
      const meta={dialog:!!modal.length,matches:Math.min(2,leaf.length),login:location.pathname.startsWith('/login'),blocked:false}
      if(!expected||leaf.length!==1)return meta
      const pick=leaf[0]
      if(owner===document.body && !location.pathname.startsWith('/login') &&
        !all.some(e=>/^请选择(要|您要|需要)?(进入|登录)?的?店铺$/.test(e.innerText?.trim())))return meta
      for(let el=pick, i=0;el&&el!==owner&&i<7;el=el.parentElement,i++){
        if(el.matches('[aria-disabled=true],[disabled]')||/已停业|已关闭|已冻结|已禁用|暂无权限|不可登录/.test(el.innerText)){meta.blocked=true;return meta}
        if(el!==pick&&/请选择.{0,10}店铺/.test(el.innerText))break
        const enter=[...el.querySelectorAll('button,a,[role=button]')].filter(b=>showing(b)&&/^(进入|进入店铺|登录店铺|进入后台|确认进入|登录)$/.test(b.innerText.trim()))
        if(enter.length===1 && !enter[0].disabled && el.innerText.trim().length<180){
          enter[0].setAttribute('data-xsf-shop-choice','exact')
          return {...meta,action:'enter'}
        }
        if(el.matches('button,[role=button],a,[role=option]')||getComputedStyle(el).cursor==='pointer'){
          pick.setAttribute('data-xsf-shop-choice','exact')
          return {...meta,action:'row'}
        }
      }
      return meta
    },{site,expected}).catch(()=>null)
    if(!info)continue
    note('chooser '+(info.dialog?'dialog':'page')+' matches='+info.matches+' '+(info.login?'login':'other')+(info.blocked?' blocked':''))
    if(info.action) {
      const target=frame.locator('[data-xsf-shop-choice=exact]')
      if(await target.count()!==1)return false
      await target.click({timeout:1800})
      note('selected by '+info.action)
      return true
    }
  }
  return false
}
export async function chooseShop(page,expected) {
  if (!page.url().startsWith(site+'/')) return false
  return page.evaluate(({site,expected})=>{
    if(location.origin!==site || !/^\/(login|ffa|shop)(\/|$)/.test(location.pathname))return false
    const visible=e=>e.getClientRects().length && getComputedStyle(e).visibility!=='hidden'
    if([...document.querySelectorAll('input[type=password],iframe[src*="captcha"],iframe[src*="verifycenter"]')].some(visible))return false
    const text=e=>e.innerText?.trim()||''
    const title=[...document.querySelectorAll('h1,h2,h3,div,span,p')].find(e=>e.childElementCount===0 && /^(请)?选择(要|需要|您要)?(登录|进入|操作)?的?店铺(登录)?[：:]?$/.test(text(e)) && visible(e))
    if(!title)return false
    const listSelector='[class*="shopList"],[class*="shop-list"],[class*="shop_list"],[class*="storeList"],[role=list]'
    const itemSelector='[class*="shopItem"],[class*="shop-item"],[class*="shop_item"],[class*="shopCard"],[class*="shop-card"],[class*="storeItem"],[role=listitem]'
    let root=title.parentElement
    while(root && root!==document.body && !root.querySelector(listSelector+','+itemSelector))root=root.parentElement
    if(expected && (!root || root===document.body)){
      const exact=[...document.querySelectorAll('div,span,strong,p')].filter(e=>!e.childElementCount && visible(e) && text(e)===expected)
      if (exact.length!==1) return false
      for(let n=exact[0],i=0;n && n!==document.body && i<5;n=n.parentElement,i++){
        if(n.contains(title)||n.matches('[disabled],[aria-disabled=true]')||/已停业|已关闭|已冻结|已禁用/.test(text(n)))return false
        if(n.matches('button,[role=button]')||getComputedStyle(n).cursor==='pointer'){
          exact[0].click()
          return true
        }
      }
    }
    if(!root || root===document.body)return false
    const all=[...root.querySelectorAll(itemSelector)].filter(visible)
    let items=all.filter(el=>!all.some(parent=>parent!==el && parent.contains(el)))
    if(!items.length){
      const lists=[...root.querySelectorAll(listSelector)].filter(visible)
      if(lists.length===1)items=[...lists[0].children].filter(el=>visible(el)&&text(el))
    }
    const match=items.filter(el=>expected ? text(el).split('\n').map(s=>s.trim()).includes(expected) ||
      [...el.querySelectorAll('[title],span,div,strong')].some(n=>visible(n) && (text(n)===expected || n.title===expected)) : true)
    if(match.length!==1 || (!expected && /下一页|加载更多|共\s*([2-9]|\d{2,})\s*家/.test(text(root))))return false
    const item=match[0]
    if(/已关闭|已停业|暂无权限|不可登录|已冻结|已禁用|已注销|创建店铺|立即入驻/.test(text(item)) || item.closest('[aria-disabled=true],[disabled]'))return false
    const buttons=[...item.querySelectorAll('button,a,[role=button]')].filter(visible)
    const enter=buttons.filter(b=>/^(进入|登录|进入店铺|登录店铺|进入后台|确认进入)$/.test(text(b)))
    const target=enter.length===1?enter[0]:buttons.length===0?item:null
    if(!target || target.disabled || target.getAttribute('aria-disabled')==='true')return false
    target.click()
    return true
  },{site,expected})
}
export async function identify(page) {
  if (!page.url().startsWith(site+'/ffa/')) return null
  return page.evaluate(site=>{
    if (location.origin!==site || !location.pathname.startsWith('/ffa/')) return null
    const visible = e=>e.getClientRects().length && getComputedStyle(e).visibility!=='hidden'
    if ([...document.querySelectorAll('input[type=password],iframe[src*="captcha"],iframe[src*="verifycenter"],[role=alertdialog]')].some(visible)) return null
    const body = document.body?.innerText || ''
    if (/请完成安全验证|请完成下列验证|请选择登录店铺|请重新登录/.test(body)) return null
    const heads = [...document.querySelectorAll('header,[role=banner],[data-testid=header],[class*=Header_],[class*=header_],[class*=topHeader],[class*=top-header],[class*=nav-header],[class*=nav-menu_newNavBar]')]
      .filter(e=>visible(e) && e.getBoundingClientRect().top<152 && e.innerText.length<2000)
    if (!heads.length || !/电商罗盘|客服工作台|店铺管理|订单管理|商品管理/.test(body)) return null
    const isType=x=>/^(旗舰店|官方店|专卖店|专营店|普通店|企业店|个体店|小店|商行|品牌店|个人店|品牌旗舰店)$/.test(x)
    const one = values => {
      const names=[...new Set(values.map(x=>x.trim()).filter(x=>x && x.length<=128 && !isType(x) && !/[\r\n]|加载中|请选择|^店铺名称$|^切换店铺$/.test(x)))]
      return names.length===1 ? names[0] : ''
    }
    const text = selector=>heads.flatMap(h=>[...h.querySelectorAll(selector)].filter(visible).map(el=>el.innerText))
    let shops=text('[data-testid=shop-name],[class*=shopName],[class*=shop-name],[class*=mallName]')
    if (!shops.length) shops=heads.flatMap(h=>h.innerText.split('\n').filter(x=>/(旗舰店|专营店|专卖店|官方店|小店|商行)$/.test(x.trim())))
    const current=heads.filter(h=>h.matches('[class*="nav-menu_normalHeader"],[class*="nav-menu_newNavBar"]'))
      .flatMap(h=>[...h.querySelectorAll('[class*="_userName__"]')].filter(visible))
      .map(n=>n.title?.trim() || n.innerText.trim().split('\n')[0])
    const shop=current.length?one(current):one(shops)
    const account=one(text('[data-testid=account-name],[class*=accountName],[class*=account-name],[class*=subUserName]'))
    return shop ? {shop,account} : null
  },site)
}
// Consider only the official shop picker. A shop type badge is not a name.
export async function nextShop(page, excluded) {
  for (const frame of page.frames()) {
    if(!frame.url().startsWith(site+'/'))continue
    const choice=await frame.evaluate(({site,excluded})=>{
      if(location.origin!==site || !location.pathname.startsWith('/login'))return ''
      const shown=e=>e.getClientRects().length && getComputedStyle(e).visibility!=='hidden'
      if(!/请选择.{0,10}店铺|选择店铺|选择登录店铺/.test(document.body?.innerText||''))return ''
      const skip=new Set(excluded.map(n=>n.trim()))
      const options=[]
      for(const el of document.querySelectorAll('div,span,li,p,h3,h4,strong,a,label')){
        if(!shown(el)||el.childElementCount)continue
        const n=(el.title||el.innerText||'').trim()
        if(n.length<4 || n.length>128 || skip.has(n) || /[\r\n]|请选|进入店铺|切换店铺|新建店铺|创建店铺|店铺管理/.test(n))continue
        if(!/(?:旗舰店|专卖店|专营店|官方店|百货店|小店|生活馆|商行|有限公司|店)$/.test(n) && !/shop.?name|store.?name/i.test(el.className))continue
        let enabled=false,blocked=false
        for(let node=el,i=0;node&&node!==document.body&&i<6;node=node.parentElement,i++){
          const row=node.innerText||''
          if(/请选择.{0,10}店铺/.test(row)||row.length>220)break
          if(node.matches('[disabled],[aria-disabled=true]')||/禁用|停业|关闭|冻结|注销|已过期|暂无权限|不可登录|不可用|已退出|已退店|已关店/.test(row)){blocked=true;break}
          if(node.matches('button,a,[role=button],[role=option]') || getComputedStyle(node).cursor==='pointer')enabled=true
        }
        if(enabled&&!blocked)options.push(n)
      }
      return options.find(name=>options.filter(x=>x===name).length===1)||''
    },{site,excluded}).catch(()=>'')
    if(choice)return choice
  }
  return ''
}

async function waitForShop(ctx, end, auto, restoring, expected='',exclude=null) {
  let last, since, sawBackend=false
  let selected=false,policy=false,backendSince,awaySince
  while (Date.now()<end) {
    const pages=ctx.pages()
    if (!pages.length) fail('closed')
    const found=[]
    for (const p of pages) {
      if(!policy && !restoring && p.url().startsWith(loginURL)){
        policy=await confirmPolicy(p).catch(()=>false)
        if(policy)note('policy checked')
      }
      if (auto && p.url().startsWith(loginURL)) {
        if (await submitOnce(p).catch(()=>true)) auto=false
      }
      if(exclude && !expected){
        expected=await nextShop(p,exclude)
        if(expected)note('new shop candidate')
      }
      if (!selected && (!exclude || expected)){
        selected=await pickNamedShop(p,expected).catch(()=>false) || await chooseShop(p,expected).catch(()=>false)
        if(selected)note('selected '+(restoring?'restore':'login'))
      }
      if (p.url().startsWith(site+'/ffa/')) {sawBackend=true; auto=false}
      if(p.url().startsWith(site+'/ffa/mshop/homepage/')){backendSince??=Date.now();note('homepage '+(restoring?'restore':'login'))}
      const id=await identify(p).catch(()=>null)
      if (id){note('found shop '+(restoring?'restore':'login')+(expected && id.shop!==expected?' mismatch':''));found.push(id)}
    }
    if (found.length>1) fail('identity')
    if (found.length===1) {
      const key=JSON.stringify(found[0])
      if (last!==key) {last=key; since=Date.now()}
      else if(Date.now()-since>(reporting?5000:1200)) {
        if(exclude?.includes(found[0].shop))fail('duplicate')
        if(expected && found[0].shop!==expected)fail('mismatch')
        return found[0]
      }
    } else last=undefined
    if(backendSince && !pages.some(p=>p.url().startsWith(site+'/ffa/'))){
      awaySince??=Date.now()
      note('left dashboard '+(restoring?'restore':'login'))
      if(Date.now()-awaySince>7000 && restoring)fail('expired')
    } else awaySince=undefined
    if(backendSince && !found.length && Date.now()-backendSince>30000)fail('identity')
    if (restoring && pages.some(p=>p.url().startsWith(loginURL)) && !selected) {
      for(const p of pages){
        if(p.url().startsWith(loginURL) && await p.locator('input[name=mobile]:visible,input[name=password]:visible').count() && !await p.getByText('请选择店铺',{exact:true}).count())fail('expired')
      }
    }
    await sleep(300)
  }
  fail(sawBackend?'identity':restoring?'expired':'timeout')
}

export async function execute(browser, req, makeContext=opts=>browser.newContext(opts)) {
  const end=Date.now()+req.timeout*1000
  let first, cookies
  const open=async stored=>makeContext({locale:'zh-CN',acceptDownloads:false,serviceWorkers:'block',storageState:stored})
  const snapshot=async ctx=>{
    const state=await ctx.storageState()
    const cookies=state.cookies.filter(allowed)
    if(!cookies.length) fail('expired')
    const origins=state.origins.filter(o=>o.origin===site)
    note(origins.length?'first-party storage present':'no first-party storage')
    return {cookies,origins:reporting?[]:origins}
  }
  if (!req.cookies) {
    const ctx=await open({cookies:[],origins:[]})
    try {
      const page=ctx.pages()[0]??await ctx.newPage()
      await page.goto(loginURL,{waitUntil:'domcontentloaded',timeout:25000}).catch(()=>fail('network'))
      const auto=await prepare(page,req.user,req.password).catch(e=>fail(e.message==='invalid'?'invalid':'form'))
      req.user=req.password=''
      first=await waitForShop(ctx,end,auto,false,req.shop,req.exclude)
      cookies=await snapshot(ctx)
      note('first session ready')
    } finally {await ctx.close().catch(()=>{})}
  } else cookies=unpack(req.cookies)
  if (!cookies.cookies.length) fail('expired')
  // Prove the saved state works without a password or the first tab.
  note('restore started')
  const fresh=await open(cookies)
  try {
    const page=fresh.pages()[0]??await fresh.newPage()
    await page.goto(home,{waitUntil:'domcontentloaded',timeout:25000}).catch(()=>fail('network'))
    const next=await waitForShop(fresh,Math.min(end,Date.now()+45000),false,true,first?.shop||req.shop)
    if (first && (first.shop!==next.shop || first.account!==next.account)) fail('mismatch')
    note('restored')
    return {...next,verified_at:0,cookies:packed(await snapshot(fresh))}
  } finally {await fresh.close().catch(()=>{})}
}

if (!import.meta.url.endsWith('/worker.mjs') && !process.argv[1] && !process.stdin.isTTY && !process.stdout.isTTY) {
  let browser, timer, result
  try {
    let line=''
    for await(const chunk of process.stdin) line+=chunk.toString('utf8')
    const req=JSON.parse(line)
    try {writeFileSync(diagnostic,'');reporting=true}catch{}
    note(req.cookies?'checking session':req.shop?'login with target':'login without target')
    line=''
    timer=setTimeout(()=>process.exit(1),(req.timeout+35)*1000)
    if(!req.profile)fail('browser')
    const start=async opts=>{
      browser=await nativeProfile(req.profile,opts)
      return browser
    }
    result={session:await execute(null,req,start)}
  } catch(e) {
    result={error:['browser','form','timeout','invalid','closed','identity','mismatch','expired','network','too_large','duplicate'].includes(e.message)?e.message:'closed'}
  } finally {
    await browser?.close().catch(()=>{})
    clearTimeout(timer)
  }
  note(result.error?'error '+result.error:'complete')
  process.stdout.write(JSON.stringify(result))
}
