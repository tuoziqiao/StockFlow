#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod access;
mod activation;
mod app;
mod auth;
mod config;
mod database;
mod error;
mod launcher;
mod middleware;
mod roles;
mod routes;
mod settings_dialog;
mod state;
mod stock;

use std::{env, fs, time::Duration};
use tokio::{net::TcpListener, runtime::Runtime, sync::watch};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--relocate") {
        let source = args.next().ok_or("缺少原安装目录")?;
        let target = args.next().ok_or("缺少新安装目录")?;
        return Runtime::new()?.block_on(database::relocate(source.as_ref(), target.as_ref()));
    }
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
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) if !smoke => return activation::request(&dir),
        Err(error) => return Err(error.into()),
    }
    let activation = if smoke {
        None
    } else {
        Some(activation::listen(&dir)?)
    };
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
    let brand = Arc::new(std::sync::RwLock::new(config.server.brand.clone()));
    let workers = Arc::new(tokio::sync::Semaphore::new(2));
    let session = config.session;
    let make_router = |host: String| {
        app::router(Arc::new(state::State {
            db: db.clone(),
            session,
            host,
            brand: brand.clone(),
            setup: setup.clone(),
            dummy: dummy.clone(),
            workers: workers.clone(),
            limits: Mutex::default(),
            dev: cfg!(debug_assertions) && env::args_os().nth(1).is_some_and(|v| v == "--dev"),
        }))
    };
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
    let mut service = Service {
        rt: &rt,
        make_router: &make_router,
        running: None,
    };
    let result = launcher::run(
        root,
        activation,
        setup.clone(),
        &mut service,
        config,
        &brand,
    );
    cleanup.abort();
    service.request_stop();
    rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), service.finish()).await })??;
    rt.block_on(db.close());
    result
}

struct Running {
    url: String,
    lan_url: Option<String>,
    shutdown: Option<watch::Sender<()>>,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}
struct Service<'a> {
    rt: &'a Runtime,
    make_router: &'a dyn Fn(String) -> axum::Router,
    running: Option<Running>,
}

async fn serve(
    listener: TcpListener,
    router: axum::Router,
    mut stop: watch::Receiver<()>,
) -> std::io::Result<()> {
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = stop.changed().await;
    })
    .await
}

impl Service<'_> {
    fn start(&mut self, server: &config::Server, smoke: bool) -> config::Startup<()> {
        use std::net::Ipv4Addr;
        if self.running.is_some() {
            return Ok(());
        }
        let port = if smoke { 0 } else { server.port };
        let listener = self
            .rt
            .block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, port)))?;
        let port = listener.local_addr()?.port();
        let host = middleware::authority(Ipv4Addr::LOCALHOST, port);
        let url = format!("http://{host}");
        let mut router = (self.make_router)(host);
        let mut lan = None;
        let mut lan_url = None;
        if !smoke && let Some(ip) = server.lan_ip() {
            match self.rt.block_on(TcpListener::bind((ip, port))) {
                Ok(socket) => {
                    let address = middleware::authority(ip, port);
                    lan_url = Some(format!("http://{address}"));
                    router = router.layer(axum::Extension(middleware::LanEnabled));
                    lan = Some((
                        socket,
                        router
                            .clone()
                            .layer(axum::Extension(middleware::LanHost(address))),
                    ));
                }
                Err(err) => settings_dialog::report(
                    &server.brand,
                    &format!(
                        "无法监听 {ip}:{port}，当前仅本机可访问。请在服务设置中检查网卡地址并重启服务。\n{err}"
                    ),
                ),
            }
        }
        let (shutdown, rx) = watch::channel(());
        let task = self.rt.spawn(async move {
            if let Some((socket, remote)) = lan {
                tokio::try_join!(
                    serve(listener, router, rx.clone()),
                    serve(socket, remote, rx)
                )?;
                Ok(())
            } else {
                serve(listener, router, rx).await
            }
        });
        println!("{url}");
        self.running = Some(Running {
            url,
            lan_url,
            shutdown: Some(shutdown),
            task,
        });
        Ok(())
    }

    fn request_stop(&mut self) {
        if let Some(tx) = self
            .running
            .as_mut()
            .and_then(|server| server.shutdown.take())
        {
            let _ = tx.send(());
        }
    }

    async fn finish(&mut self) -> config::Startup<()> {
        if let Some(server) = self.running.take() {
            println!("stockflow:stopped");
            server.task.await??;
        }
        Ok(())
    }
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
                format!("仓库管理平台无法启动或已停止。\n{err}\n请检查数据目录、配置及端口。")
                    .encode_utf16()
                    .chain([0])
                    .collect();
            // SAFETY: 两段字符串均以 NUL 结尾，调用结束前保持有效。
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    windows_sys::w!("仓库管理平台"),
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
