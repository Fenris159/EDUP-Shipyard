use super::{Path, SCHEME, STORAGE};
use std::{
    fs,
    io::ErrorKind,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

fn dpapi(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(STORAGE.into());
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

pub fn load(folder: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(folder.join("frontier.dpapi")) {
        Ok(data) => dpapi(&data, false).map(Some),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        _ => Err(STORAGE.into()),
    }
}

pub fn save(folder: &Path, data: Option<&[u8]>) -> Result<(), String> {
    let path = folder.join("frontier.dpapi");
    if let Some(bytes) = data {
        crate::atomic_write(&path, &dpapi(bytes, true)?)
            .map_err(|_| "Cannot save Frontier authorization. Check the config folder.".into())
    } else {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            _ => Err("Cannot remove Frontier authorization. Check the config folder.".into()),
        }
    }
}

pub fn protocol(register: bool) -> Result<(), String> {
    if crate::registry::protocol(SCHEME, register) {
        Ok(())
    } else {
        Err("Cannot change the Frontier link handler. Check registry permissions.".into())
    }
}

#[test]
fn dpapi_keeps_large_credentials_encrypted_and_removes_them_on_unlink() {
    let tmp = tempfile::tempdir().unwrap();
    let data = vec![b'x'; 4096];
    save(tmp.path(), Some(&data)).unwrap();
    let encrypted = fs::read(tmp.path().join("frontier.dpapi")).unwrap();
    assert!(!encrypted.windows(data.len()).any(|w| w == data));
    assert!(load(tmp.path()).unwrap().as_deref() == Some(data.as_slice()));
    save(tmp.path(), None).unwrap();
    assert!(load(tmp.path()).unwrap().is_none());
}
