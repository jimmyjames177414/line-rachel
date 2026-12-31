//! touches: windows, keyring
//! Keys for AI services live in Windows' own Credential Manager, never in a file.
use super::wide;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Security::Credentials::*;

fn name(of: &str) -> String {
    format!("Talk It Done Desktop/{of}")
}
pub fn get(of: &str) -> Option<String> {
    unsafe {
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        CredReadW(wide(&name(of)).ptr(), CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let c = &*p;
        let b = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        let s = String::from_utf8(b.to_vec()).ok();
        CredFree(p as *const _);
        s.filter(|s| !s.is_empty())
    }
}
pub fn set(of: &str, key: &str) -> Result<(), String> {
    let mut n = wide(&name(of));
    let mut user = wide("key");
    let mut blob = key.as_bytes().to_vec();
    let c = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: n.mut_ptr(),
        LastWritten: FILETIME::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: user.mut_ptr(),
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }.map_err(|e| e.message().to_string())
}
pub fn forget(of: &str) {
    unsafe {
        let _ = CredDeleteW(wide(&name(of)).ptr(), CRED_TYPE_GENERIC, None);
    }
}
