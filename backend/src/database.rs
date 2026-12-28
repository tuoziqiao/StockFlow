use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use std::{path::Path, time::Duration};

/// 每条新连接都核对持久性和外键设置。
pub async fn open(path: &Path) -> sqlx::Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        .synchronous(SqliteSynchronous::Full);
    SqlitePoolOptions::new().max_connections(4).after_connect(|c,_| Box::pin(async move {
        let settings: (String,i64,i64,i64) = sqlx::query_as(
        "SELECT journal_mode, foreign_keys, timeout, synchronous FROM pragma_journal_mode, pragma_foreign_keys, pragma_busy_timeout, pragma_synchronous"
        ).fetch_one(c).await?;
        if settings != ("wal".into(),1,5000,2) {
            return Err(sqlx::Error::Protocol("SQLite 配置不符合要求".into()));
        }
        Ok(())
    })).connect_with(options).await
}

use crate::config::Startup;
use sqlx::{Connection, SqliteConnection};
use std::fs;

static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!();

async fn inspect(file: &Path) -> Startup<usize> {
    let mut c =
        SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(file).read_only(true))
            .await?;
    let checks: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_all(&mut c)
        .await?;
    if checks != ["ok"]
        || sqlx::query("PRAGMA foreign_key_check")
            .fetch_optional(&mut c)
            .await?
            .is_some()
    {
        return Err("数据库完整性检查失败".into());
    }
    let history: Vec<(i64, bool, Vec<u8>)> =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&mut c)
            .await?;
    c.close().await?;
    if history.is_empty()
        || history.len() > MIGRATIONS.iter().len()
        || history
            .iter()
            .zip(MIGRATIONS.iter())
            .any(|((v, ok, sum), m)| {
                !ok || *v != m.version || sum.as_slice() != m.checksum.as_ref()
            })
    {
        return Err("数据库迁移版本未知或校验失败，已停止启动".into());
    }
    Ok(history.len())
}

/// 换目录升级只读取原库。持有旧实例锁，校验快照后再发布到空目标。
pub async fn relocate(source: &Path, target: &Path) -> Startup<()> {
    use crate::config;
    use std::io::Write;

    config::local_dir(source)?;
    config::local_dir(target)?;
    let data = source.join("data");
    config::local_dir(&data)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(data.join("stockflow.lock"))?;
    lock.try_lock()
        .map_err(|_| "原仓库仍在使用，请退出后重试")?;
    let db = data.join("stockflow.db");
    let original = source.join("config.toml");
    let dest = target.join("data");
    let settings = target.join("config.toml");
    if dest.try_exists()? || settings.try_exists()? {
        return Err("新目录已有数据或配置，请选择空目录".into());
    }
    if !db.symlink_metadata()?.is_file() || !original.symlink_metadata()?.is_file() {
        return Err("原数据库或配置文件无效".into());
    }
    let version = inspect(&db).await?;
    let bytes = fs::read(original)?;
    let stage = target.join(".stockflow-transfer");
    fs::create_dir(&stage)?;
    let snapshot = stage.join("stockflow.db");
    let staged_config = stage.join("config.toml");
    let result: Startup<()> = async {
        fs::write(&staged_config, &bytes)?;
        config::load(&stage)?;
        let options = SqliteConnectOptions::new().filename(&db).read_only(true);
        let mut connection = SqliteConnection::connect_with(&options).await?;
        sqlx::query("VACUUM INTO ?")
            .bind(snapshot.to_str().ok_or("新目录路径无效")?)
            .execute(&mut connection)
            .await?;
        connection.close().await?;
        fs::File::options()
            .write(true)
            .open(&snapshot)?
            .sync_all()?;
        if inspect(&snapshot).await? != version {
            return Err("新库版本校验失败".into());
        }
        let options = SqliteConnectOptions::new()
            .filename(&snapshot)
            .read_only(true);
        let mut copy = SqliteConnection::connect_with(&options).await?;
        if sqlx::query("SELECT id FROM balance_errors LIMIT 1")
            .fetch_optional(&mut copy)
            .await?
            .is_some()
        {
            return Err("新库库存对账失败".into());
        }
        copy.close().await?;
        fs::remove_file(&staged_config)?;
        let mut file = fs::File::create_new(&settings)?;
        let written = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written.and_then(|()| fs::rename(&stage, &dest)) {
            let _ = fs::remove_file(&settings);
            return Err(error.into());
        }
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(staged_config);
        let _ = fs::remove_file(snapshot);
        let _ = fs::remove_dir(stage);
    }
    result
}

/// 只升级可识别的本地库，升级前须成功保存并重新打开快照。
pub async fn prepare(root: &Path) -> Startup<SqlitePool> {
    let path = root.join("data/stockflow.db");
    let previous = if path.try_exists()? {
        if path.symlink_metadata()?.is_symlink() {
            return Err("主库不可使用符号链接".into());
        }
        if path.metadata()?.permissions().readonly() {
            return Err("数据库只读".into());
        }
        Some(inspect(&path).await?)
    } else {
        if root.join("data/stockflow.db-wal").try_exists()?
            || root.join("data/stockflow.db-shm").try_exists()?
        {
            return Err("主库缺失但仍有 SQLite 附属文件".into());
        }
        None
    };
    let pool = open(&path).await?;
    // 禁止在无法获得写锁的只读库上继续提供服务。
    pool.begin_with("BEGIN IMMEDIATE").await?.rollback().await?;
    if let Some(n) = previous
        && n < MIGRATIONS.iter().len()
    {
        let folder = root.join("backups");
        fs::create_dir_all(&folder)?;
        crate::config::local_dir(&folder)?;
        let file = folder.join(format!(
            "upgrade-{}.db",
            time::OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let tmp = file.with_extension("partial");
        sqlx::query("VACUUM INTO ?")
            .bind(tmp.to_str().ok_or("备份路径无效")?)
            .execute(&pool)
            .await?;
        if inspect(&tmp).await? != n {
            return Err("升级备份验证失败".into());
        }
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        let mut reader = fs::File::open(&tmp)?;
        let mut buf = [0u8; 32768];
        loop {
            let count = std::io::Read::read(&mut reader, &mut buf)?;
            if count == 0 {
                break;
            }
            hash.update(&buf[..count]);
        }
        drop(reader);
        let digest = crate::auth::hex(&hash.finalize());
        fs::rename(tmp, &file)?;
        fs::write(file.with_extension("sha256"), digest)?;
    }
    MIGRATIONS.run(&pool).await?;
    let valid:bool=sqlx::query_scalar("SELECT (SELECT count(*) FROM permissions)=18 AND
    (SELECT count(*) FROM roles WHERE is_builtin=1 AND code IN ('ADMIN','OPERATOR','VIEWER'))=3 AND
    (SELECT count(*) FROM role_permissions rp JOIN roles r ON r.id=rp.role_id WHERE r.code='ADMIN' AND rp.permission_code='role.manage')=1 AND
    (NOT EXISTS(SELECT 1 FROM users) OR EXISTS(SELECT 1 FROM users u JOIN user_roles ur ON ur.user_id=u.id JOIN roles r ON r.id=ur.role_id WHERE u.is_active=1 AND r.code='ADMIN'))").fetch_one(&pool).await?;
    if !valid {
        return Err("权限种子或管理员状态异常".into());
    }
    if sqlx::query("SELECT id FROM balance_errors LIMIT 1")
        .fetch_optional(&pool)
        .await?
        .is_some()
    {
        return Err("库存对账异常，请先备份并检查余额与流水".into());
    }
    Ok(pool)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn disk_migration_concurrency_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("测试.db");
        let pool = open(&path).await.unwrap();
        let migrations = sqlx::migrate!("./tests/fixtures");
        migrations.run(&pool).await.unwrap();
        migrations.run(&pool).await.unwrap();
        println!(
            "SQLite {}",
            sqlx::query_scalar::<_, String>("SELECT sqlite_version()")
                .fetch_one(&pool)
                .await
                .unwrap()
        );
        assert!(
            sqlx::query("INSERT INTO probe VALUES ('bad')")
                .execute(&pool)
                .await
                .is_err()
        );
        let mut jobs = tokio::task::JoinSet::new();
        for n in 0..12 {
            let db = pool.clone();
            jobs.spawn(async move {
                let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
                sqlx::query("INSERT INTO probe VALUES (?)")
                    .bind(n)
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                tx.commit().await.unwrap();
            });
        }
        while let Some(job) = jobs.join_next().await {
            job.unwrap();
        }
        let dest = dir.path().join("snapshot.db");
        sqlx::query("VACUUM INTO ?")
            .bind(dest.to_str().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        for file in [dest, path] {
            let db = open(&file).await.unwrap();
            assert_eq!(
                sqlx::query_scalar::<_, i64>("SELECT count(*) FROM probe")
                    .fetch_one(&db)
                    .await
                    .unwrap(),
                12
            );
            assert_eq!(
                sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
                    .fetch_one(&db)
                    .await
                    .unwrap(),
                "ok"
            );
            db.close().await;
        }
    }
}
