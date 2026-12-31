import assert from 'node:assert/strict'
import test from 'node:test'
import {trusted,decide,login} from '../packages/kuaishou/kuaishou-login.mjs'

test('拒绝伪装登录域、重复提交、拒绝和歧义选店',()=>{
  assert.equal(trusted('blob:https://s.kwaixiaodian.com/fixture'),false)
  for(const url of ['http://s.kwaixiaodian.com','https://s.kwaixiaodian.com.bad.invalid','https://u@s.kwaixiaodian.com','about:blank'])assert.equal(trusted(url),false)
  const form={users:1,passwords:1,buttons:1}
  assert.equal(decide(form,{}),'submit')
  assert.equal(decide(form,{submit:true}),'wait')
  assert.equal(decide({...form,denied:true},{}),'denied')
  assert.equal(decide({...form,challenge:true},{}),'wait')
  assert.equal(decide({picker:true,matches:2},{}),'ambiguous')
  assert.equal(decide({picker:true,matches:0},{}),'wait')
  assert.equal(decide({picker:true,matches:1},{select:true}),'wait')
})
test('合成登录流程完成一次填写、验证码等待、精确选店和两次店名确认',async()=>{
  let stage=0,steps=[]
  const item=(name,count)=>({count:async()=>count,filter(){return this},isEnabled:async()=>true,
    async fill(value){assert.equal(value,name);steps.push(name)},
    async click(){steps.push(name);stage++}})
  const page={isClosed:()=>false,url:()=> 'https://s.kwaixiaodian.com/',frames:()=>[page],
    locator(s){
      if(s.startsWith('form:'))return {allInnerTexts:async()=>[['账号密码登录','登录','请完成安全验证','请选择登录店铺',''][stage]]}
      if(s.startsWith('header'))return {and:()=>item('selected',Number(stage===4))}
      if(s.startsWith('iframe')){if(stage===2){stage++;return item('captcha',1)}return item('captcha',0)}
      return item(s.startsWith('input[type=password]')?'fixture-pass':'fixture-user',Number(stage===1))
    },getByText(text,opts){
      if(typeof text==='string'){assert.equal(opts.exact,true);assert.equal(text,'测试店');return item('select',Number(stage>=3))}
      return item(stage===0?'tab':'submit',Number(text.test(stage===0?'账号密码登录':'登录')))
    }}
  const data={user:'fixture-user',password:'fixture-pass',shop:'测试店'}
  assert.equal(await login(page,data,8),'shop_selected')
  assert.deepEqual(steps,['tab','fixture-user','fixture-pass','submit','select'])
  assert.equal(data.password,'')
})

test('不同页面的店名不能合并为两次确认，验证码会重置确认',async()=>{
  let tick=-1
  const pages=['/a','/b','/b','/b','/b']
  const item=n=>({count:async()=>n,filter(){return this}})
  const page={isClosed:()=>{tick++;return tick>=pages.length},frames:()=>[page],
    url:()=>`https://s.kwaixiaodian.com${pages[tick]}`,
    locator(s){
      if(s.startsWith('form:'))return {allInnerTexts:async()=>[]}
      if(s.startsWith('header'))return {and:()=>item(1)}
      return item(Number(s.startsWith('iframe')&&tick===2))
    },getByText:()=>item(0)}
  assert.equal(await login(page,{shop:'测试店'},8),'shop_selected')
  assert.equal(tick,4)
})

test('登录后的选店铺页会先点店名再点确认进入',async()=>{
  let stage=0,steps=[]
  const texts=['账号密码登录','登录','登录','请选择登录店铺','请选择登录店铺','']
  const item=(name,count)=>({count:async()=>count,filter(){return this},
    async fill(value){assert.equal(name,value.startsWith('fixture')?name:'测试店');steps.push(name)},
    async click(){steps.push(name);stage++}})
  const page={isClosed:()=>false,url:()=> 'https://s.kwaixiaodian.com/zone/home',frames:()=>[page],
    locator(s){
      if(s.startsWith('form:'))return {allInnerTexts:async()=>[texts[stage]??'']}
      if(s.startsWith('header'))return {and:()=>item('selected',Number(stage>=5))}
      if(s.startsWith('iframe')){if(stage===2){stage++;return item('captcha',0)}return item('captcha',0)}
      return item(s.startsWith('input[type=password]')?'fixture-pass':'fixture-user',Number(stage===1))
    },getByText(text,opts){
      if(typeof text==='string'){assert.equal(opts.exact,true);assert.equal(text,'测试店');return item('select',Number(stage===3))}
      if(text.source.includes('我是员工'))return item('employee',0)
      if(text.source.includes('账号密码登录'))return item('tab',Number(stage===0))
      if(text.test('确定'))return item('confirm',Number(stage===4))
      return item('submit',Number(stage===1))
    }}
  const data={user:'fixture-user',password:'fixture-pass',shop:'测试店'}
  assert.equal(await login(page,data,8),'shop_selected')
  assert.deepEqual(steps,['tab','fixture-user','fixture-pass','submit','select','confirm'])
})
