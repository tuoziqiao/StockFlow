use serde::Deserialize;
use std::net::Ipv4Addr;
use std::{fs, io::Write, path::Path};

pub type Startup<T> = Result<T, Box<dyn std::error::Error>>;

pub fn local_dir(dir: &Path) -> Startup<()> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::{
        Storage::FileSystem::GetDriveTypeW,
        System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
    };
    let path = dir.canonicalize()?;
    let drive = match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
            _ => return Err("不允许使用网络共享目录".into()),
        },
        _ => return Err("本机路径无效".into()),
    };
    let root = [u16::from(drive), 58, 92, 0];
    // SAFETY: 使用本地盘符构造以 NUL 结尾的 UTF-16 根路径。
    if !matches!(
        unsafe { GetDriveTypeW(root.as_ptr()) },
        DRIVE_FIXED | DRIVE_REMOVABLE
    ) {
        return Err("请选择可写的本地磁盘".into());
    }
    Ok(())
}

#[derive(serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub server: Server,
    pub session: Session,
    backup: Backup,
}
#[derive(serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub port: u16,
    #[serde(default = "default_brand")]
    pub brand: String,
    lan_enabled: bool,
    allowed_hosts: Vec<String>,
    timezone: String,
}
#[derive(serde::Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub idle_minutes: i64,
    pub absolute_hours: i64,
}
#[derive(serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    enabled: bool,
    daily_time: String,
    retention_count: u16,
}

impl Server {
    pub fn lan_ip(&self) -> Option<Ipv4Addr> {
        self.allowed_hosts.first()?.parse().ok()
    }
}

pub fn load(root: &Path) -> Startup<Config> {
    let path = root.join("config.toml");
    if !path.try_exists()? {
        let mut file = fs::File::create_new(&path)?;
        file.write_all(include_bytes!("../default.toml"))?;
        file.sync_all()?;
    }
    let cfg: Config =
        toml::from_str(&fs::read_to_string(path)?).map_err(|_| "config.toml 格式或字段错误")?;
    validate_brand(&cfg.server.brand)?;
    if cfg.server.port == 0 || cfg.server.timezone != "Asia/Shanghai" {
        return Err("请设置有效端口和 Asia/Shanghai 时区".into());
    }
    if cfg.server.allowed_hosts.len() != usize::from(cfg.server.lan_enabled)
        || (cfg.server.lan_enabled && !cfg.server.lan_ip().is_some_and(|ip| ip.is_private()))
    {
        return Err("启用局域网时，请在 allowed_hosts 中设置一个本机私有 IPv4 地址".into());
    }
    if !(1..=168).contains(&cfg.session.absolute_hours)
        || !(1..=cfg.session.absolute_hours * 60).contains(&cfg.session.idle_minutes)
    {
        return Err("会话时限无效".into());
    }
    if cfg.backup.enabled
        || cfg.backup.retention_count == 0
        || !cfg.backup.daily_time.split_once(':').is_some_and(|(h, m)| {
            h.len() == 2
                && m.len() == 2
                && h.parse::<u8>().is_ok_and(|n| n < 24)
                && m.parse::<u8>().is_ok_and(|n| n < 60)
        })
    {
        return Err("备份配置无效，定时任务将在 P4 启用".into());
    }
    Ok(cfg)
}

fn default_brand() -> String {
    "仓库管理平台".into()
}

pub fn validate_brand(value: &str) -> Startup<()> {
    if value.trim().is_empty() || value.chars().count() > 40 || value.chars().any(char::is_control)
    {
        return Err("品牌名称需为 1 至 40 个字符，不能含控制字符".into());
    }
    Ok(())
}

pub fn save(root: &Path, port: u16, brand: &str, lan: Option<Ipv4Addr>) -> Startup<Server> {
    validate_brand(brand)?;
    let mut config = load(root)?;
    config.server.lan_enabled = lan.is_some();
    config.server.allowed_hosts = lan.into_iter().map(|ip| ip.to_string()).collect();
    config.server.port = port;
    config.server.brand = brand.to_owned();
    let text = toml::to_string_pretty(&config)?;
    let tmp = root.join(format!("config.{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, root.join("config.toml"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result?;
    Ok(config.server)
}
