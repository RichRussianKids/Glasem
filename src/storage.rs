use anyhow::{Context, Result, ensure};
use grammers_session::{Session, SessionData, storages::MemorySession, types::DcOption};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

pub fn path(file: &str) -> Result<PathBuf> {
    let dir = crate::accounts::dir()?;
    Ok(dir.join(file))
}

pub(crate) fn dpapi(mut bytes: Vec<u8>, encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: input is backed by bytes for this call. DPAPI owns the output
    // until we copy it and release the allocation with LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

const FILE: &str = "session.bin";
#[derive(Serialize, Deserialize)]
struct Saved {
    api_id: i32,
    dc: DcOption,
}

pub fn load() -> Result<Option<(i32, MemorySession)>> {
    let file = path(FILE)?;
    if !file.try_exists()? {
        return Ok(None);
    }
    let saved: Saved = serde_json::from_slice(&dpapi(fs::read(file)?, false)?)?;
    let mut data = SessionData {
        home_dc: saved.dc.id,
        ..Default::default()
    };
    data.dc_options.insert(saved.dc.id, saved.dc);
    Ok(Some((saved.api_id, data.into())))
}

pub fn save(api_id: i32, session: &MemorySession) -> Result<()> {
    let dc = session
        .dc_option(session.home_dc_id()?)?
        .context(crate::lang::t("No data center", "Нет дата-центра"))?;
    ensure!(
        dc.auth_key.is_some(),
        crate::lang::t("Missing session key", "Нет ключа сеанса")
    );
    let bytes = dpapi(serde_json::to_vec(&Saved { api_id, dc })?, true)?;
    let temp = path("session.tmp")?;
    fs::write(&temp, bytes)?;
    fs::rename(temp, path(FILE)?)?;
    Ok(())
}

pub fn clear() -> Result<()> {
    let _ = fs::remove_file(path("label.bin")?);
    let p = path(FILE)?;
    if p.try_exists()? {
        fs::remove_file(p)?;
    }
    Ok(())
}

#[test]
fn windows_protection_roundtrip() {
    let plain = b"Glasem test data".to_vec();
    let protected = dpapi(plain.clone(), true).unwrap();
    assert_ne!(protected, plain);
    assert_eq!(dpapi(protected, false).unwrap(), plain);
}
