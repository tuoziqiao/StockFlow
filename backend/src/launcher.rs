use std::{
    path::Path,
    ptr::null_mut,
    time::{Duration, Instant},
};
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{ContextMenu, Menu, MenuEvent, MenuItem},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn run(
    root: &Path,
    testing: bool,
    setup: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    service: &mut crate::Service<'_>,
    mut config: crate::config::Config,
    brand: &std::sync::RwLock<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::settings_dialog::{edit, report};
    let smoke = testing.then_some(root);
    if let Err(e) = service.start(if testing { 0 } else { config.server.port }) {
        if testing {
            return Err(e);
        }
        report(&format!(
            "端口 {} 启动失败：{e}。请在托盘的服务设置中修改端口后重新启动服务。",
            config.server.port
        ));
    }
    let status = MenuItem::new("服务状态", false, None);
    let start_item = MenuItem::new("启动服务", false, None);
    let stop_item = MenuItem::new("停止服务", false, None);
    let settings = MenuItem::new("服务设置…", !testing, None);
    let exit = MenuItem::new("退出 StockFlow", true, None);
    let code = MenuItem::new("查看本机初始化码", true, None);
    let menu = Menu::with_items(&[&status, &start_item, &stop_item, &settings, &code, &exit])?;
    let popup = menu.hpopupmenu();
    let mut pixels = [0, 103, 217, 255].repeat(32 * 32);
    for y in [8, 15, 22] {
        for x in 6..26 {
            for dy in 0..3 {
                let offset = ((y + dy) * 32 + x) * 4;
                pixels[offset..offset + 4].fill(255);
            }
        }
    }
    let tray = TrayIconBuilder::new()
        .with_tooltip("StockFlow")
        .with_icon(Icon::from_rgba(pixels, 32, 32)?)
        .with_menu(Box::new(menu))
        .build()?;
    let refresh = |service: &crate::Service<'_>, port: u16| {
        let label = match &service.running {
            Some(r) if r.shutdown.is_none() => "正在停止服务…".to_owned(),
            Some(r) => format!("运行中 · {}", r.url),
            None => format!("已停止 · 启动端口 {port}"),
        };
        status.set_text(&label);
        start_item.set_enabled(!testing && service.running.is_none());
        stop_item.set_enabled(
            !testing
                && service
                    .running
                    .as_ref()
                    .is_some_and(|s| s.shutdown.is_some()),
        );
        let _ = tray.set_tooltip(Some(format!("StockFlow · {label}")));
    };
    refresh(service, config.server.port);
    let start = Instant::now();
    let mut ready = false;
    let mut sent = false;
    // SAFETY: 主线程拥有托盘和线程定时器。GetMessageW 成功后才分派消息。
    unsafe {
        let timer = SetTimer(null_mut(), 0, 250, None);
        if timer == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(std::io::Error::last_os_error().into()),
                0 => break,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if service
                .running
                .as_ref()
                .is_some_and(|s| s.task.is_finished())
            {
                let expected = service
                    .running
                    .as_ref()
                    .is_some_and(|s| s.shutdown.is_none());
                let rt = service.rt;
                let result = rt.block_on(service.finish());
                refresh(service, config.server.port);
                if testing {
                    return Err("服务意外停止".into());
                }
                if let Err(e) = result {
                    report(&format!("服务停止：{e}"));
                } else if !expected {
                    report("服务意外停止，请重新启动。");
                }
            }
            let mut quitting = false;
            for event in MenuEvent::receiver().try_iter() {
                if event.id() == start_item.id() {
                    if let Err(e) = service.start(config.server.port) {
                        report(&format!("无法启动端口 {}：{e}", config.server.port));
                    }
                    refresh(service, config.server.port);
                } else if event.id() == stop_item.id() {
                    service.request_stop();
                    refresh(service, config.server.port);
                } else if event.id() == settings.id() {
                    let mut save = || -> crate::config::Startup<()> {
                        if let Some((port, name)) = edit(&config.server)? {
                            crate::config::save(root, port, &name)?;
                            config.server.port = port;
                            config.server.brand = name.clone();
                            *brand.write().map_err(|_| "品牌设置不可用")? = name;
                            refresh(service, port);
                        }
                        Ok(())
                    };
                    if let Err(e) = save() {
                        report(&format!("设置失败：{e}"));
                    }
                }
                if event.id() == code.id() {
                    let value = setup.lock().map_err(|_| "初始化状态不可用")?.clone();
                    let message: Vec<u16> = value
                        .as_deref()
                        .unwrap_or("本机已完成初始化")
                        .encode_utf16()
                        .chain([0])
                        .collect();
                    MessageBoxW(
                        null_mut(),
                        message.as_ptr(),
                        windows_sys::w!("StockFlow · 本机初始化码"),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                if event.id() == exit.id() {
                    quitting = true;
                }
            }
            if quitting {
                if let Some(dir) = smoke {
                    std::fs::write(dir.join("menu-exit"), "ok")?;
                }
                break;
            }
            if let Some(dir) = smoke {
                if !ready && tray.rect().is_some() {
                    std::fs::write(
                        dir.join("ready"),
                        &service.running.as_ref().ok_or("服务未启动")?.url,
                    )?;
                    ready = true;
                }
                if !sent && dir.join("stop").exists() {
                    // 仅冒烟模式向本进程的 tray-icon 0.29 隐藏窗口发送实际菜单命令。
                    let mut window = null_mut();
                    let command = GetMenuItemID(popup as _, GetMenuItemCount(popup as _) - 1);
                    if command == u32::MAX {
                        return Err("找不到退出菜单".into());
                    }
                    loop {
                        window = FindWindowExW(
                            null_mut(),
                            window,
                            windows_sys::w!("tray_icon_app"),
                            std::ptr::null(),
                        );
                        if window.is_null() {
                            return Err("找不到托盘窗口".into());
                        }
                        let mut pid = 0;
                        GetWindowThreadProcessId(window, &mut pid);
                        if pid == std::process::id() {
                            sent = PostMessageW(window, WM_COMMAND, command as usize, 0) != 0;
                            break;
                        }
                    }
                }
                if start.elapsed() > Duration::from_secs(300) {
                    return Err("托盘检查超时".into());
                }
            }
        }
        KillTimer(null_mut(), timer);
    }
    Ok(())
}
