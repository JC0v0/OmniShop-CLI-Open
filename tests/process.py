"""Only fresh, local test files. Never invoke login, an existing output, or a daemon."""
from pathlib import Path
import tempfile,shutil,json,subprocess,os,hashlib,re
base=Path(__file__).resolve().parents[1]
audit=Path(__file__).parent.resolve()
with tempfile.TemporaryDirectory(dir=audit) as tmp:
    root=Path(tmp); state=root/'empty'; env={k:os.environ[k] for k in ('SystemRoot','WINDIR')}
    env.update(PATH='',TEMP=tmp,TMP=tmp,USERPROFILE=tmp,LOCALAPPDATA=tmp,APPDATA=tmp,XSF_SANDBOX_ROOT=str(state),BROWSER=str(root/'absent.exe'))
    cli='omnishop.exe'
    for filename in [cli]:
        src=base/filename
        shutil.copyfile(src,root/filename)
        print(filename,hashlib.sha256(src.read_bytes()).hexdigest())
    def call(exe,args=(),request=None,ok=False,help=False):
        cp=subprocess.run([root/exe,*args],input=json.dumps(request)+'\n',capture_output=True,text=True,encoding='utf8',timeout=8,cwd=root,env=env)
        assert (cp.returncode==0)==ok,(exe,args,cp.returncode,cp.stdout,cp.stderr)
        if help:
            assert not re.search(r'simulate|--browser|--visible|--auto-relogin|--page-timeout|--captcha-wait|--relogin-wait|模拟|回放',cp.stdout)
            print('PASS help',exe,*args);return
        body=json.loads(cp.stdout);print('PASS',exe,*args,request,cp.returncode,body.get('error','ok'))
        return body
    for cmd in ['','auth','auth status','auth remove','collect','douyin get','stockin warehouses','stockin sku','stockin list','stockin check','stockin detail']:
        call(cli,cmd.split()+['--help'],ok=True,help=True)
    for cmd in ['account','account add','account manage','account login','account check','account relogin']:
        call(cli,cmd.split()+['--help'],ok=True,help=True)
    for cmd in ['account add','account manage','account login','account add-shop','account add --platform pdd --quiet']:
        assert call(cli,cmd.split())['error']['code']=='interactive_required'
    for platform in ['pdd','wdt','ks','douyin','拼多多','快手','旺店通','抖店']:
        assert call(cli,['account','check','--platform',platform,'--shop','不存在的测试店'])['error']['code']=='shop_not_found'
    assert call(cli,['account','relogin','--platform','pdd','--shop','测试店','--binding','a'*64])['error']['code']=='invalid_arguments'
    for cmd in ['sync --help','invoices --help','collect --sync','reviews auto-reply --help','reviews auto-reply --platform douyin --all --dry-run','stockin create --help','stockin create --warehouse W --items-file absent.json --dry-run','stockin list --draft','stockin upload']:
        assert call(cli,cmd.split())['error']['code']=='invalid_arguments'
    for cmd in ['collect --all --no-sync','stockin warehouses']+['collect --platform '+p for p in ['douyin','pinduoduo','kuaishou','wangdiantong']]:
        assert call(cli,cmd.split())['error']['code']=='authorization_missing'
    for cmd in ['collect --browser-only','collect --browser absent','collect --auto-relogin','collect --captcha-wait 1','stockin warehouses --relogin-wait 1','collect --visible','collect --page-timeout 60','open --platform pinduoduo --shop X']:
        assert call(cli,cmd.split())['error']['code']=='browser_forbidden'
    for mode in ['simulate','browser','mixed','replay','unknown']:
        assert call(cli,['--mode',mode,'collect'])['error']['code']=='invalid_arguments'
    anon='a'*64
    for cmd in ['shops','auth list','auth init','cred list','auth status --binding '+anon,'auth remove --confirm --binding '+anon,'collect --platform douyin --binding '+anon]:
        assert call(cli,cmd.split())['error']['code']=='vault_locked'
    for cmd in ['auth remove --binding '+anon,'auth status --binding name','auth list --binding '+anon,'cred get --platform douyin --shop X']:
        assert call(cli,cmd.split())['error']['code'] in ('confirmation_required','binding_required','invalid_arguments','legacy_login_forbidden')
    assert not (root/'data/auth223-v1').exists() and not state.exists()
