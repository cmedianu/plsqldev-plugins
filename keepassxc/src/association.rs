//! The plug-in's associations with KeePassXC databases, kept in
//! %APPDATA%\plsqldev-plugins\keepassxc-association.dat.
//!
//! An association (approved once by the user in KeePassXC) lets the plug-in read entries while
//! that database is unlocked, so the file is encrypted with Windows DPAPI: only the same Windows
//! user on the same machine can read it. KeePassXC keeps one association per database, so the
//! file holds one per line (`id<TAB>key`). Revoke one in KeePassXC under Database Settings >
//! Browser Integration.

use crate::protocol::Association;

const FILE: &str = "keepassxc-association.dat";

pub fn load() -> Vec<Association> {
    let path = plsqldev_core::config::dir().join(FILE);
    let Ok(sealed) = std::fs::read(path) else { return Vec::new() };
    let Ok(plain) = dpapi::unprotect(&sealed) else { return Vec::new() };
    let text = String::from_utf8_lossy(&plain);
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(id, key)| Association::from_parts(id, key).ok())
        .collect()
}

pub fn save(all: &[Association]) -> Result<(), String> {
    let text: String = all.iter().map(|a| format!("{}\t{}\n", a.id, a.secret_b64())).collect();
    let sealed = dpapi::protect(text.as_bytes())?;
    let dir = plsqldev_core::config::dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    std::fs::write(dir.join(FILE), sealed).map_err(|e| format!("cannot save the KeePassXC association: {e}"))
}

#[cfg(windows)]
mod dpapi {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec() };
        unsafe { LocalFree(blob.pbData.cast()) };
        v
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        let ok = unsafe {
            CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 {
            return Err("could not encrypt the KeePassXC association (DPAPI)".into());
        }
        Ok(take(out))
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        let ok = unsafe {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 {
            return Err("could not decrypt the KeePassXC association (DPAPI)".into());
        }
        Ok(take(out))
    }
}

/// The plug-in runs on Windows only; elsewhere (unit tests) associations are not stored.
#[cfg(not(windows))]
mod dpapi {
    pub fn protect(_: &[u8]) -> Result<Vec<u8>, String> {
        Err("associations are stored only on Windows".into())
    }

    pub fn unprotect(_: &[u8]) -> Result<Vec<u8>, String> {
        Err("associations are stored only on Windows".into())
    }
}
