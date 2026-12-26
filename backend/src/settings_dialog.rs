use crate::config::{self, Startup};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn report(text: &str) {
    // SAFETY: message is NUL terminated and lives through the synchronous call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            windows_sys::w!("StockFlow"),
            MB_OK | MB_ICONERROR,
        );
    }
}

// Standard Win32 DLGTEMPLATE. Each child starts at a DWORD boundary.
fn template() -> Vec<u32> {
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_CENTER | DS_MODALFRAME | DS_SETFONT) as u32;
    let mut words = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        7,
        0,
        0,
        246,
        132,
        0,
        0,
    ];
    words.extend(wide("StockFlow · 服务设置"));
    words.push(10);
    words.extend(wide("MS Shell Dlg 2"));
    for (id, class, x, y, w, h, flags, label) in [
        (101, 0x82, 12, 16, 64, 14, 0, "启动端口"),
        (
            11,
            0x81,
            80,
            12,
            152,
            18,
            WS_TABSTOP | WS_BORDER | ES_NUMBER as u32,
            "",
        ),
        (102, 0x82, 12, 44, 68, 14, 0, "网页品牌名"),
        (
            12,
            0x81,
            80,
            40,
            152,
            18,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            "",
        ),
        (
            103,
            0x82,
            12,
            68,
            222,
            28,
            0,
            "端口在下次启动服务时生效。\r\n保存品牌名后，请刷新网页。",
        ),
        (
            1,
            0x80,
            110,
            102,
            58,
            20,
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            "保存",
        ),
        (2, 0x80, 174, 102, 58, 20, WS_TABSTOP, "取消"),
    ] {
        if words.len() % 2 != 0 {
            words.push(0)
        }
        let style = WS_CHILD | WS_VISIBLE | flags;
        words.extend([
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            x,
            y,
            w,
            h,
            id,
            0xffff,
            class,
        ]);
        words.extend(wide(label));
        words.push(0);
    }
    words
        .chunks(2)
        .map(|p| u32::from(p[0]) | (u32::from(*p.get(1).unwrap_or(&0)) << 16))
        .collect()
}

struct Values {
    port: u16,
    brand: String,
}

fn field(hwnd: HWND, id: i32) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: buffer length matches the supplied capacity.
    let n = unsafe { GetDlgItemTextW(hwnd, id, buf.as_mut_ptr(), 128) };
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe extern "system" fn handler(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    // SAFETY: the modal call keeps Values alive until EndDialog returns.
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
                let values = &*(l as *const Values);
                SetDlgItemTextW(hwnd, 11, wide(&values.port.to_string()).as_ptr());
                SetDlgItemTextW(hwnd, 12, wide(&values.brand).as_ptr());
                1
            }
            WM_COMMAND if w == IDOK as usize => {
                let Ok(port) = field(hwnd, 11).parse::<std::num::NonZeroU16>() else {
                    MessageBoxW(
                        hwnd,
                        windows_sys::w!("请输入 1 至 65535 的端口号"),
                        windows_sys::w!("启动端口"),
                        MB_OK | MB_ICONWARNING,
                    );
                    return 1;
                };
                let name = field(hwnd, 12);
                let brand = name.trim();
                if let Err(e) = config::validate_brand(brand) {
                    MessageBoxW(
                        hwnd,
                        wide(&e.to_string()).as_ptr(),
                        windows_sys::w!("网页品牌名"),
                        MB_OK | MB_ICONWARNING,
                    );
                    return 1;
                }
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Values;
                if !ptr.is_null() {
                    *ptr = Values {
                        port: port.get(),
                        brand: brand.to_owned(),
                    };
                    EndDialog(hwnd, 1);
                }
                1
            }
            WM_COMMAND if w == IDCANCEL as usize => {
                EndDialog(hwnd, 0);
                1
            }
            WM_CLOSE => {
                EndDialog(hwnd, 0);
                1
            }
            _ => 0,
        }
    }
}

pub fn edit(server: &config::Server) -> Startup<Option<(u16, String)>> {
    let mut values = Values {
        port: server.port,
        brand: server.brand.clone(),
    };
    let layout = template();
    // SAFETY: template is DWORD aligned, all strings are terminated, and both
    // the layout and the initial values outlive the synchronous modal loop.
    let result = unsafe {
        DialogBoxIndirectParamW(
            std::ptr::null_mut(),
            layout.as_ptr().cast(),
            std::ptr::null_mut(),
            Some(handler),
            (&raw mut values) as isize,
        )
    };
    match result {
        -1 => Err(std::io::Error::last_os_error().into()),
        1 => Ok(Some((values.port, values.brand))),
        _ => Ok(None),
    }
}
