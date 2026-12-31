//! One active generation. The passphrase opens the manual wrapper even when
//! the unattended file is unavailable. Switching never overwrites accounts.db.
use super::{cipher::Db,windows::{self,DirectoryId},*};
use std::io::{Read,Write};
const UNSAFE:&str="key_path_unsafe";
const INVALID:&str="generation_invalid";
const LOCKED:&str="vault_locked";
const POINTER:&str="active-v1";
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Generation{ id:String, directory:DirectoryId, key:DirectoryId, enabled:bool }
fn pointer(root:&Path)->Result<Option<Generation>>{
    let path=root.join(POINTER);
    if !path.try_exists().map_err(|_|INVALID)?{
        if root.read_dir().map_err(|_|IO)?.any(|e|e.map_or(true,|e|e.file_name().to_string_lossy().starts_with("gen-"))){return Err(INVALID)}
        return Ok(None)
    }
    regular(&path,false)?;
    if path.metadata().map_err(|_|INVALID)?.len()>2048{return Err(INVALID)}
    let gen:Generation=serde_json::from_slice(&fs::read(path).map_err(|_|INVALID)?).map_err(|_|INVALID)?;
    if !valid_key(&gen.id){return Err(INVALID)}
    Ok(Some(gen))
}
fn publish(root:&Path,g:&Generation)->Result<()>{
    let mut tmp=tempfile::NamedTempFile::new_in(root).map_err(|_|IO)?;
    serde_json::to_writer(&mut tmp,g).map_err(|_|IO)?;tmp.as_file().sync_all().map_err(|_|IO)?;
    tmp.persist(root.join(POINTER)).map_err(|_|IO)?;Ok(())
}
fn key_root(root:&Path)->PathBuf{root.with_file_name("keys223-v1")}
fn key_path(root:&Path,id:&str)->PathBuf{key_root(root).join(format!("{id}.bin"))}
fn data(root:&Path,id:&str)->PathBuf{root.join(format!("gen-{id}"))}
fn manual(root:&Path,g:Option<&Generation>,password:&[u8])->Result<Db>{
    let Some(g)=g else{return Db::open(root,password,false)};
    let path=data(root,&g.id);let _guard=windows::private(&path,true,false)?;
    let wrap=path.join("manual");let _wrap=windows::private(&wrap,true,false)?;
    let key=Db::open(&wrap,password,false)?.read(&g.id)?.ok_or(INVALID)?;
    if key.len()!=32{return Err(INVALID)}
    Db::open(&path,&key,false)
}
fn automatic(root:&Path,g:&Generation)->Result<Db>{
    if !g.enabled{return Err(LOCKED)}
    let dir=windows::private(&key_root(root),true,false).map_err(|_|UNSAFE)?;
    if windows::file_id(&dir)?!=g.directory{return Err(UNSAFE)}
    let path=key_path(root,&g.id);
    if !path.try_exists().map_err(|_|UNSAFE)?{return Err("auto_key_missing")}
    let mut f=windows::private(&path,false,false).map_err(|_|UNSAFE)?;
    if windows::file_id(&f)?!=g.key || f.metadata().map_err(|_|UNSAFE)?.len()!=32{return Err(UNSAFE)}
    let mut key=Zeroizing::new([0u8;32]);f.read_exact(&mut *key).map_err(|_|UNSAFE)?;
    let path=data(root,&g.id);let _guard=windows::private(&path,true,false)?;
    let db=Db::open(&path,&*key,false)?;db.check()?;Ok(db)
}
fn fresh(root:&Path,source:&Db,password:&[u8])->Result<Generation>{
    source.check()?;
    let mut key=Zeroizing::new([0u8;32]);getrandom::fill(&mut *key).map_err(|_|IO)?;
    let mut entropy=[0u8;32];getrandom::fill(&mut entropy).map_err(|_|IO)?;
    let id=format!("{:x}",Sha256::digest(entropy));
    let directory=windows::private(&key_root(root),true,true).map_err(|_|UNSAFE)?;
    let dest=data(root,&id);let file=key_path(root,&id);
    if file.try_exists().map_err(|_|IO)?||dest.try_exists().map_err(|_|IO)?{return Err(CONFLICT)}
    let result=(||{
        let _data=windows::private(&dest,true,true)?;
        let db=Db::open(&dest,&*key,true)?;source.transfer(&db,false)?;drop(db);
        let wrap=dest.join("manual");let _wrap=windows::private(&wrap,true,true)?;
        let recovery=Db::open(&wrap,password,true)?;recovery.save(&id,&*key)?;drop(recovery);
        let mut writer=windows::private(&file,false,true).map_err(|_|UNSAFE)?;
        writer.write_all(&*key).map_err(|_|IO)?;writer.sync_all().map_err(|_|IO)?;
        let g=Generation{id:id.clone(),directory:windows::file_id(&directory)?,key:windows::file_id(&writer)?,enabled:true};drop(writer);
        source.transfer(&manual(root,Some(&g),password)?,true)?;
        source.transfer(&automatic(root,&g)?,true)?;
        publish(root,&g)?;Ok(g)
    })();
    if result.is_err(){let _=fs::remove_file(file);let _=fs::remove_dir_all(dest);}
    result
}
// All cooperating processes hold a shared lease for the entire request. A
// migration/disable/rotation requires exclusive access before reading the source.
pub(super) fn run(root:PathBuf,cli:&Cli,secret:Option<&[u8]>)->Result<Value>{
    let init=matches!(cli.command,Command::Auth(AuthCommand::Init));
    let change=matches!(cli.command,Command::Auth(AuthCommand::Auto{..}));
    let probe=matches!(cli.command,Command::Auth(AuthCommand::Probe));
    if !root.try_exists().map_err(|_|IO)? && !init{return Err(LOCKED)}
    let _root=windows::private(&root,true,init)?;
    if init {return Vault::open(root,secret.ok_or(LOCKED)?,true)?.command(&cli.command,None)}
    let lp=root.join("generation.lock");if lp.try_exists().map_err(|_|IO)?{regular(&lp,false)?;}
    let lease=File::options().create(true).truncate(false).read(true).write(true).open(lp).map_err(|_|IO)?;
    if change{lease.try_lock()}else{lease.try_lock_shared()}.map_err(|_|"vault_busy")?;
    let mut current=pointer(&root)?;
    if let Command::Auth(AuthCommand::Auto{operation,confirm})=&cli.command{
        if !confirm{return Err("confirmation_required")}
        let password=secret.ok_or(LOCKED)?;
        let db=manual(&root,current.as_ref(),password)?;
        db.check()?;
        let mut cleanup=false;
        match operation.as_str(){
            "disable"=>{let g=current.as_mut().ok_or(LOCKED)?;g.enabled=false;publish(&root,g)?;},
            "enable"|"rotate"=>{
                if operation=="enable" && current.as_ref().is_some_and(|g|g.enabled){return Err("already_enabled")}
                if operation=="rotate" && current.is_none(){return Err(LOCKED)}
                fresh(&root,&db,password)?;
            },
            _=>return Err("invalid_arguments"),
        }
        if let Some(g)=current{
            let p=key_path(&root,&g.id);
            if p.try_exists().unwrap_or(true){
                let remove=||->Result<()>{let dir=windows::private(&key_root(&root),true,false)?;let f=windows::private(&p,false,false)?;
                    if windows::file_id(&dir)?!=g.directory || windows::file_id(&f)?!=g.key{return Err(UNSAFE)}
                    drop(f);fs::remove_file(p).map_err(|_|IO)};
                cleanup=remove().is_err();
            }
        }
        return Ok(json!({"automatic_unlock":operation!="disable","retired_key_cleanup_pending":cleanup,"http_authorized":false}))
    }
    let db=if let Some(password)=secret{manual(&root,current.as_ref(),password)?}else{automatic(&root,current.as_ref().ok_or(LOCKED)?)?};
    if probe{return Ok(json!({"vault":"unlocked","automatic_unlock":secret.is_none(),"http_authorized":false}))}
    Vault(root,db).command(&cli.command,cli.binding.as_deref())
}
