use std::{
    path::Path,
    ptr::null_mut,
    time::{Duration, Instant},
};
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

mod icons;

fn copy_to_clipboard(windows: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    // Both the listener URL and setup code are ASCII. Do not append a newline.
    let mut clip = Command::new(windows.join("System32/clip.exe"))
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = clip
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("无法写入剪贴板"))?;
    let result = input.write_all(text.as_bytes());
    drop(input);
    let status = clip.wait()?;
    result?;
    if !status.success() {
        return Err(std::io::Error::other("写入剪贴板失败"));
    }
    Ok(())
}

pub fn run(
    root: &Path,
    activation: Option<crate::activation::Listener>,
    setup: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    service: &mut crate::Service<'_>,
    mut config: crate::config::Config,
    brand: &std::sync::RwLock<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::settings_dialog::{edit, report};
    let windows =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("找不到 Windows 目录")?);
    let explorer = windows.join("explorer.exe");
    let testing = activation.is_none();
    let smoke = testing.then_some(root);
    if let Err(e) = service.start(&config.server, testing) {
        if testing {
            return Err(e);
        }
        report(
            &config.server.brand,
            &format!(
                "端口 {} 启动失败：{e}。请在托盘的服务设置中修改端口后重新启动服务。",
                config.server.port
            ),
        );
    }
    use icons::Glyph::*;
    // Bitmaps outlive the tray and its native menu (locals drop in reverse order).
    let icons = icons::MenuIcons::new();
    let item = |text: &str| MenuItem::new(text, !testing, None);
    let status = MenuItem::new("服务状态", false, None);
    let open = item("打开管理系统");
    let copy = item("复制局域网地址");
    let folder = item("打开数据目录");
    let settings = item("服务设置");
    let code_label = "复制本机初始密码";
    let code = MenuItem::new(code_label, true, None);
    let toggle = item("启动服务");
    let restart = item("重启服务");
    let exit = MenuItem::new("退出", true, None);
    let menu = Menu::with_items(&[
        &status,
        &PredefinedMenuItem::separator(),
        &open,
        &copy,
        &folder,
        &code,
        &PredefinedMenuItem::separator(),
        &settings,
        &toggle,
        &restart,
        &PredefinedMenuItem::separator(),
        &exit,
    ])?;
    let mut show_code = setup.lock().map_err(|_| "初始化状态不可用")?.is_some();
    let hide_code = || {
        code.set_enabled(false);
        if let Err(error) = menu.remove(&code) {
            tracing::warn!(%error, "无法隐藏已失效的初始化菜单项");
        }
    };
    if !show_code {
        hide_code();
    }
    let popup = menu.hpopupmenu();
    for (entry, glyph) in [
        (&open, Globe),
        (&copy, Copy),
        (&folder, Folder),
        (&code, Key),
        (&settings, Settings),
        (&restart, Restart),
        (&exit, Power),
    ] {
        icons.apply(&menu, entry, glyph);
    }
    let tray = TrayIconBuilder::new()
        .with_tooltip(&config.server.brand)
        .with_icon(Icon::from_rgba(icons::TRAY_RGBA.to_vec(), 32, 32)?)
        .with_menu(Box::new(menu.clone()))
        .build()?;
    let refresh = |service: &crate::Service<'_>,
                   server: &crate::config::Server|
     -> crate::config::Startup<()> {
        let (label, glyph, detail) = match &service.running {
            Some(r) if r.shutdown.is_none() => ("正在停止…", Stop, r.url.clone()),
            Some(r) => ("服务运行中", Check, r.url.clone()),
            None => ("服务已停止", Stop, format!("启动端口 {}", server.port)),
        };
        let active = service
            .running
            .as_ref()
            .is_some_and(|r| r.shutdown.is_some());
        // Windows interprets a single ampersand as a menu mnemonic.
        let menu_brand = server.brand.replace('&', "&&");
        status.set_text(format!("{menu_brand}\t{label}"));
        exit.set_text(format!("退出 {menu_brand}"));
        icons.apply(&menu, &status, glyph);
        toggle.set_text(if active {
            "停止服务"
        } else {
            "启动服务"
        });
        icons.apply(&menu, &toggle, if active { Stop } else { Play });
        // The first action follows the status and its separator.
        unsafe { SetMenuDefaultItem(popup as _, if active && !testing { 2 } else { u32::MAX }, 1) };
        toggle.set_enabled(!testing && (active || service.running.is_none()));
        restart.set_enabled(!testing && active);
        open.set_enabled(!testing && active);
        let lan = service.running.as_ref().and_then(|r| r.lan_url.as_deref());
        copy.set_enabled(!testing && active && lan.is_some());
        copy.set_text(match lan {
            Some(url) => format!(
                "复制局域网地址\t{}",
                url.trim_start_matches("http://").trim_end_matches('/')
            ),
            None if server.lan_ip().is_none() => "局域网未启用（服务设置）".into(),
            None => "局域网地址不可用".into(),
        });
        let _ = tray.set_tooltip(Some(format!("{} {label} · {detail}", server.brand)));
        Ok(())
    };
    refresh(service, &config.server)?;
    let mut restarting = false;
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
                if testing {
                    return Err("服务意外停止".into());
                }
                if let Err(e) = result {
                    report(&config.server.brand, &format!("服务停止：{e}"));
                } else if restarting {
                    if let Err(e) = service.start(&config.server, testing) {
                        report(&config.server.brand, &format!("重启失败：{e}"));
                    }
                } else if !expected {
                    report(&config.server.brand, "服务意外停止，请重新启动。");
                }
                restarting = false;
                refresh(service, &config.server)?;
            }
            // 停止期间保留打开请求，等旧服务释放端口后再消费。
            if !restarting
                && service
                    .running
                    .as_ref()
                    .is_none_or(|r| r.shutdown.is_some())
                && let Some(listener) = &activation
                && listener.pending()
            {
                if service.running.is_none() {
                    if let Err(e) = service.start(&config.server, testing) {
                        report(
                            &config.server.brand,
                            &format!("无法启动端口 {}：{e}", config.server.port),
                        );
                    }
                    refresh(service, &config.server)?;
                }
                if let Some(r) = &service.running
                    && let Err(e) = std::process::Command::new(&explorer).arg(&r.url).spawn()
                {
                    report(&config.server.brand, &format!("打开浏览器失败：{e}"));
                }
            }
            let mut quitting = false;
            for event in MenuEvent::receiver().try_iter() {
                if event.id() == open.id() || event.id() == copy.id() {
                    if let Some(r) = service.running.as_ref().filter(|r| r.shutdown.is_some()) {
                        let result = if event.id() == open.id() {
                            std::process::Command::new(&explorer)
                                .arg(&r.url)
                                .spawn()
                                .map(|_| ())
                        } else {
                            let Some(url) = &r.lan_url else { continue };
                            copy_to_clipboard(&windows, url)
                        };
                        if let Err(e) = result {
                            report(&config.server.brand, &format!("访问地址操作失败：{e}"));
                        }
                    }
                } else if event.id() == folder.id() {
                    if let Err(e) = std::process::Command::new(&explorer)
                        .arg(root.join("data"))
                        .spawn()
                    {
                        report(&config.server.brand, &format!("打开数据目录失败：{e}"));
                    }
                } else if event.id() == toggle.id() || event.id() == restart.id() {
                    if service.running.is_some() {
                        restarting = event.id() == restart.id();
                        service.request_stop();
                    } else if let Err(e) = service.start(&config.server, testing) {
                        report(
                            &config.server.brand,
                            &format!("无法启动端口 {}：{e}", config.server.port),
                        );
                    }
                    refresh(service, &config.server)?;
                } else if event.id() == settings.id() {
                    let mut save = || -> crate::config::Startup<()> {
                        if let Some(values) = edit(&config.server)? {
                            let changed = config.server.port != values.port
                                || config.server.lan_ip() != values.lan;
                            config.server =
                                crate::config::save(root, values.port, &values.brand, values.lan)?;
                            *brand.write().map_err(|_| "品牌设置不可用")? = values.brand;
                            if changed
                                && service
                                    .running
                                    .as_ref()
                                    .is_some_and(|r| r.shutdown.is_some())
                            {
                                restarting = true;
                                service.request_stop();
                            }
                            refresh(service, &config.server)?;
                        }
                        Ok(())
                    };
                    if let Err(e) = save() {
                        report(&config.server.brand, &format!("设置失败：{e}"));
                    }
                }
                if event.id() == code.id() {
                    let value = setup.lock().map_err(|_| "初始化状态不可用")?.clone();
                    if let Some(value) = value {
                        match copy_to_clipboard(&windows, &value) {
                            Ok(()) => code.set_text(code_label),
                            Err(_) => code.set_text("复制本机初始密码（复制失败，请重试）"),
                        }
                    }
                }
                if event.id() == exit.id() {
                    quitting = true;
                }
            }
            if show_code && setup.lock().map_err(|_| "初始化状态不可用")?.is_none() {
                hide_code();
                show_code = false;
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
