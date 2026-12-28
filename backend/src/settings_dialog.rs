use crate::config::{self, Startup};
use std::net::{Ipv4Addr, UdpSocket};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn report(brand: &str, text: &str) {
    // SAFETY: message is NUL terminated and lives through the synchronous call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(brand).as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

// Standard Win32 DLGTEMPLATE. Each child starts at a DWORD boundary.
fn template(brand: &str) -> Vec<u32> {
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_CENTER | DS_MODALFRAME | DS_SETFONT) as u32;
    let mut words = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        10,
        0,
        0,
        246,
        190,
        0,
        0,
    ];
    words.extend(wide(&format!("{brand} · 服务设置")));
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
        (102, 0x82, 12, 44, 68, 14, 0, "品牌名"),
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
            13,
            0x80,
            12,
            67,
            220,
            14,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            "允许可信局域网内的设备访问",
        ),
        (104, 0x82, 12, 94, 68, 14, 0, "本机 IPv4"),
        (
            14,
            0x81,
            80,
            90,
            152,
            18,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            "",
        ),
        (
            103,
            0x82,
            12,
            116,
            222,
            40,
            0,
            "请确认所选网卡地址。HTTP 明文传输密码和业务数据。更改网络设置后服务会自动重启。保存品牌名后请刷新网页。",
        ),
        (
            1,
            0x80,
            110,
            160,
            58,
            20,
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            "保存",
        ),
        (2, 0x80, 174, 160, 58, 20, WS_TABSTOP, "取消"),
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

// UDP connect asks Windows for the preferred route without sending a packet.
fn suggested_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()? {
        std::net::SocketAddr::V4(addr) if addr.ip().is_private() => Some(*addr.ip()),
        _ => None,
    }
}

pub struct Values {
    pub port: u16,
    pub brand: String,
    pub lan: Option<Ipv4Addr>,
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
                SendDlgItemMessageW(hwnd, 13, BM_SETCHECK, usize::from(values.lan.is_some()), 0);
                if let Some(ip) = values.lan.or_else(suggested_ip) {
                    SetDlgItemTextW(hwnd, 14, wide(&ip.to_string()).as_ptr());
                }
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
                        windows_sys::w!("品牌名"),
                        MB_OK | MB_ICONWARNING,
                    );
                    return 1;
                }
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Values;
                if !ptr.is_null() {
                    let mut lan = None;
                    if SendDlgItemMessageW(hwnd, 13, BM_GETCHECK, 0, 0) == 1 {
                        let address = field(hwnd, 14);
                        let Some(ip) = address
                            .trim()
                            .parse::<Ipv4Addr>()
                            .ok()
                            .filter(|ip| ip.is_private())
                        else {
                            MessageBoxW(
                                hwnd,
                                windows_sys::w!("请填写本机网卡的私有 IPv4 地址。"),
                                windows_sys::w!("局域网访问"),
                                MB_OK | MB_ICONWARNING,
                            );
                            return 1;
                        };
                        let network_changed = (*ptr).lan != Some(ip) || (*ptr).port != port.get();
                        if network_changed {
                            if UdpSocket::bind((ip, 0)).is_err() {
                                MessageBoxW(
                                    hwnd,
                                    windows_sys::w!("该地址无法绑定，请检查本机网卡的 IPv4 地址。"),
                                    windows_sys::w!("局域网访问"),
                                    MB_OK | MB_ICONWARNING,
                                );
                                return 1;
                            }
                            let prompt = format!(
                                "确认开放 http://{ip}:{port} ？HTTP 将明文传输密码和业务数据，请仅在可信专用网络中启用。"
                            );
                            if MessageBoxW(
                                hwnd,
                                wide(&prompt).as_ptr(),
                                windows_sys::w!("启用局域网访问"),
                                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                            ) != IDYES
                            {
                                return 1;
                            }
                        }
                        lan = Some(ip);
                    }
                    *ptr = Values {
                        lan,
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

pub fn edit(server: &config::Server) -> Startup<Option<Values>> {
    let mut values = Values {
        port: server.port,
        lan: server.lan_ip(),
        brand: server.brand.clone(),
    };
    let layout = template(&server.brand);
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
        1 => Ok(Some(values)),
        _ => Ok(None),
    }
}
