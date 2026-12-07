//! ToolForge 核心服务：应用日志、错误码、SQLite 存储、插件注册表、耗时任务、历史记录、Markdown 解析。

pub mod applog;
pub mod error;
pub mod history;
pub mod markdown;
pub mod registry;
pub mod resources;
pub mod store;
pub mod task;

pub use applog::AppLog;
pub use error::{AppError, AppResult};
pub use registry::{PluginRegistry, Suggestion, preview};
pub use resources::{Orphan, ResourceStatus, Resources};
pub use store::{AgentPath, HistoryEntry, InterfaceGrant, Store, TaskRecord};
pub use task::{EventSink, LogLine, TaskEvent, TaskManager, TaskRunner, TaskStatus};
