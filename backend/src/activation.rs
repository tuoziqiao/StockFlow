use crate::config::Startup;
use sha2::{Digest, Sha256};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::{io, path::Path, time::Duration};
use windows_sys::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
};

pub struct Listener(OwnedHandle);

fn name(dir: &Path) -> io::Result<Vec<u16>> {
    let path = dir.canonicalize()?.to_string_lossy().to_lowercase();
    let id = crate::auth::hex(&Sha256::digest(path.as_bytes()));
    Ok(format!(r"Local\StockFlow.Open.{id}")
        .encode_utf16()
        .chain([0])
        .collect())
}

/// 仅持有仓库锁的桌面实例监听打开请求。自动重置事件可合并连续双击。
pub fn listen(dir: &Path) -> io::Result<Listener> {
    let name = name(dir)?;
    // SAFETY: 名称以 NUL 结束，非空句柄仅交给 OwnedHandle 一次。
    unsafe {
        let handle = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Listener(OwnedHandle::from_raw_handle(handle)))
    }
}

impl Listener {
    pub fn pending(&self) -> bool {
        // SAFETY: 句柄在非阻塞等待期间始终有效。
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == 0 }
    }
}

pub fn request(dir: &Path) -> Startup<()> {
    let name = name(dir)?;
    // 首次启动可能刚拿到文件锁，尚未创建事件。迁移进程不会创建事件。
    for _ in 0..20 {
        // SAFETY: 名称在调用期间有效，成功打开的句柄由当前作用域释放。
        unsafe {
            let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if !handle.is_null() {
                let event = OwnedHandle::from_raw_handle(handle);
                if SetEvent(event.as_raw_handle()) == 0 {
                    return Err(io::Error::last_os_error().into());
                }
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("仓库正在迁移或被其他会话占用，无法联系本机托盘程序".into())
}
