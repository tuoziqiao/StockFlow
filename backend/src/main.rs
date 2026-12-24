#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod access;
mod app;
mod auth;
mod config;
mod database;
mod error;
mod launcher;
mod middleware;
mod roles;
mod routes;
mod state;
mod stock;

use std::{env, fs, time::Duration};
use tokio::{net::TcpListener, runtime::Runtime, sync::oneshot, time::timeout};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let exe = env::current_exe()?;
    let root = exe.parent().ok_or("无法定位程序目录")?;
    let smoke = env::args_os().nth(1).is_some_and(|arg| arg == "--smoke");
    let dir = root.join("data");
    config::local_dir(root)?;
    fs::create_dir_all(&dir)?;
    config::local_dir(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("stockflow.lock"))?;
    lock.try_lock().map_err(|_| "数据目录已被占用或不可写")?;
    let config = config::load(root)?;
    let logs = root.join("logs");
    fs::create_dir_all(&logs)?;
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join("stockflow.log"))?;
    tracing_subscriber::fmt()
        .with_writer(std::sync::Mutex::new(log))
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .try_init()
        .map_err(|_| "无法初始化日志")?;
    let rt = Runtime::new()?;
    let db = rt.block_on(database::prepare(root))?;
    let listener = rt.block_on(TcpListener::bind((
        std::net::Ipv4Addr::LOCALHOST,
        if smoke { 0 } else { config.server.port },
    )))?;
    let url = format!("http://{}", listener.local_addr()?);
    use std::sync::{Arc, Mutex};
    let initialized = rt
        .block_on(auth::initialized(&db))
        .map_err(|_| "无法读取初始化状态")?;
    let secret = if initialized {
        None
    } else {
        Some(auth::random().map_err(|_| "系统随机源不可用")?[..32].to_owned())
    };
    let setup = Arc::new(Mutex::new(secret));
    let dummy = rt
        .block_on(async { tokio::task::spawn_blocking(|| auth::hash(&auth::random()?)).await })?
        .map_err(|_| "密码组件启动失败")?;
    let router = app::router(Arc::new(state::State {
        db: db.clone(),
        session: config.session,
        host: listener.local_addr()?.to_string(),
        setup: setup.clone(),
        dummy,
        workers: Arc::new(tokio::sync::Semaphore::new(2)),
        limits: Mutex::default(),
        dev: cfg!(debug_assertions) && env::args_os().nth(1).is_some_and(|v| v == "--dev"),
    }));
    let cleanup_db = db.clone();
    let cleanup=rt.spawn(async move {
        let mut timer=tokio::time::interval(Duration::from_secs(300));
        loop{
            timer.tick().await;
            if sqlx::query("DELETE FROM sessions WHERE expires_at<=strftime('%Y-%m-%dT%H:%M:%SZ','now') OR absolute_expires_at<=strftime('%Y-%m-%dT%H:%M:%SZ','now')").execute(&cleanup_db).await.is_err(){
                tracing::warn!("expired session cleanup failed");
            }
        }
    });
    let (tx, rx) = oneshot::channel();
    let server = rt.spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = rx.await;
        })
        .await
    });
    println!("{url}");
    let result = launcher::run(&url, smoke.then_some(root), setup);
    cleanup.abort();
    let _ = tx.send(());
    rt.block_on(async { timeout(Duration::from_secs(5), server).await })???;
    rt.block_on(db.close());
    result
}

fn main() -> std::process::ExitCode {
    if let Err(err) = run() {
        eprintln!("{err}");
        if let Ok(exe) = env::current_exe() {
            let _ = fs::write(exe.with_extension("log"), err.to_string());
        }
        if !env::args_os().nth(1).is_some_and(|v| v == "--smoke") {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
            let message: Vec<u16> =
                format!("StockFlow 无法启动或已停止。\n{err}\n请检查数据目录、配置及端口。")
                    .encode_utf16()
                    .chain([0])
                    .collect();
            // SAFETY: 两段字符串均以 NUL 结尾，调用结束前保持有效。
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    windows_sys::w!("StockFlow"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod p1_tests;
