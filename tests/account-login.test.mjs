import test from 'node:test'
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {readFileSync} from 'node:fs'
import {chromium} from 'playwright-core'
import {loginPage,restoreChoice} from '../packages/kuaishou/kuaishou-login.mjs'
import {signInStep} from '../packages/wangdiantong/wdt-signin.mjs'

test('旺店通只在官网填写一次，首次选企业由本人确认',async()=>{
  const browser=await chromium.launch({headless:true,channel:'chromium',chromiumSandbox:true})
  try {
    const page=await browser.newPage({serviceWorkers:'block'})
    await page.route('**/*',r=>r.fulfill({contentType:'text/html; charset=utf-8',body:
      '<input name="merchantId" placeholder="卖家账号/主账号"><input placeholder="账号名/手机号"><input type="password" name="password"><button onclick="window.__filled=[...document.querySelectorAll(\'input\')].map(e=>e.value);document.body.innerHTML=\'请选择企业<button id=tenant>演示企业</button>\'">登录</button>'}))
    const job={seller:'fixture-seller',user:'fixture',password:'synthetic-only'}
    await page.goto('https://login.huice.com.invalid/')
    await signInStep(page,job)
    assert.equal(await page.locator('input[type=password]').inputValue(),'')
    assert.equal(await page.locator('input[name="merchantId"]').inputValue(),'')
    await page.goto('https://login.huice.com/')
    await signInStep(page,job)
    assert.equal(job.submitted,true)
    assert.equal(job.password,'')
    assert.equal(job.seller,'')
    assert.deepEqual(await page.evaluate(()=>window.__filled),['fixture-seller','fixture','synthetic-only'])
    await page.evaluate(()=>document.querySelector('#tenant').onclick=()=>document.title='selected')
    await signInStep(page,job)
    assert.equal(await page.title(),'')
    await page.locator('#tenant').click()
    assert.equal(await page.title(),'selected')
  }finally{await browser.close()}
})

test('旺店通缺少任一登录项时不填写，按钮不可用时不误报提交',async t=>{
  const browser=await chromium.launch({headless:true,channel:'chromium',chromiumSandbox:true})
  t.after(()=>browser.close())
  const page=await browser.newPage({serviceWorkers:'block'})
  // Keep the official origin for the form guard. Every request is fulfilled locally.
  await page.route('**/*',route=>route.fulfill({contentType:'text/html; charset=utf-8',body:
    '<input name="merchantId"><input placeholder="账号名/手机号"><input type="password">'+
    '<button onclick="document.title=1">登录</button>'}))
  const open=async()=>{
    await page.goto('https://login.huice.com/')
    assert.equal(new URL(page.url()).origin,'https://login.huice.com')
    assert.equal(await page.locator('input:visible').count(),3)
  }
  const credentials=()=>({seller:'demo-seller',user:'demo-user',password:'fixture-only'})
  for(const key of ['seller','user','password']){
    await open()
    const job=credentials()
    delete job[key]
    assert.equal(await signInStep(page,job),'wait')
    assert.equal(job.submitted,false)
    assert.deepEqual(await page.locator('input').evaluateAll(nodes=>nodes.map(n=>n.value)),['','',''])
    assert.equal(await page.title(),'')
  }
  for(const state of ['disabled','missing','duplicate']){
    await open()
    await page.locator('button').evaluate((button,state)=>{
      if(state==='disabled')button.disabled=true
      if(state==='missing')button.remove()
      if(state==='duplicate')button.after(button.cloneNode(true))
    },state)
    const job=credentials()
    await signInStep(page,job)
    assert.equal(job.submitted,false)
    assert.equal(job.password,'')
    assert.equal(await page.title(),'')
    await page.locator('input[name=merchantId]').fill('manual-edit')
    await signInStep(page,job)
    assert.equal(await page.locator('input[name=merchantId]').inputValue(),'manual-edit')
    assert.equal(job.submitted,false)
  }
})

test('快手多店选择等待本人操作，超过五秒或同名时不猜店铺', async t => {
  let now=0, closed=false
  t.mock.method(Date,'now',()=>now)
  const choices={filter(){return this},count:async()=>1,first(){return this},click:()=>assert.fail('unexpected selection')}
  const page={
    goto:async()=>{},isClosed:()=>closed,url:()=> 'https://login.kwaixiaodian.com/',
    evaluate:async()=>{now+=6000; if(now>12000)closed=true; return {selector:true}},
    locator:()=>choices,getByText:()=>choices
  }
  await assert.rejects(loginPage(page,{timeout:60}),{message:'window_interrupted'})
  assert.ok(now>12000)
  now=0;closed=false
  choices.count=async()=>2
  await assert.rejects(loginPage(page,{timeout:60,shop:'测试店',shopId:'123'}),{message:'shop_selector_required'})
  let picked=false
  choices.count=async()=>1
  choices.click=async()=>{picked=true}
  assert.equal(await restoreChoice(page,'测试店'),true)
  assert.equal(picked,true)
})

test('旺店通首次由本人选企业，重登只选原企业，同名时不点击',async()=>{
  let count=1,clicks=0
  const option={filter(){return this},count:async()=>count,click:async()=>{clicks++}}
  const page={url:()=> 'https://login.huice.com/',evaluate:async()=>({picker:true}),
    getByText:(name,opts)=>{assert.equal(name,'演示企业');assert.equal(opts.exact,true);return option}}
  await signInStep(page,{})
  assert.equal(clicks,0)
  const job={name:'演示企业',tenant:'123'}
  count=2
  assert.equal(await signInStep(page,job),'tenant_ambiguous')
  assert.equal(clicks,0)
  count=1
  await signInStep(page,job)
  await signInStep(page,job)
  assert.equal(clicks,1)
})

test('旺店通登录窗口关闭立即返回，进度与 JSON 分开且无敏感字段',()=>{
  const cwd=new URL('../packages/wangdiantong/',import.meta.url)
  const entry=readFileSync(new URL('wdt-login.mjs',cwd),'utf8')
  const stub=`
    import {chromium as fixture} from 'playwright-core'
    fixture.launchPersistentContext=async()=>({
      pages:()=>[{isClosed:()=>true,goto:async()=>{}}],
      cookies:()=>{throw Error('must not read cookies')}, close:async()=>{}
    })
  `
  const child=spawnSync(process.execPath,['--input-type=module','-e',stub+entry],{
    cwd,input:JSON.stringify({profile:'fixture-secret',timeout:600}),
    env:{...process.env,OMNISHOP_LOGIN_PROGRESS:'1'},encoding:'utf8',timeout:8000
  })
  assert.equal(child.status,0,child.stderr)
  assert.deepEqual(JSON.parse(child.stdout),{ok:false,reason:'window_interrupted'})
  assert.deepEqual(child.stderr.trim().split(/\r?\n/),['login:opening','login:manual_login'])
})
