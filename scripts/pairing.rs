use std::{ffi::c_void, fs, io, path::PathBuf, ptr};
#[repr(C)]
struct Blob {
    n: u32,
    p: *mut u8,
}
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        src: *const Blob,
        label: *const u16,
        salt: *const Blob,
        r: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        out: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        src: *const Blob,
        label: *mut *mut u16,
        salt: *const Blob,
        r: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        out: *mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(b: *mut c_void) -> *mut c_void;
}
fn transform(data: &[u8], protect: bool) -> io::Result<Vec<u8>> {
    if data.len() > 20000 {
        return Err(io::Error::other("pairing too large"));
    }
    let src = Blob {
        n: data.len() as u32,
        p: data.as_ptr() as *mut u8,
    };
    let mut out = Blob {
        n: 0,
        p: ptr::null_mut(),
    };
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &src,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &src,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut out,
            )
        };
        if ok == 0 || out.p.is_null() {
            return Err(io::Error::last_os_error());
        }
        let v = std::slice::from_raw_parts(out.p, out.n as usize).to_vec();
        LocalFree(out.p.cast());
        Ok(v)
    }
}
pub fn dir() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|v| PathBuf::from(v).join("FrameCurlLink"))
        .ok_or_else(|| io::Error::other("LOCALAPPDATA"))
}
pub fn load() -> io::Result<serde_json::Value> {
    Ok(serde_json::from_slice(&transform(
        &fs::read(dir()?.join("peer.bin"))?,
        false,
    )?)?)
}
pub fn valid_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
#[allow(dead_code)]
pub fn save(v: &serde_json::Value) -> io::Result<()> {
    let p = dir()?;
    fs::create_dir_all(&p)?;
    if !valid_id(v["id"].as_str().unwrap_or(""))
        || !v["key"].as_array().is_some_and(|k| k.len() == 32)
        || !v["cert"].as_array().is_some_and(|a| a.len() > 128)
    {
        return Err(io::Error::other("配对数据不完整"));
    }
    let data = transform(&serde_json::to_vec(v)?, true)?;
    fs::write(p.join("peer.new"), data)?;
    fs::rename(p.join("peer.new"), p.join("peer.bin"))
}
#[cfg(test)]
mod tests {
    #[test]
    fn local_round_trip() {
        let plain = b"disposable test value";
        let c = super::transform(plain, true).unwrap();
        assert_ne!(c, plain);
        assert_eq!(super::transform(&c, false).unwrap(), plain);
    }
}
