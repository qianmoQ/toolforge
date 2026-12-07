//! 插件资源（模型等大文件）的下载、校验与存放。
//!
//! 布局：`<root>/<plugin-id>/<resource-id>` 为资源文件，`<resource-id>.json` 为安装记录，
//! 下载中的数据写入 `<resource-id>.part`，中断或取消后可断点续传。

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tf_plugin_api::{LogLevel, PluginError, PluginResult, ResourceSpec, TaskContext, cancelled};

use crate::store::now_millis;
use crate::{AppError, AppResult};

const CHUNK: usize = 256 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// 阻塞客户端的超时作用于每次等待（发送请求、每次读取），相当于无数据停滞超时
const STALL_TIMEOUT: Duration = Duration::from_secs(30);
const SOURCE_ATTEMPTS: usize = 3;

fn retryable(error: &PluginError) -> bool {
    match error.code.as_str() {
        "resource.network" | "resource.range_mismatch" => true,
        "resource.size_mismatch" => matches!(
            (error.params.get("actual").and_then(|v| v.as_u64()),
             error.params.get("expected").and_then(|v| v.as_u64())),
            (Some(actual), Some(expected)) if actual < expected
        ),
        "resource.http_status" => error
            .params
            .get("status")
            .and_then(|v| v.as_u64())
            .is_some_and(|status| matches!(status, 408 | 429 | 500..=599)),
        _ => false,
    }
}

fn retry_delay(ctx: &dyn TaskContext, attempt: usize) -> PluginResult<()> {
    let until = Instant::now() + Duration::from_millis(250 * attempt as u64);
    while Instant::now() < until {
        if ctx.is_cancelled() {
            return Err(cancelled());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

fn valid_range(value: Option<&reqwest::header::HeaderValue>, offset: u64, size: u64) -> bool {
    let Some((range, total)) = value
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes "))
        .and_then(|value| value.split_once('/'))
    else {
        return false;
    };
    let Some((from, to)) = range.split_once('-') else {
        return false;
    };
    matches!((from.parse::<u64>(), to.parse::<u64>(), total.parse::<u64>()),
        (Ok(from), Ok(to), Ok(total)) if from == offset && to >= from && to < total && total == size)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResourceStatus {
    pub id: String,
    pub size: u64,
    pub license: Option<String>,
    pub installed: bool,
    /// 已下载但未完成的字节数（可续传）
    pub partial: u64,
    pub installed_at: Option<u64>,
    /// 已下载的是旧版本（插件声明的校验值变了），需要重新下载
    pub outdated: bool,
    /// 实际占用的磁盘空间：已下载文件（含旧版本）与未完成的部分
    pub on_disk: u64,
}

/// 不再被任何插件声明的资源：插件已卸载，或新版本不再使用这个模型
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Orphan {
    pub plugin_id: String,
    pub id: String,
    pub size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    sha256: String,
    size: u64,
    url: String,
    installed_at: u64,
}

pub struct Resources {
    root: RwLock<PathBuf>,
    /// 正在迁移存放位置：期间不允许下载
    moving: AtomicBool,
}

fn invalid_id(id: &str) -> PluginError {
    PluginError::new("resource.invalid_id").with("id", id)
}

fn io_error(err: std::io::Error, path: &Path) -> PluginError {
    PluginError::new("fs.io")
        .with("path", path.to_string_lossy().as_ref())
        .with("detail", err.to_string())
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or(url)
        .to_owned()
}

fn client() -> PluginResult<reqwest::blocking::Client> {
    // 与 updater 共用 rustls 的 ring 实现，只需安装一次
    static PROVIDER: Once = Once::new();
    PROVIDER.call_once(|| {
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
    });
    reqwest::blocking::Client::builder()
        .user_agent(concat!("ToolForge/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(STALL_TIMEOUT)
        .build()
        .map_err(|e| PluginError::new("resource.network").with("detail", e.to_string()))
}

/// 下载小文件（插件索引、插件包）到内存，超过 max 字节时报错
pub fn fetch_bytes(url: &str, max: u64) -> PluginResult<Vec<u8>> {
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return Err(PluginError::new("resource.insecure_url").with("url", url));
    }
    let network = |e: reqwest::Error| {
        PluginError::new("resource.network")
            .with("host", host(url))
            .with("detail", e.to_string())
    };
    let response = client()?.get(url).send().map_err(network)?;
    let status = response.status();
    if !status.is_success() {
        return Err(PluginError::new("resource.http_status")
            .with("host", host(url))
            .with("status", status.as_u16()));
    }
    let mut body = Vec::new();
    response.take(max + 1).read_to_end(&mut body).map_err(|e| {
        PluginError::new("resource.network")
            .with("host", host(url))
            .with("detail", e.to_string())
    })?;
    if body.len() as u64 > max {
        return Err(PluginError::new("resource.too_large").with("limit", max));
    }
    Ok(body)
}

impl Resources {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root: RwLock::new(root),
            moving: AtomicBool::new(false),
        }
    }

    fn current_root(&self) -> PathBuf {
        self.root.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn dir(&self, plugin_id: &str) -> PluginResult<PathBuf> {
        // 插件 id 形如 org.devlive.toolforge.xxx，同样不允许路径分隔符
        if plugin_id.is_empty() || plugin_id.contains(['/', '\\']) || plugin_id.starts_with('.') {
            return Err(PluginError::new("resource.invalid_id").with("id", plugin_id));
        }
        Ok(self.current_root().join(plugin_id))
    }

    fn paths(&self, plugin_id: &str, id: &str) -> PluginResult<(PathBuf, PathBuf, PathBuf)> {
        if !ResourceSpec::valid_id(id) {
            return Err(invalid_id(id));
        }
        let dir = self.dir(plugin_id)?;
        Ok((
            dir.join(id),
            dir.join(format!("{id}.json")),
            dir.join(format!("{id}.part")),
        ))
    }

    fn record(&self, plugin_id: &str, id: &str) -> Option<(PathBuf, Record)> {
        let (file, meta, _) = self.paths(plugin_id, id).ok()?;
        let record: Record = serde_json::from_slice(&fs::read(meta).ok()?).ok()?;
        let size = fs::metadata(&file).ok()?.len();
        (size == record.size).then_some((file, record))
    }

    /// 已安装资源的路径
    pub fn path(&self, plugin_id: &str, id: &str) -> Option<PathBuf> {
        self.record(plugin_id, id).map(|(file, _)| file)
    }

    pub fn status(&self, plugin_id: &str, specs: &[ResourceSpec]) -> Vec<ResourceStatus> {
        specs
            .iter()
            .map(|spec| {
                let found = self.record(plugin_id, &spec.id);
                let stale_size = found
                    .as_ref()
                    .filter(|(_, r)| r.sha256 != spec.sha256)
                    .map(|(_, r)| r.size);
                let record = found.filter(|(_, r)| r.sha256 == spec.sha256);
                let partial = self
                    .paths(plugin_id, &spec.id)
                    .ok()
                    .and_then(|(_, _, part)| fs::metadata(part).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                ResourceStatus {
                    id: spec.id.clone(),
                    size: spec.size,
                    license: spec.license.clone(),
                    installed: record.is_some(),
                    partial,
                    installed_at: record.as_ref().map(|(_, r)| r.installed_at),
                    outdated: stale_size.is_some(),
                    on_disk: record.map_or(0, |(_, r)| r.size) + stale_size.unwrap_or(0) + partial,
                }
            })
            .collect()
    }

    /// 资源存放目录
    pub fn root(&self) -> PathBuf {
        self.current_root()
    }

    /// 找出目录中不属于 `known`（插件 id → 声明的资源 id）的资源及其占用空间
    pub fn orphans(&self, known: &[(String, Vec<String>)]) -> Vec<Orphan> {
        let mut out = Vec::new();
        let Ok(dirs) = fs::read_dir(self.current_root()) else {
            return out;
        };
        for dir in dirs.flatten() {
            let plugin_id = dir.file_name().to_string_lossy().into_owned();
            if self.dir(&plugin_id).is_err() || !dir.path().is_dir() {
                continue;
            }
            let declared = known
                .iter()
                .find(|(id, _)| *id == plugin_id)
                .map(|(_, ids)| ids.as_slice())
                .unwrap_or(&[]);
            let mut sizes: std::collections::BTreeMap<String, u64> =
                std::collections::BTreeMap::new();
            let Ok(files) = fs::read_dir(dir.path()) else {
                continue;
            };
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                let id = name
                    .strip_suffix(".json")
                    .or_else(|| name.strip_suffix(".part"))
                    .unwrap_or(&name)
                    .to_owned();
                if !ResourceSpec::valid_id(&id) || declared.contains(&id) {
                    continue;
                }
                let size = file.metadata().map(|m| m.len()).unwrap_or(0);
                *sizes.entry(id).or_default() += size;
            }
            out.extend(sizes.into_iter().map(|(id, size)| Orphan {
                plugin_id: plugin_id.clone(),
                id,
                size,
            }));
        }
        out.sort_by(|a, b| (&a.plugin_id, &a.id).cmp(&(&b.plugin_id, &b.id)));
        out
    }

    /// 把所有资源迁移到 `target`：逐个复制并核对大小，全部完成后切换目录，再删除旧目录。
    /// 复制失败或取消时删除已复制的部分，继续使用原目录。返回旧目录是否没能删干净。
    pub fn relocate(
        &self,
        target: &Path,
        cancel: &dyn Fn() -> bool,
        progress: &dyn Fn(u64, u64),
    ) -> PluginResult<bool> {
        let current = self.current_root();
        if target == current {
            return Ok(false);
        }
        if !target.is_absolute() || target.starts_with(&current) || current.starts_with(target) {
            return Err(PluginError::new("resource.move_invalid")
                .with("path", target.to_string_lossy().as_ref()));
        }
        if fs::read_dir(target).is_ok_and(|mut entries| entries.next().is_some()) {
            return Err(PluginError::new("resource.move_not_empty")
                .with("path", target.to_string_lossy().as_ref()));
        }
        if self.moving.swap(true, Ordering::SeqCst) {
            return Err(PluginError::new("resource.moving"));
        }
        struct Reset<'a>(&'a AtomicBool);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _reset = Reset(&self.moving);

        let files = files_under(&current);
        let total: u64 = files.iter().map(|(_, size)| size).sum();
        let created = !target.exists();
        let result = copy_all(&current, target, &files, total, cancel, progress);
        if let Err(error) = result {
            if created {
                let _ = fs::remove_dir_all(target);
            } else {
                for (relative, _) in &files {
                    let _ = fs::remove_file(target.join(relative));
                }
            }
            return Err(error);
        }
        *self.root.write().unwrap_or_else(|e| e.into_inner()) = target.to_path_buf();
        let leftover = current.exists() && fs::remove_dir_all(&current).is_err();
        Ok(leftover)
    }

    pub fn remove(&self, plugin_id: &str, id: &str) -> AppResult<()> {
        let (file, meta, part) = self.paths(plugin_id, id).map_err(AppError::from)?;
        for path in [meta, file, part] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_error(e, &path).into()),
            }
        }
        Ok(())
    }

    /// 下载并校验资源；已安装则直接返回。依次尝试各个地址，支持断点续传与取消。
    pub fn download(
        &self,
        plugin_id: &str,
        spec: &ResourceSpec,
        ctx: &dyn TaskContext,
    ) -> PluginResult<PathBuf> {
        if self.moving.load(Ordering::SeqCst) {
            return Err(PluginError::new("resource.moving"));
        }
        let (file, meta, part) = self.paths(plugin_id, &spec.id)?;
        if let Some((path, record)) = self.record(plugin_id, &spec.id)
            && record.sha256 == spec.sha256
        {
            ctx.log(
                LogLevel::Info,
                "resource.already_installed",
                json!({ "id": spec.id }),
            );
            return Ok(path);
        }
        if spec.urls.is_empty() {
            return Err(PluginError::new("resource.no_source").with("id", spec.id.as_str()));
        }
        let root = self.current_root();
        fs::create_dir_all(file.parent().unwrap_or(&root)).map_err(|e| io_error(e, &root))?;

        let client = client()?;
        let start = Instant::now();
        let mut last_error = None;
        'sources: for url in &spec.urls {
            for attempt in 1..=SOURCE_ATTEMPTS {
                if ctx.is_cancelled() {
                    return Err(cancelled());
                }
                ctx.log(
                LogLevel::Info,
                "resource.download_start",
                json!({ "id": spec.id, "host": host(url), "size": spec.size, "attempt": attempt }),
            );
                match self.fetch(&client, url, spec, &part, ctx) {
                    Ok(()) => {
                        last_error = None;
                        let record = Record {
                            sha256: spec.sha256.clone(),
                            size: spec.size,
                            url: url.clone(),
                            installed_at: now_millis() as u64,
                        };
                        fs::rename(&part, &file).map_err(|e| io_error(e, &file))?;
                        let json = serde_json::to_vec_pretty(&record).unwrap_or_default();
                        fs::write(&meta, json).map_err(|e| io_error(e, &meta))?;
                        ctx.log(
                            LogLevel::Info,
                            "resource.installed",
                            json!({ "id": spec.id, "ms": start.elapsed().as_millis() as u64 }),
                        );
                        break 'sources;
                    }
                    Err(err) if err.code == "task.cancelled" => {
                        ctx.log(LogLevel::Warn, "resource.paused", json!({ "id": spec.id }));
                        return Err(err);
                    }
                    Err(err) => {
                        let again = attempt < SOURCE_ATTEMPTS && retryable(&err);
                        ctx.log(
                            LogLevel::Warn,
                            "resource.source_failed",
                            json!({ "host": host(url), "code": err.code }),
                        );
                        last_error = Some(err);
                        if !again {
                            break;
                        }
                        ctx.log(LogLevel::Warn, "resource.retry", json!({ "host": host(url), "attempt": attempt + 1, "total": SOURCE_ATTEMPTS }));
                        retry_delay(ctx, attempt)?;
                    }
                }
            }
        }
        match last_error {
            Some(err) => Err(err),
            None => Ok(file),
        }
    }

    fn fetch(
        &self,
        client: &reqwest::blocking::Client,
        url: &str,
        spec: &ResourceSpec,
        part: &Path,
        ctx: &dyn TaskContext,
    ) -> PluginResult<()> {
        let network = |e: reqwest::Error| {
            PluginError::new("resource.network")
                .with("host", host(url))
                .with("detail", e.to_string())
        };

        // 续传：先对已下载部分计算哈希
        let mut hasher = Sha256::new();
        let mut offset = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        if offset > spec.size {
            fs::remove_file(part).map_err(|e| io_error(e, part))?;
            offset = 0;
        }
        if offset > 0 {
            let mut existing = File::open(part).map_err(|e| io_error(e, part))?;
            let mut buffer = vec![0u8; CHUNK];
            let mut remaining = offset;
            while remaining > 0 {
                if ctx.is_cancelled() {
                    return Err(cancelled());
                }
                let read = existing
                    .read(&mut buffer[..CHUNK.min(remaining as usize)])
                    .map_err(|e| io_error(e, part))?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
                remaining -= read as u64;
            }
            drop(existing);
            if offset == spec.size {
                if to_hex(&hasher.clone().finalize()) == spec.sha256.to_ascii_lowercase() {
                    ctx.progress(spec.size, spec.size);
                    ctx.log(LogLevel::Info, "resource.verified", json!({ "id": spec.id, "sha256": &spec.sha256[..16.min(spec.sha256.len())] }));
                    return Ok(());
                }
                fs::remove_file(part).map_err(|e| io_error(e, part))?;
                offset = 0;
                hasher = Sha256::new();
            }
        }

        let mut request = client
            .get(url)
            .header(reqwest::header::ACCEPT_ENCODING, "identity");
        if offset > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        }
        let mut response = request.send().map_err(network)?;
        let status = response.status();
        if (status == reqwest::StatusCode::PARTIAL_CONTENT
            && !valid_range(
                response.headers().get(reqwest::header::CONTENT_RANGE),
                offset,
                spec.size,
            ))
            || (status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && offset > 0)
        {
            match fs::remove_file(part) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(io_error(error, part)),
            }
            return Err(PluginError::new("resource.range_mismatch").with("host", host(url)));
        }
        if !status.is_success() {
            return Err(PluginError::new("resource.http_status")
                .with("status", status.as_u16())
                .with("host", host(url)));
        }
        // 服务器不支持 Range 时从头开始
        if offset > 0 && status != reqwest::StatusCode::PARTIAL_CONTENT {
            offset = 0;
            hasher = Sha256::new();
        }
        if offset > 0 {
            ctx.log(
                LogLevel::Info,
                "resource.resumed",
                json!({ "id": spec.id, "offset": offset }),
            );
        }

        let mut out = OpenOptions::new()
            .create(true)
            .write(true)
            .append(offset > 0)
            .truncate(offset == 0)
            .open(part)
            .map_err(|e| io_error(e, part))?;
        let mut done = offset;
        let mut buffer = vec![0u8; CHUNK];
        ctx.progress(done, spec.size);
        loop {
            if ctx.is_cancelled() {
                let _ = out.flush();
                return Err(cancelled());
            }
            let read = response.read(&mut buffer).map_err(|e| {
                PluginError::new("resource.network")
                    .with("host", host(url))
                    .with("detail", e.to_string())
            })?;
            if read == 0 {
                break;
            }
            out.write_all(&buffer[..read])
                .map_err(|e| io_error(e, part))?;
            hasher.update(&buffer[..read]);
            done += read as u64;
            if done > spec.size {
                break;
            }
            ctx.progress(done, spec.size);
        }
        out.flush().map_err(|e| io_error(e, part))?;
        drop(out);

        if done != spec.size {
            // 连接中途断开：保留已下载部分以便续传；超出预期大小则丢弃
            if done > spec.size {
                let _ = fs::remove_file(part);
            }
            return Err(PluginError::new("resource.size_mismatch")
                .with("expected", spec.size)
                .with("actual", done));
        }
        let actual = to_hex(&hasher.finalize());
        if actual != spec.sha256.to_ascii_lowercase() {
            let _ = fs::remove_file(part);
            return Err(PluginError::new("resource.checksum_mismatch").with("id", spec.id.as_str()));
        }
        ctx.log(
            LogLevel::Info,
            "resource.verified",
            json!({ "id": spec.id, "sha256": &actual[..16] }),
        );
        Ok(())
    }
}

/// 目录下所有文件的相对路径与大小（资源目录只有两层：插件目录与其中的文件）
fn files_under(root: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else if let Ok(relative) = path.strip_prefix(root) {
                out.push((relative.to_path_buf(), meta.len()));
            }
        }
    }
    out.sort();
    out
}

fn copy_all(
    from: &Path,
    to: &Path,
    files: &[(PathBuf, u64)],
    total: u64,
    cancel: &dyn Fn() -> bool,
    progress: &dyn Fn(u64, u64),
) -> PluginResult<()> {
    fs::create_dir_all(to).map_err(|e| io_error(e, to))?;
    let mut done = 0u64;
    let mut buffer = vec![0u8; CHUNK];
    for (relative, size) in files {
        let source = from.join(relative);
        let dest = to.join(relative);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| io_error(e, parent))?;
        }
        let mut input = File::open(&source).map_err(|e| io_error(e, &source))?;
        let mut output = File::create(&dest).map_err(|e| io_error(e, &dest))?;
        let mut copied = 0u64;
        loop {
            if cancel() {
                return Err(cancelled());
            }
            let read = input.read(&mut buffer).map_err(|e| io_error(e, &source))?;
            if read == 0 {
                break;
            }
            output
                .write_all(&buffer[..read])
                .map_err(|e| io_error(e, &dest))?;
            copied += read as u64;
            done += read as u64;
            progress(done, total);
        }
        output.sync_all().map_err(|e| io_error(e, &dest))?;
        if copied != *size {
            return Err(PluginError::new("resource.move_mismatch")
                .with("path", relative.to_string_lossy().as_ref()));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "resources_test.rs"]
mod tests;
