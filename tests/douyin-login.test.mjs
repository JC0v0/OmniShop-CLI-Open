import {chromium} from 'playwright-core'
import {execute,prepare,confirmPolicy,chooseShop,unpack} from '../packages/douyin/worker.mjs'
import assert from 'node:assert/strict'
const site='https://fxg.jinritemai.com'
const login=site+'/login/common'
const home=site+'/ffa/mshop/homepage/index'
const browser=await chromium.launch({channel:'chromium',chromiumSandbox:true,headless:true})
try {
  if(process.argv.includes('--page-only')){
    const p=await browser.newPage()
    await p.goto(login,{waitUntil:'domcontentloaded'})
    await p.getByText('邮箱登录',{exact:true}).first().click()
    await p.locator('input[name=email]:visible').waitFor()
    assert.equal(await p.locator('input[type=password][name=password]:visible').count(),1)
    assert.equal(await p.locator('button.account-center-action-button:visible').count(),1)
    assert.equal(await confirmPolicy(p),true)
    assert.equal(await p.locator('[class*="policyWrapper"] input[type=checkbox]').isChecked(),true)
    assert.equal(await confirmPolicy(p),true)
    assert.equal(await p.locator('[class*="policyWrapper"] input[type=checkbox]').isChecked(),true)
    console.log('PASS live login page, no input or submission')
  } else {
    let mode='success', submits=0, contexts=0
    const req=()=>({user:'demo@example.invalid',password:'local-test-only',timeout:12,cookies:''})
    const makeContext=async opts=>{
      const ctx=await browser.newContext(opts)
      const index=++contexts
      await ctx.route('**/*',async route=>{
        const url=route.request().url()
        const html=body=>route.fulfill({contentType:'text/html; charset=utf-8',body})
        if(url===login)return html('<button onclick="document.querySelector(\'section\').hidden=false">邮箱登录</button><input name=mobile type=number><section hidden><input name=email><input name=password type=password><input type=checkbox><button class=account-center-action-button onclick="location.href=\'/test-confirm\'">登录</button></section>')
        if(url===site+'/test-confirm'){
          submits++
          return html('<p>安全验证</p><button onclick="location.href=\'/test-complete\'">本人验证</button>')
        }
        if(url===site+'/test-complete'){
          await ctx.addCookies([{url:site,name:'fixture',value:'synthetic-only',secure:true,httpOnly:true}])
          return html('<script>localStorage.setItem("test","roundtrip");location.replace("'+home+'")</script>')
        }
        if(url===home){
          if(mode==='expired' || !(await route.request().headerValue('cookie'))?.includes('fixture=synthetic-only'))
            return html('<script>location.replace("'+login+'")</script>')
          return html('<div class="nav-menu_normalHeader__x nav-menu_newNavBar__y"><div class="index_userName__x">'+(mode==='swap' && index===2?'另一家店':'测试专卖店')+'</div><div>专卖店</div><span class=accountName>测试员</span>电商罗盘</div>')
        }
        await route.abort()
      })
      if(index===1 && mode!=='expired')ctx.on('page',async page=>{
        if (mode==='close') {await page.waitForSelector('input[name=password]:visible');await page.waitForTimeout(200);await page.close();return}
        await page.waitForSelector('input[name=password]:visible')
        await page.waitForFunction(()=>document.querySelector('input[name=password]').value==='local-test-only')
        assert.equal(await page.inputValue('input[name=email]'),'demo@example.invalid')
        await page.waitForTimeout(400)
        assert.equal(submits,0)
        await page.check('input[type=checkbox]')
        await page.getByText('本人验证').click({timeout:3500})
      })
      return ctx
    }
    const saved=await execute(browser,req(),makeContext)
    assert.equal(saved.shop,'测试专卖店')
    assert.equal(unpack(saved.cookies).cookies[0].httpOnly,true)
    assert.equal(unpack(saved.cookies).origins[0].localStorage[0].value,'roundtrip')
    assert.equal(contexts,2);assert.equal(submits,1)
    assert.equal((await execute(browser,{...req(),cookies:saved.cookies},makeContext)).shop,saved.shop)
    console.log('PASS autofill, wait for agreement and verification, single submit, clean restart')
    mode='expired'
    await assert.rejects(execute(browser,{...req(),cookies:saved.cookies},makeContext),/expired/)
    mode='swap';contexts=submits=0
    await assert.rejects(execute(browser,req(),makeContext),/mismatch/)
    mode='close';contexts=submits=0
    await assert.rejects(execute(browser,req(),makeContext),/closed/)
    const p=await browser.newPage()
    await assert.rejects(prepare(p,req().user,req().password),/form/)
    await p.route('**/*',r=>r.fulfill({contentType:'text/html; charset=utf-8',body:'<main><h2>请选择要登录的店铺</h2><div class="shopList"><div class="shopItem">一号店</div><div class="shopItem">二号店</div></div></main>'}))
    await p.goto(site+'/login/select')
    await p.evaluate(()=>document.querySelectorAll('.shopItem').forEach(e=>e.onclick=()=>document.title=e.innerText))
    assert.equal(await chooseShop(p,''),false)
    assert.equal(await chooseShop(p,'号店'),false)
    assert.equal(await chooseShop(p,'二号店'),true)
    assert.equal(await p.title(),'二号店')
    await p.evaluate(()=>document.querySelector('.shopItem:last-child').remove())
    assert.equal(await chooseShop(p,''),false)
    assert.equal(await p.title(),'二号店')
    assert.equal(await chooseShop(p,'一号店'),true)
    assert.equal(await p.title(),'一号店')
    await p.evaluate(()=>{document.querySelector('.shopList').innerHTML='<div style="cursor:pointer">原先旗舰店</div><div style="cursor:pointer" aria-disabled="true">暂停旗舰店</div><div style="cursor:pointer">新增旗舰店</div>'})
    assert.equal(await chooseShop(p,''),false)
    assert.equal(await chooseShop(p,'暂停旗舰店'),false)
    console.log('PASS first login waits even for a sole shop, restore matches the saved shop only')
    console.log('PASS expired, shop mismatch, closed window, wrong origin')
  }
} finally {await browser.close()}
