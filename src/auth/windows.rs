use super::Result;
use std::{
    ffi::c_void,fs::File,os::windows::{io::{AsRawHandle,FromRawHandle},fs::OpenOptionsExt},
    mem::size_of,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
};

pub(super) fn stdin_is_pipe() -> bool {
    unsafe { GetFileType(std::io::stdin().as_raw_handle()) == FILE_TYPE_PIPE }
}

struct Local(*mut c_void);
impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}
fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}
const ACL_ERROR: &str = "private_directory_required";

pub(super) fn regular(p: &Path, dir: bool) -> Result<()> {
    let m = p.symlink_metadata().map_err(|_| ACL_ERROR)?;
    if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || m.is_dir() != dir {
        return Err(ACL_ERROR);
    }
    Ok(())
}

// Volume + file ID survive a same-volume rename. Query metadata only; no
// browser preference, session or credential contents are opened or parsed.
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Clone)]
pub(super) struct DirectoryId(u64, [u8; 16]);

pub(super) fn directory_id(path: &Path) -> Result<DirectoryId> {
    regular(path, true)?;
    let handle = std::fs::File::options()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| ACL_ERROR)?;
    let meta = handle.metadata().map_err(|_| ACL_ERROR)?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(ACL_ERROR);
    }
    file_id(&handle)
}
pub(super) fn file_id(handle:&File)->Result<DirectoryId>{
    let mut info = FILE_ID_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 || info.FileId.Identifier == [0; 16] {
        return Err(ACL_ERROR);
    }
    Ok(DirectoryId(info.VolumeSerialNumber, info.FileId.Identifier))
}

// Create with a protected DACL from the outset. Never take ownership of an existing path.
pub(super) fn private_root(p: &Path) -> Result<()> {
    private(p,true,true).map(drop)
}
// Hold a no-delete handle while validating ownership and reading the same object.
pub(super) fn private(p:&Path,dir:bool,create:bool)->Result<File>{
    if !p.is_absolute()
        || !matches!(p.components().next(), Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)))
    {
        return Err(ACL_ERROR);
    }
    for parent in p.ancestors().skip(1) {
        regular(parent, true)?;
    }
    let path = wide(p);
    unsafe {
        // GetCurrentProcessToken() pseudo handle on Windows 10+.
        let mut buf = [0usize; 128];
        let mut used = 0;
        if GetTokenInformation(
            -4isize as _,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of::<[usize; 128]>() as u32,
            &mut used,
        ) == 0
        {
            return Err(ACL_ERROR);
        }
        let sid = (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid;
        if create && !p.try_exists().map_err(|_| ACL_ERROR)? {
            let mut str_sid = null_mut();
            if ConvertSidToStringSidW(sid, &mut str_sid) == 0 {
                return Err(ACL_ERROR);
            }
            let _sid = Local(str_sid.cast());
            let mut len = 0;
            while *str_sid.add(len) != 0 {
                len += 1;
            }
            let user = String::from_utf16(std::slice::from_raw_parts(str_sid, len))
                .map_err(|_| ACL_ERROR)?;
            let inheritance=if dir{"OICI"}else{""};
            let text: Vec<u16> = format!("O:{user}D:P(A;{inheritance};FA;;;{user})\0")
                .encode_utf16()
                .collect();
            let mut desc = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION,
                &mut desc,
                null_mut(),
            ) == 0
            {
                return Err(ACL_ERROR);
            }
            let _desc = Local(desc);
            let attr = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
                lpSecurityDescriptor: desc,
                bInheritHandle: 0,
            };
            if !dir {
                let h=CreateFileW(path.as_ptr(),FILE_GENERIC_READ|FILE_GENERIC_WRITE,0,&attr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,null_mut());
                if h==windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE{return Err(ACL_ERROR)}
                return Ok(File::from_raw_handle(h))
            }
            if CreateDirectoryW(path.as_ptr(), &attr) == 0
                && std::io::Error::last_os_error().kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(ACL_ERROR);
            }
        }
        regular(p,dir)?;
        let file=File::options().read(true).share_mode(if dir{FILE_SHARE_READ|FILE_SHARE_WRITE}else{FILE_SHARE_READ}).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|if dir{FILE_FLAG_BACKUP_SEMANTICS}else{0}).open(p).map_err(|_|ACL_ERROR)?;
        let meta=file.metadata().map_err(|_|ACL_ERROR)?;
        if meta.is_dir()!=dir || meta.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err(ACL_ERROR)}
        let mut info=BY_HANDLE_FILE_INFORMATION::default();
        if !dir && (GetFileInformationByHandle(file.as_raw_handle(),&mut info)==0 || info.nNumberOfLinks!=1){return Err(ACL_ERROR)}
        let (mut desc, mut owner, mut acl) = (null_mut(), null_mut(), null_mut());
        if GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut desc,
        ) != 0
        {
            return Err(ACL_ERROR);
        }
        let _desc = Local(desc);
        let (mut flags, mut revision, mut ace) = (0, 0, null_mut());
        if owner.is_null()
            || EqualSid(owner, sid) == 0
            || acl.is_null()
            || (*acl).AceCount != 1
            || GetSecurityDescriptorControl(desc, &mut flags, &mut revision) == 0
            || flags & SE_DACL_PROTECTED == 0
            || GetAce(acl, 0, &mut ace) == 0
        {
            return Err(ACL_ERROR);
        }
        let rule = &*(ace as *const ACCESS_ALLOWED_ACE);
        if rule.Header.AceType != 0
            || rule.Header.AceFlags != if dir{3}else{0}
            || rule.Mask != FILE_ALL_ACCESS
            || EqualSid(std::ptr::addr_of!(rule.SidStart) as _, sid) == 0
        {
            return Err(ACL_ERROR);
        }
    Ok(file)
    }
}
