//! Only credentials explicitly saved by this app under the current Windows login.
use std::{io, net::Ipv4Addr, ptr};
use windows_sys::Win32::Security::Credentials::*;
use zeroize::{Zeroize, Zeroizing};
pub type Secret = Zeroizing<String>;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn target(user: &str, ip: Ipv4Addr) -> String {
    format!("FrameFingerTuning/SSH/{user}@{ip}:22")
}
fn unavailable() -> io::Error {
    io::Error::other("无法访问 Windows 凭据管理器。")
}
pub struct Entry {
    pub fingerprint: String,
    pub password: Secret,
}
// The fingerprint is pinned with this credential. An address change or a host
// key mismatch never sends the saved password to another endpoint.
pub fn save(name: &str, user: &str, fingerprint: &str, pw: &str) -> io::Result<()> {
    let mut target = wide(name);
    let mut user = wide(user);
    let mut data = Zeroizing::new(Vec::new());
    data.extend_from_slice(fingerprint.as_bytes());
    data.push(0);
    data.extend_from_slice(pw.as_bytes());
    if data.len() > 2560 || pw.is_empty() || pw.contains('\0') {
        return Err(unavailable());
    }
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlobSize: data.len() as u32,
        CredentialBlob: data.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    if unsafe { CredWriteW(&cred, 0) } == 0 {
        return Err(unavailable());
    }
    Ok(())
}
fn read<T>(name: &str, parse: impl FnOnce(&[u8]) -> io::Result<T>) -> io::Result<Option<T>> {
    let mut c = ptr::null_mut();
    if unsafe { CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) } == 0 {
        if io::Error::last_os_error().raw_os_error() == Some(1168) {
            return Ok(None);
        }
        return Err(unavailable());
    }
    if c.is_null() {
        return Err(unavailable());
    }
    unsafe {
        let result = if (*c).CredentialBlob.is_null() || (*c).CredentialBlobSize > 2560 {
            Err(unavailable())
        } else {
            let bytes = std::slice::from_raw_parts_mut(
                (*c).CredentialBlob,
                (*c).CredentialBlobSize as usize,
            );
            let v = parse(bytes);
            bytes.zeroize();
            v
        };
        CredFree(c.cast());
        result.map(Some)
    }
}
pub fn exists(name: &str) -> bool {
    read(name, |_| Ok(())).ok().flatten().is_some()
}
pub fn load(name: &str) -> io::Result<Option<Entry>> {
    read(name, |bytes| {
        let (fp, password) = std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| s.split_once('\0'))
            .ok_or_else(unavailable)?;
        if !fp.starts_with("SHA256:") || password.is_empty() {
            return Err(unavailable());
        }
        Ok(Entry {
            fingerprint: fp.into(),
            password: Zeroizing::new(password.to_owned()),
        })
    })
}
pub fn forget(name: &str) -> io::Result<()> {
    if unsafe { CredDeleteW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        && io::Error::last_os_error().raw_os_error() != Some(1168)
    {
        return Err(unavailable());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_and_forget() {
        let name = format!(
            "FrameFingerTuning/DisposableTest/{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        assert!(!exists(&name));
        save(&name, "test", "SHA256:sample", "example-only-測試").unwrap();
        let entry = load(&name).unwrap().unwrap();
        forget(&name).unwrap();
        assert_eq!(entry.fingerprint, "SHA256:sample");
        assert!(entry.password.as_str() == "example-only-測試");
        assert!(!exists(&name));
    }
    #[test]
    fn identity() {
        let ip = Ipv4Addr::new(10, 0, 0, 2);
        assert_ne!(target("user", ip), target("other", ip));
        assert_ne!(
            target("user", ip),
            target("user", Ipv4Addr::new(10, 0, 0, 3))
        );
    }
}
