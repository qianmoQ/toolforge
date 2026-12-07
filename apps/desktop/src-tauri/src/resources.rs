//! 插件资源（模型等）：查询状态、以任务方式下载（实时进度与日志）、删除；
//! 以及模型管理页用的总览：所有插件的资源、占用空间与不再被使用的旧文件。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tf_core::{AppError, AppResult, Orphan, ResourceStatus, Store, TaskEvent};
use tf_plugin_api::ResourceSpec;

use crate::AppState;
use crate::tasks::TauriSink;

/// 下载任务在任务中心显示的函数名
pub const DOWNLOAD_FUNCTION: &str = "download_resource";

type Key = (String, String);

/// 正在下载的资源，避免同一资源并发下载
#[derive(Default)]
pub struct ActiveDownloads(Arc<Mutex<HashSet<Key>>>);

impl ActiveDownloads {
    fn claim(&self, key: Key) -> Option<Claim> {
        let mut set = self.0.lock().unwrap_or_else(|e| e.into_inner());
        set.insert(key.clone()).then(|| Claim {
            set: self.0.clone(),
            key,
        })
    }

    fn is_empty(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    fn contains(&self, key: &Key) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(key)
    }
}

/// 下载占用标记；任务结束（包括失败、panic 或未能启动）时自动释放
struct Claim {
    set: Arc<Mutex<HashSet<Key>>>,
    key: Key,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.set
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.key);
    }
}

fn spec(state: &AppState, plugin_id: &str, resource_id: &str) -> AppResult<ResourceSpec> {
    state
        .plugins
        .get(plugin_id)?
        .manifest()
        .resources
        .iter()
        .find(|r| r.id == resource_id)
        .cloned()
        .ok_or_else(|| {
            AppError::new("resource.unknown")
                .with("plugin", plugin_id)
                .with("id", resource_id)
        })
}

#[tauri::command]
pub fn resource_list(
    state: State<'_, AppState>,
    plugin_id: String,
) -> AppResult<Vec<ResourceStatus>> {
    let plugin = state.plugins.get(&plugin_id)?;
    Ok(state
        .resources
        .status(&plugin_id, &plugin.manifest().resources))
}

#[tauri::command]
pub fn resource_download(
    app: AppHandle,
    state: State<'_, AppState>,
    active: State<'_, ActiveDownloads>,
    plugin_id: String,
    resource_id: String,
    on_event: Channel<TaskEvent>,
) -> AppResult<String> {
    let spec = spec(&state, &plugin_id, &resource_id)?;
    let claim = active
        .claim((plugin_id.clone(), resource_id.clone()))
        .ok_or_else(|| AppError::new("resource.busy").with("id", resource_id.as_str()))?;
    let resources = state.resources.clone();
    let sink = Arc::new(TauriSink::new(on_event, app));
    let pid = plugin_id.clone();
    state
        .tasks
        .start(&plugin_id, DOWNLOAD_FUNCTION, sink, move |ctx| {
            let _claim = claim;
            resources
                .download(&pid, &spec, ctx)
                .map(|_| json!({ "id": spec.id }))
                .map_err(AppError::from)
        })
}

#[tauri::command]
pub fn resource_delete(
    state: State<'_, AppState>,
    active: State<'_, ActiveDownloads>,
    plugin_id: String,
    resource_id: String,
) -> AppResult<()> {
    spec(&state, &plugin_id, &resource_id)?;
    if active.contains(&(plugin_id.clone(), resource_id.clone())) {
        return Err(AppError::new("resource.busy").with("id", resource_id));
    }
    state.resources.remove(&plugin_id, &resource_id)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginResources {
    pub plugin_id: String,
    pub resources: Vec<ResourceStatus>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// 资源存放目录
    pub root: String,
    /// 是否在默认位置（应用数据目录下）
    pub is_default: bool,
    pub plugins: Vec<PluginResources>,
    pub orphans: Vec<Orphan>,
}

/// 插件 id → 声明的资源 id
fn declared(state: &AppState) -> Vec<(String, Vec<String>)> {
    state
        .plugins
        .manifests()
        .into_iter()
        .map(|m| {
            (
                m.id.clone(),
                m.resources.iter().map(|r| r.id.clone()).collect(),
            )
        })
        .collect()
}

#[tauri::command]
pub fn resource_overview(app: AppHandle, state: State<'_, AppState>) -> Overview {
    let plugins = state
        .plugins
        .manifests()
        .into_iter()
        .filter(|m| !m.resources.is_empty())
        .map(|m| PluginResources {
            resources: state.resources.status(&m.id, &m.resources),
            plugin_id: m.id,
        })
        .collect();
    Overview {
        root: state.resources.root().to_string_lossy().into_owned(),
        is_default: default_root(&app).is_ok_and(|d| d == state.resources.root()),
        plugins,
        orphans: state.resources.orphans(&declared(&state)),
    }
}

/// 删除不再被任何插件声明的资源；仍被声明的资源要从插件里删除
#[tauri::command]
pub fn resource_delete_orphan(
    state: State<'_, AppState>,
    plugin_id: String,
    resource_id: String,
) -> AppResult<()> {
    let orphan = state
        .resources
        .orphans(&declared(&state))
        .into_iter()
        .any(|o| o.plugin_id == plugin_id && o.id == resource_id);
    if !orphan {
        return Err(AppError::new("resource.in_use").with("id", resource_id));
    }
    state.resources.remove(&plugin_id, &resource_id)
}

/// 设置中保存的资源目录；未保存或已不存在时用默认位置
pub const ROOT_KEY: &str = "resourcesRoot";
/// 迁移到用户选择的文件夹时，在其中新建这个子目录，不与已有文件混在一起
pub const MOVED_DIR: &str = "ToolForge Models";

pub fn default_root_in(data_dir: &Path) -> PathBuf {
    data_dir.join("resources")
}

fn default_root(app: &AppHandle) -> AppResult<PathBuf> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::new("fs.io").with("detail", e.to_string()))?;
    Ok(default_root_in(&data_dir))
}

/// 启动时使用的资源目录
pub fn initial_root(store: &Store, data_dir: &Path) -> PathBuf {
    store
        .kv_get(ROOT_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(PathBuf::from))
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| default_root_in(data_dir))
}

/// 迁移的取消标记
#[derive(Default)]
pub struct Relocation(Arc<AtomicBool>);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relocated {
    pub root: String,
    /// 旧目录没能删干净（文件被占用等），需要手动清理
    pub leftover: bool,
}

/// 把模型迁移到 `directory` 下的 ToolForge Models；`directory` 为空时迁回默认位置。
/// 进度为 (已复制字节, 总字节)，大约每 200 毫秒推送一次
#[tauri::command]
pub async fn resource_relocate(
    app: AppHandle,
    state: State<'_, AppState>,
    active: State<'_, ActiveDownloads>,
    relocation: State<'_, Relocation>,
    directory: Option<String>,
    on_progress: Channel<(u64, u64)>,
) -> AppResult<Relocated> {
    if !active.is_empty() {
        return Err(AppError::new("resource.downloading"));
    }
    let target = match directory.filter(|d| !d.trim().is_empty()) {
        Some(directory) => PathBuf::from(directory).join(MOVED_DIR),
        None => default_root(&app)?,
    };
    let is_default = default_root(&app)? == target;
    let resources = state.resources.clone();
    let store = state.store.clone();
    let cancel = relocation.0.clone();
    cancel.store(false, Ordering::SeqCst);
    let leftover = tauri::async_runtime::spawn_blocking(move || {
        let last = Mutex::new(Instant::now() - Duration::from_secs(1));
        let report = |done: u64, total: u64| {
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if done == total || last.elapsed() >= Duration::from_millis(200) {
                *last = Instant::now();
                let _ = on_progress.send((done, total));
            }
        };
        let leftover = resources.relocate(&target, &|| cancel.load(Ordering::SeqCst), &report)?;
        // 默认位置不保存，便于以后应用数据目录变化
        let saved = if is_default {
            Value::Null
        } else {
            Value::String(target.to_string_lossy().into_owned())
        };
        store.kv_set(ROOT_KEY, &saved)?;
        Ok::<_, AppError>((target, leftover))
    })
    .await
    .map_err(|e| AppError::new("app.unknown").with("detail", e.to_string()))??;
    Ok(Relocated {
        root: leftover.0.to_string_lossy().into_owned(),
        leftover: leftover.1,
    })
}

#[tauri::command]
pub fn resource_relocate_cancel(relocation: State<'_, Relocation>) {
    relocation.0.store(true, Ordering::SeqCst);
}
