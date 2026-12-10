mod crash;
pub(crate) mod inspection;
mod memory;
pub(crate) mod perf;
mod pipe;
mod saved;

use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};

use crate::Phase;
use pipe::{Access, Pipe};

const MAX_SOURCE: usize = 64 * 1024;
const MAX_INSPECT_SOURCE: usize = MAX_SOURCE;
const MAX_REPLY: usize = 512 * 1024;
const MAX_JOB_RECORD: usize = 1024 * 1024;
const MAX_PENDING: usize = 8;
const MAX_HISTORY: usize = 32;
const MAX_LOGS: usize = 512;
const HEARTBEAT: Duration = Duration::from_secs(4);
const CONTROL: &str = "control.json";
const HELLO: &str = "hello.json";
const OFFER: &str = "offer.json";
const CLAIM: &str = "claim.json";
const PERMIT: &str = "permit.json";
const RESULT: &str = "result.json";
const COMMIT: &str = "commit.json";
const EXCHANGE_FILES: [&str; 7] = [CONTROL, HELLO, OFFER, CLAIM, PERMIT, RESULT, COMMIT];

static DEBUG: Mutex<Option<Arc<Service>>> = Mutex::new(None);
static FACADE_REGISTRATION: OnceLock<Result<(), &'static str>> = OnceLock::new();
const TRAINER_LOG_TARGET: &str = "rustic_trainer";
static TRAINER_LOGGER: TrainerLogger = TrainerLogger;

struct TrainerLogger;

impl log::Log for TrainerLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == TRAINER_LOG_TARGET
    }

    fn log(&self, record: &log::Record<'_>) {
        if let Some(debug) = service() {
            record_facade(&debug, record);
        }
    }

    fn flush(&self) {}
}

fn record_facade(service: &Service, record: &log::Record<'_>) {
    if record.target() != TRAINER_LOG_TARGET {
        return;
    }
    let level = match record.level() {
        log::Level::Error => Level::Error,
        log::Level::Warn => Level::Warn,
        log::Level::Info => Level::Info,
        log::Level::Debug => Level::Debug,
        log::Level::Trace => Level::Trace,
    };
    service.record(level, &record.args().to_string());
}

fn service() -> Option<Arc<Service>> {
    DEBUG.lock().ok()?.clone()
}

pub(crate) fn rpc_enabled() -> bool {
    service().is_some_and(|debug| {
        debug.enabled.load(Ordering::Acquire) && !debug.paused_for_reload.load(Ordering::Acquire)
    })
}

pub(crate) fn initialize(data_dir: Option<&Path>) -> Result<(), &'static str> {
    FACADE_REGISTRATION
        .get_or_init(|| {
            log::set_logger(&TRAINER_LOGGER)
                .map_err(|_| "Another log logger is already registered")?;
            log::set_max_level(log::LevelFilter::Trace);
            Ok(())
        })
        .as_ref()
        .map_err(|reason| *reason)?;
    let debug = Arc::new(Service::new(data_dir.map(|dir| dir.join("debug-ipc-v1"))));
    debug.library.get_or_init(|| {
        data_dir
            .ok_or_else(|| "Trainer data directory unavailable".to_owned())
            .and_then(|dir| saved::Library::start(dir).map_err(|error| error.to_string()))
    });
    *DEBUG.lock().expect("debug service slot") = Some(debug);
    crash::install(data_dir);
    Ok(())
}

pub(crate) fn idle_for_reload() -> bool {
    let Some(debug) = service() else { return true };
    debug.paused_for_reload.store(true, Ordering::Release);
    perf::set_enabled(false);
    debug.inspection.hide();
    crate::screenshot::cancel_for_reload();
    debug
        .status
        .try_lock()
        .is_ok_and(|status| status.jobs.iter().all(|job| job.state.terminal()))
}

pub(crate) fn resume_after_reload() {
    if let Some(debug) = service() {
        debug.paused_for_reload.store(false, Ordering::Release);
        perf::set_enabled(debug.enabled.load(Ordering::Acquire));
    }
}

pub(crate) fn shutdown() {
    perf::set_enabled(false);
    crash::uninstall();
    let debug = DEBUG.lock().expect("debug service slot").take();
    let Some(debug) = debug else { return };
    debug.stopping.store(true, Ordering::Release);
    debug.enabled.store(false, Ordering::Release);
    debug.inspection.hide();
    crate::screenshot::cancel_for_reload();
    let worker = debug.worker.lock().expect("debug worker lock").take();
    if let Some(worker) = worker {
        worker.thread().unpark();
        let _ = worker.join();
    }
}

pub(crate) fn apply_settings(log_level: u8, rpc_enabled: bool) {
    let Some(debug) = service() else { return };
    debug.level.store(log_level.min(5), Ordering::Relaxed);
    if debug.enabled.load(Ordering::Acquire) != rpc_enabled {
        debug.set_enabled(rpc_enabled);
    }
}

pub(crate) fn inspection_mailbox() -> Option<Arc<inspection::Mailbox>> {
    service()
        .filter(|debug| {
            debug.enabled.load(Ordering::Acquire)
                && !debug.paused_for_reload.load(Ordering::Acquire)
        })
        .map(|debug| Arc::clone(&debug.inspection))
}

pub(crate) fn hide_inspection() {
    if let Some(debug) = service() {
        debug.inspection.hide();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Off,
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl Level {
    const ALL: [Self; 6] = [
        Self::Off,
        Self::Error,
        Self::Warn,
        Self::Info,
        Self::Debug,
        Self::Trace,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Error => "Error",
            Self::Warn => "Warn",
            Self::Info => "Info",
            Self::Debug => "Debug",
            Self::Trace => "Trace",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
pub(crate) struct LogSnapshot {
    pub(crate) seq: u64,
    pub(crate) level: String,
    pub(crate) message: String,
}

pub(crate) fn recent_logs_snapshot(limit: usize) -> Vec<LogSnapshot> {
    let Some(debug) = DEBUG.try_lock().ok().and_then(|service| service.clone()) else {
        return Vec::new();
    };
    let Ok(logs) = debug.logs.try_lock() else {
        return Vec::new();
    };
    logs.iter()
        .skip(logs.len().saturating_sub(limit))
        .map(|entry| LogSnapshot {
            seq: entry.seq,
            level: entry.level.label().to_lowercase(),
            message: entry.message.clone(),
        })
        .collect()
}

#[derive(Serialize)]
struct Log {
    seq: u64,
    level: Level,
    message: String,
}

struct Service {
    directory: Option<PathBuf>,
    library: OnceLock<Result<saved::Library, String>>,
    enabled: AtomicBool,
    stopping: AtomicBool,
    paused_for_reload: AtomicBool,
    revision: AtomicU64,
    inspection: Arc<inspection::Mailbox>,
    level: AtomicU8,
    phase: AtomicU8,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
    status: Mutex<Status>,
    panel: Mutex<Panel>,
    logs: Mutex<VecDeque<Log>>,
}

impl Service {
    fn library_call(&self, method: &str, params: Value) -> RpcResult {
        let library = self
            .library
            .get()
            .and_then(|result| result.as_ref().ok())
            .ok_or((-32010, "Script library unavailable"))?;
        library.call(method, params).map_err(|error| {
            self.log(Level::Warn, &format!("Script library: {error}"));
            if error.contains("invalid script ID") {
                (-32602, "Invalid script ID")
            } else if error.contains("not found") || error.contains("cannot find") {
                (-32011, "Script or file not found")
            } else if error.contains("source")
                || error.contains("name")
                || error.contains("description")
            {
                (-32602, "Invalid script source or metadata")
            } else {
                (-32010, "Script library operation failed; see Trainer logs")
            }
        })
    }
    fn new(directory: Option<PathBuf>) -> Self {
        Self {
            directory,
            library: OnceLock::new(),
            enabled: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            paused_for_reload: AtomicBool::new(false),
            revision: AtomicU64::new(0),
            inspection: Arc::new(inspection::Mailbox::default()),
            level: AtomicU8::new(Level::Info as u8),
            phase: AtomicU8::new(Phase::Starting as u8),
            worker: Mutex::new(None),
            status: Mutex::new(Status::default()),
            panel: Mutex::new(Panel::default()),
            logs: Mutex::new(VecDeque::new()),
        }
    }

    fn level(&self) -> Level {
        Level::ALL[self.level.load(Ordering::Relaxed) as usize]
    }

    fn log(&self, level: Level, message: &str) -> bool {
        if level as u8 > self.level.load(Ordering::Relaxed) {
            return false;
        }
        let log_level = match level {
            Level::Off => return false,
            Level::Error => log::Level::Error,
            Level::Warn => log::Level::Warn,
            Level::Info => log::Level::Info,
            Level::Debug => log::Level::Debug,
            Level::Trace => log::Level::Trace,
        };
        log::log!(target: TRAINER_LOG_TARGET, log_level, "{}", message);
        true
    }

    fn record(&self, level: Level, message: &str) {
        if level as u8 > self.level.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut logs) = self.logs.lock() {
            let seq = logs.back().map_or(1, |log| log.seq + 1);
            if logs.len() >= MAX_LOGS {
                logs.pop_front();
            }
            let end = message.floor_char_boundary(message.len().min(1024));
            logs.push_back(Log {
                seq,
                level,
                message: message[..end].into(),
            });
        }
    }

    fn set_enabled(self: &Arc<Self>, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
        perf::set_enabled(enabled && !self.paused_for_reload.load(Ordering::Acquire));
        if !enabled {
            self.inspection.hide();
        }
        self.revision.fetch_add(1, Ordering::AcqRel);
        let mut worker = self.worker.lock().expect("debug worker lock");
        if enabled && worker.is_none() {
            let service = Arc::clone(self);
            match std::thread::Builder::new()
                .name("re4r-debug".into())
                .spawn(move || service.run())
            {
                Ok(handle) => *worker = Some(handle),
                Err(error) => self.fail(&error.to_string()),
            }
        }
        if let Some(worker) = worker.as_ref() {
            worker.thread().unpark();
        }
    }

    fn fail(&self, message: &str) {
        self.enabled.store(false, Ordering::Release);
        perf::set_enabled(false);
        self.inspection.hide();
        let mut status = self.status.lock().expect("debug status lock");
        status.error = Some(message.into());
        status.ready = false;
        status.listening = false;
        drop(status);
        self.log(Level::Error, message);
    }

    fn run(&self) {
        while !self.stopping.load(Ordering::Acquire) {
            if self.enabled.load(Ordering::Acquire) {
                let revision = self.revision.load(Ordering::Acquire);
                if let Err(error) = self.serve(revision)
                    && self.revision.load(Ordering::Acquire) == revision
                {
                    self.fail(&format!("Debug endpoint: {error}"));
                }
            } else {
                std::thread::park();
            }
        }
    }

    fn serve(&self, revision: u64) -> io::Result<()> {
        let enabled = || {
            self.enabled.load(Ordering::Acquire)
                && self.revision.load(Ordering::Acquire) == revision
        };
        let directory = self
            .directory
            .as_ref()
            .ok_or_else(|| io::Error::other("Trainer data directory unavailable"))?;
        let access = Access::for_current_logon()?;
        let pipe = Pipe::open(pipe::NAME, &access)
            .map_err(|error| io::Error::other(format!("could not open {}: {error}", pipe::NAME)))?;
        access.protect_directory(directory)?;
        let mut bridge = Bridge::start(directory)?;
        {
            let mut status = self.status.lock().expect("debug status lock");
            status.listening = true;
            status.session = Some(bridge.session.clone());
            status.sequence = 0;
            status.error = None;
        }
        self.log(Level::Info, "Local JSON-RPC listening");
        while enabled() {
            let mut failure = None;
            let exchange = pipe.exchange(&mut |input| {
                if !enabled() {
                    return None;
                }
                let pump = bridge.pump(&mut self.status.lock().expect("debug status lock"), self);
                if let Err(error) = pump {
                    failure = Some(error);
                    return None;
                }
                Some(input.map_or_else(Vec::new, |frame| self.rpc(frame, &mut bridge)))
            });
            if let Some(error) = failure {
                bridge.stop(&mut self.status.lock().expect("debug status lock"), self);
                return Err(error);
            }
            if let Err(error) = exchange
                && enabled()
            {
                self.log(Level::Trace, &format!("Pipe client disconnected: {error}"));
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        bridge.stop(&mut self.status.lock().expect("debug status lock"), self);
        self.log(Level::Info, "Local JSON-RPC closed");
        Ok(())
    }

    fn rpc(&self, frame: &[u8], bridge: &mut Bridge<'_>) -> Vec<u8> {
        let response = dispatch(frame, |method, params| {
            let mut status = self.status.lock().expect("debug status lock");
            if self.paused_for_reload.load(Ordering::Acquire) && method != "status" {
                return Err((-32005, "Trainer reload is preparing"));
            }
            if inspection::is_method(method) {
                status.rpc_calls = status.rpc_calls.saturating_add(1);
                drop(status);
                return self.inspection.call(method, params);
            }
            self.call(method, params, &mut status, bridge)
        });
        let Some(response) = response else {
            return Vec::new();
        };
        let mut encoded = serde_json::to_vec(&response).unwrap_or_default();
        if encoded.len() >= MAX_REPLY {
            encoded = serde_json::to_vec(&rpc_error(
                response["id"].clone(),
                -32004,
                "Response too large",
            ))
            .expect("static RPC response");
        }
        encoded
    }

    fn call(
        &self,
        method: &str,
        params: &Value,
        status: &mut Status,
        bridge: &mut Bridge<'_>,
    ) -> RpcResult {
        status.rpc_calls = status.rpc_calls.saturating_add(1);
        match method {
            "status" => Ok(json!({
                "pid": std::process::id(), "version": env!("CARGO_PKG_VERSION"),
                "build": env!("RUSTIC_TRAINER_BUILD_DATE"), "bridge_ready": status.ready,
                "phase": match self.phase.load(Ordering::Relaxed) {
                    value if value == Phase::Ready as u8 => "ready",
                    value if value == Phase::Waiting as u8 => "waiting",
                    value if value == Phase::Incompatible as u8 => "incompatible",
                    _ => "starting",
                },
                "log_level": self.level(), "active_job": bridge.active.as_ref().map(|job| &job.id),
                "checkpoint_trace": status.ready && bridge.supports_trace(),
                "ui_inspection": true,
                "crash_report_path": crash::report_path(),
                "jobs_dir": bridge.jobs_dir(),
                "reload": {
                    "generation": crate::core::reload_status().0,
                    "state": crate::core::reload_status().1,
                    "previous_unloaded": crate::core::reload_status().2,
                    "staging_path": crate::core::reload_staging_path(),
                },
            })),
            "trainer.reload" => {
                if crate::core::request_reload() {
                    Ok(json!({"requested": true}))
                } else {
                    Err((
                        -32005,
                        "Trainer reload is already in progress or unavailable",
                    ))
                }
            }
            "logs.tail" => {
                let limit = params
                    .get("limit")
                    .map(|value| {
                        value
                            .as_u64()
                            .filter(|n| (1..=MAX_LOGS as u64).contains(n))
                            .ok_or((-32602, "limit must be in 1..=512"))
                    })
                    .transpose()?
                    .unwrap_or(32) as usize;
                let since_seq = params
                    .get("since_seq")
                    .map(|value| {
                        value
                            .as_u64()
                            .ok_or((-32602, "since_seq must be a nonnegative integer"))
                    })
                    .transpose()?
                    .unwrap_or(0);
                let logs = self.logs.lock().expect("debug logs lock");
                let after = logs.iter().filter(|entry| entry.seq > since_seq);
                let result: Vec<&Log> = if params.get("since_seq").is_some() {
                    after.take(limit).collect()
                } else {
                    after.skip(logs.len().saturating_sub(limit)).collect()
                };
                Ok(json!(result))
            }
            "crash.latest" => match crash::latest_report() {
                Ok(Some(report)) => serde_json::to_value(report)
                    .map_err(|_| (-32010, "Failed to serialize crash report")),
                Ok(None) => Ok(Value::Null),
                Err(_) => Err((-32010, "Failed to read crash report")),
            },
            "mem.read" => memory::rpc_read(params),
            "mem.aob_scan" => memory::rpc_aob_scan(params),
            "game.snapshot" => crate::core::game_snapshot(status.ready)
                .ok_or((-32007, "Game snapshot is unavailable")),
            "perf.stats" => {
                let reset = params
                    .get("reset")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(json!({ "entries": perf::snapshot(reset) }))
            }
            "lua.eval" => {
                let source = params["source"]
                    .as_str()
                    .ok_or((-32602, "source must contain 1–65536 UTF-8 bytes"))?;
                let (name, description) = script_metadata(params)?;
                let trace = bridge.trace_requested(params)?;
                let id = status.queue_lua(Some(&bridge.session), source, trace)?;
                status.set_job_metadata(&id, name, description);
                self.log(Level::Debug, &format!("Queued Lua job {id}"));
                Ok(bridge.with_trace_path(json!({"job_id": id, "state": "queued"}), &id, trace))
            }
            "lua.result" => {
                let id = params["job_id"]
                    .as_str()
                    .ok_or((-32602, "job_id is required"))?;
                status
                    .jobs
                    .iter()
                    .find(|job| job.id == id)
                    .map(|job| bridge.with_trace_path(job.report(), &job.id, job.trace))
                    .or_else(|| bridge.load_persisted_report(id))
                    .ok_or((-32003, "Unknown Lua job"))
            }
            "lua.history" => {
                let limit = params
                    .get("limit")
                    .map(|value| {
                        value
                            .as_u64()
                            .filter(|n| (1..=MAX_HISTORY as u64).contains(n))
                            .ok_or((-32602, "limit must be in 1..=32"))
                    })
                    .transpose()?
                    .unwrap_or(16) as usize;
                let items: Vec<Value> = status
                    .jobs
                    .iter()
                    .rev()
                    .take(limit)
                    .map(|job| {
                        json!({
                            "job_id": job.id,
                            "sequence": job.sequence,
                            "state": job.state,
                            "queued_at": job.queued_at.format(),
                            "elapsed_ms": job.detail["elapsed_ms"],
                            "source_preview": job.source_preview,
                            "source_bytes": job.source_bytes,
                            "name": job.name,
                            "description": job.description,
                        })
                    })
                    .collect();
                Ok(json!(items))
            }
            "lua.rerun" => {
                let target = if let Some(id) = params.get("job_id").and_then(Value::as_str) {
                    status.jobs.iter().find(|job| job.id == id)
                } else if let Some(seq) = params.get("sequence").and_then(Value::as_u64) {
                    status.jobs.iter().rev().find(|job| job.sequence == seq)
                } else {
                    status.jobs.back()
                };
                let (source_job_id, source, name, description) = target
                    .map(|job| {
                        (
                            job.id.clone(),
                            job.source_saved.clone(),
                            job.name.clone(),
                            job.description.clone(),
                        )
                    })
                    .ok_or((-32003, "No matching Lua job to re-run"))?;
                let trace = bridge.trace_requested(params)?;
                let id = status.queue_lua(Some(&bridge.session), &source, trace)?;
                status.set_job_metadata(&id, name, description);
                self.log(
                    Level::Debug,
                    &format!("Re-queued Lua job {id} from {source_job_id}"),
                );
                Ok(bridge.with_trace_path(
                    json!({
                        "job_id": id,
                        "state": "queued",
                        "source_job_id": source_job_id,
                    }),
                    &id,
                    trace,
                ))
            }
            "lua.saved.list" => self.library_call("list", json!({})),
            "lua.saved.get" => self.library_call("get", params.clone()),
            "lua.saved.update" => self.library_call("update", params.clone()),
            "lua.saved.delete" => self.library_call("delete", params.clone()),
            "lua.saved.save" => {
                let mut request = params.clone();
                if params.get("job_id").is_some() && params.get("source").is_some() {
                    return Err((-32602, "Provide either job_id or source, not both"));
                }
                if params.get("job_id").is_some_and(|value| !value.is_string()) {
                    return Err((-32602, "job_id must be a string"));
                }
                if let Some(job_id) = params.get("job_id").and_then(Value::as_str) {
                    let job = status
                        .jobs
                        .iter()
                        .find(|job| job.id == job_id)
                        .ok_or((-32003, "Unknown Lua job"))?;
                    request["source"] = json!(job.source_saved);
                    if request.get("name").is_none() {
                        request["name"] = json!(job.name.as_deref().unwrap_or("Untitled script"));
                    }
                    if request.get("description").is_none() {
                        request["description"] = json!(job.description.as_deref().unwrap_or(""));
                    }
                }
                self.library_call("save", request)
            }
            "lua.saved.run" => {
                let saved = self.library_call("get", params.clone())?;
                let source = saved["source"]
                    .as_str()
                    .ok_or((-32010, "Invalid saved script"))?;
                let trace = bridge.trace_requested(params)?;
                let id = status.queue_lua(Some(&bridge.session), source, trace)?;
                status.set_job_metadata(
                    &id,
                    saved["entry"]["name"].as_str().map(str::to_owned),
                    saved["entry"]["description"].as_str().map(str::to_owned),
                );
                Ok(bridge.with_trace_path(json!({"job_id": id, "state": "queued"}), &id, trace))
            }
            "screenshot.capture" => {
                let custom_path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(PathBuf::from);
                let include_ui = params
                    .get("include_ui")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                match crate::screenshot::capture_and_wait(
                    custom_path,
                    include_ui,
                    Duration::from_secs(2),
                ) {
                    Ok(info) => Ok(json!({
                        "path": info.path.to_string_lossy(),
                        "width": info.width,
                        "height": info.height,
                        "bytes": info.bytes,
                        "include_ui": include_ui,
                    })),
                    Err(err) => {
                        self.log(Level::Error, &format!("Screenshot failed: {err}"));
                        Err((-32000, "Screenshot capture failed"))
                    }
                }
            }
            _ => Err((-32601, "Method not found")),
        }
    }
}

pub(crate) fn forward_info(message: &str, forward: impl FnOnce()) {
    if service().is_none_or(|debug| debug.log(Level::Info, message)) {
        forward();
    }
}

pub(crate) fn sample_phase(phase: Phase) {
    if let Some(debug) = service() {
        debug.phase.store(phase as u8, Ordering::Relaxed);
    }
}

pub(crate) fn draw(ui: &mut egui::Ui, display: &mut crate::config::DisplaySettings) -> bool {
    let Some(debug) = service() else {
        return false;
    };
    let mut settings_changed = false;
    egui::ScrollArea::vertical().show(ui, |ui| {
        let (generation, state, unloaded) = crate::core::reload_status();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reload Trainer").clicked() {
                crate::core::request_reload();
            }
            ui.small(format!("Generation {generation} · {state}"));
            if unloaded {
                ui.small("Previous DLL unloaded");
            }
        });
        let prev_level = debug.level();
        let mut level = prev_level;
        ui.horizontal(|ui| {
            ui.label("Trainer log level");
            egui::ComboBox::from_id_salt("trainer_log_level")
                .selected_text(level.label())
                .show_ui(ui, |ui| {
                    for value in Level::ALL {
                        ui.selectable_value(&mut level, value, value.label());
                    }
                });
        });
        if level != prev_level {
            debug.level.store(level as u8, Ordering::Relaxed);
            display.debug_log_level = level as u8;
            settings_changed = true;
        }

        let mut enabled = debug.enabled.load(Ordering::Acquire);
        if ui.checkbox(&mut enabled, "Enable local JSON-RPC").changed() {
            debug.set_enabled(enabled);
            display.debug_rpc_enabled = enabled;
            settings_changed = true;
        }
        ui.label("Allows clients in this Windows logon to run REFramework Lua and operate the visible Trainer UI.");

        if let Ok(mut status) = debug.panel.lock() {
            status.refresh(&debug, enabled);
            let (description, desc_color) = match (enabled, status.listening, status.ready) {
                (false, _, _) => ("Disabled", egui::Color32::from_gray(160)),
                (true, false, _) => ("Starting", egui::Color32::from_rgb(100, 195, 255)),
                (true, true, false) => (
                    "Waiting for REFramework Lua bridge",
                    egui::Color32::from_rgb(240, 200, 90),
                ),
                (true, true, true) => ("Ready", egui::Color32::from_rgb(110, 220, 130)),
            };
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(desc_color, description);
                if status.rpc_calls > 0 {
                    ui.colored_label(
                        egui::Color32::from_gray(145),
                        format!("| RPC: {} calls", status.rpc_calls),
                    );
                }
            });
            if let Some(error) = &status.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            }
            if status.listening {
                ui.monospace(pipe::NAME);
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Copy pipe address").clicked() {
                        ui.ctx().copy_text(pipe::NAME.into());
                    }
                    crate::ui::clipboard::show_feedback(ui);
                });
            }
            ui.separator();
            draw_saved_scripts(ui, &mut status, &debug);
            if !status.jobs.is_empty() {
                ui.separator();
                draw_recent_requests(ui, &mut status);
            }
        }
    });
    settings_changed
}

fn draw_saved_scripts(ui: &mut egui::Ui, status: &mut Panel, debug: &Service) {
    ui.strong("Saved Lua scripts");
    let search = ui.add(
        egui::TextEdit::singleline(&mut status.library_search)
            .hint_text("Search name or description"),
    );
    ui.ctx().accesskit_node_builder(search.id, |node| {
        node.set_label("Search saved Lua scripts");
    });
    if let Some(message) = &status.library_feedback {
        ui.label(message);
    }
    if let Some(message) = &status.ui_console_feedback {
        ui.colored_label(egui::Color32::LIGHT_RED, message);
    }

    if let Some(mut draft) = status.library_draft.take() {
        let mut close = false;
        ui.group(|ui| {
            ui.strong(if draft.id.is_some() {
                "Edit script details"
            } else {
                "Save script"
            });
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut draft.name);
            });
            ui.horizontal(|ui| {
                ui.label("Description");
                ui.text_edit_singleline(&mut draft.description);
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        status.library_pending.is_none() && !draft.name.trim().is_empty(),
                        egui::Button::new("Save"),
                    )
                    .clicked()
                {
                    let mut params = json!({"name": draft.name, "description": draft.description});
                    let method = if let Some(id) = &draft.id {
                        params["id"] = json!(id);
                        "update"
                    } else {
                        params["source"] = json!(draft.source);
                        "save"
                    };
                    status.library_submit(
                        debug,
                        LibraryAction::Mutation { clear_draft: true },
                        method,
                        params,
                    );
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
        if !close {
            status.library_draft = Some(draft);
        }
    }

    let search = status.library_search.to_lowercase();
    let entries: Vec<_> = status
        .library_entries
        .iter()
        .filter(|entry| {
            entry.name.to_lowercase().contains(&search)
                || entry.description.to_lowercase().contains(&search)
        })
        .cloned()
        .collect();
    if entries.is_empty() {
        ui.label("No matching saved scripts.");
    }
    for entry in entries {
        let row = egui::Id::unique(("saved_lua", entry.id.as_str()));
        ui.scope_builder(egui::UiBuilder::new().scope_id(row), |ui| {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&entry.name);
                    if ui
                        .add_enabled(
                            status.ready
                                && status.command.is_none()
                                && status.library_pending.is_none(),
                            egui::Button::new("Run").small(),
                        )
                        .clicked()
                    {
                        status.library_submit(
                            debug,
                            LibraryAction::Run {
                                session: status.session.clone(),
                                generation: status.lua_generation,
                            },
                            "get",
                            json!({"id": entry.id}),
                        );
                    }
                    if ui
                        .add_enabled(
                            status.library_pending.is_none(),
                            egui::Button::new("View source").small(),
                        )
                        .clicked()
                    {
                        status.library_submit(
                            debug,
                            LibraryAction::View,
                            "get",
                            json!({"id": entry.id}),
                        );
                    }
                    if ui.button("Edit details").clicked() {
                        status.library_draft = Some(SavedDraft {
                            id: Some(entry.id.clone()),
                            name: entry.name.clone(),
                            description: entry.description.clone(),
                            source: None,
                        });
                    }
                    if ui
                        .add_enabled(
                            status.library_pending.is_none(),
                            egui::Button::new("Delete").small(),
                        )
                        .on_hover_text("Move to the script library recovery directory")
                        .clicked()
                    {
                        status.library_submit(
                            debug,
                            LibraryAction::Mutation { clear_draft: false },
                            "delete",
                            json!({"id": entry.id}),
                        );
                    }
                });
                if !entry.description.is_empty() {
                    ui.label(&entry.description);
                }
            })
        });
    }
    if let Some((entry, source)) = &status.library_preview {
        let mut close = false;
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.strong(&entry.name);
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("saved_lua_preview")
                .max_height(160.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(source).monospace())
                            .wrap()
                            .selectable(true),
                    );
                });
        });
        if close {
            status.library_preview = None;
        }
    }
    if status.library_pending.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

fn draw_recent_requests(ui: &mut egui::Ui, status: &mut Panel) {
    let total = status.jobs.len();
    let failed_count = status
        .jobs
        .iter()
        .filter(|job| {
            matches!(
                job.state,
                JobState::Failed | JobState::Canceled | JobState::Interrupted
            )
        })
        .count();
    let active_count = status
        .jobs
        .iter()
        .filter(|job| !job.state.terminal())
        .count();
    let has_terminal = total > active_count;

    let muted = egui::Color32::from_gray(150);
    let mut clear_clicked = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("Recent Lua requests ({total})"));
        if failed_count > 0 {
            ui.colored_label(
                egui::Color32::from_rgb(255, 115, 115),
                format!("{failed_count} failed"),
            );
        }
        if active_count > 0 {
            ui.colored_label(
                egui::Color32::from_rgb(100, 195, 255),
                format!("{active_count} active"),
            );
        }
        if let Some(session) = &status.session {
            let short_session = truncate_chars(session, 8);
            ui.colored_label(muted, format!("Session: {short_session}"))
                .on_hover_text(format!("Full session ID: {session}"));
        }
        ui.separator();
        if ui
            .add(egui::Button::selectable(!status.ui_failed_only, "All"))
            .clicked()
        {
            status.ui_failed_only = false;
        }
        if ui
            .add(egui::Button::selectable(status.ui_failed_only, "Failed"))
            .clicked()
        {
            status.ui_failed_only = true;
        }
        if ui
            .add_enabled(
                has_terminal && status.command.is_none(),
                egui::Button::new("Clear").small(),
            )
            .on_hover_text("Remove finished requests from history")
            .clicked()
        {
            clear_clicked = true;
        }
    });

    if clear_clicked {
        status.command = Some(PanelCommand::Clear);
    }

    let mut toggle_select: Option<String> = None;
    let mut rerun_source: Option<(String, Option<String>, Option<String>)> = None;
    let selected_id = status.ui_selected_job.as_deref();
    let bridge_ready = status.ready && status.command.is_none();
    let filtered_any = status
        .jobs
        .iter()
        .any(|job| !status.ui_failed_only || job.is_issue());

    if !filtered_any {
        ui.colored_label(muted, "No failed requests in history.");
        return;
    }

    let jobs: Vec<_> = status
        .jobs
        .iter()
        .rev()
        .filter(|job| !status.ui_failed_only || job.is_issue())
        .collect();
    let row_height = ui
        .spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&egui::TextStyle::Body))
        + 4.0;
    egui_extras::TableBuilder::new(ui)
        .id_salt("debug_recent_requests_table")
        .striped(true)
        .resizable(true)
        .max_scroll_height(240.0)
        .column(egui_extras::Column::initial(45.0).at_least(32.0))
        .column(egui_extras::Column::initial(70.0).at_least(45.0))
        .column(egui_extras::Column::initial(70.0).at_least(45.0))
        .column(egui_extras::Column::initial(65.0).at_least(45.0))
        .column(egui_extras::Column::initial(145.0).at_least(60.0))
        .column(egui_extras::Column::initial(155.0).at_least(60.0))
        .column(egui_extras::Column::initial(60.0).at_least(50.0))
        .header(row_height, |mut header| {
            for heading in [
                "#",
                "Time",
                "Status",
                "Duration",
                "Lua Script",
                "Result / Error",
                "",
            ] {
                header.col(|ui| {
                    ui.label(egui::RichText::new(heading).strong().color(muted));
                });
            }
        })
        .body(|body| {
            body.rows(row_height, jobs.len(), |mut row| {
                let job = jobs[row.index()];
                let is_selected = selected_id == Some(job.id.as_str());
                let mut row_clicked = false;

                history_cell(&mut row, &job.id, |ui| {
                    let seq_resp = ui
                        .add(egui::Button::selectable(
                            is_selected,
                            egui::RichText::new(format!("#{}", job.sequence)).monospace(),
                        ))
                        .on_hover_text(format!("Job ID: {}\nClick to inspect", job.id));
                    row_clicked |= seq_resp.clicked();
                });

                history_cell(&mut row, &job.id, |ui| {
                    let time_resp = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new(job.queued_at.format()).monospace(),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(job.time_tooltip());
                    row_clicked |= time_resp.clicked();
                });

                history_cell(&mut row, &job.id, |ui| {
                    let status_resp = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new(job.state.short_label())
                                    .color(job.state.color())
                                    .strong(),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(job.state.label());
                    row_clicked |= status_resp.clicked();
                });

                history_cell(&mut row, &job.id, |ui| {
                    let duration_text = job.duration_text();
                    let dur_resp = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(&duration_text).monospace())
                                    .sense(egui::Sense::click()),
                            )
                        })
                        .inner;
                    row_clicked |= dur_resp.clicked();
                });

                history_cell(&mut row, &job.id, |ui| {
                    let script_resp = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new(
                                    job.name
                                        .as_deref()
                                        .filter(|name| !name.is_empty())
                                        .unwrap_or(&job.source_preview),
                                )
                                .monospace(),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(format!(
                            "Size: {} — click row to inspect full Lua source",
                            format_bytes(job.source_bytes)
                        ));
                    row_clicked |= script_resp.clicked();
                });

                history_cell(&mut row, &job.id, |ui| {
                    let (outcome_text, outcome_color) = summarize_job_outcome(job);
                    let out_resp = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new(&outcome_text)
                                    .monospace()
                                    .color(outcome_color),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click row to inspect full output / error");
                    row_clicked |= out_resp.clicked();
                });

                history_cell(&mut row, &job.id, |ui| {
                    if ui
                        .add_enabled(
                            bridge_ready && !job.source_saved.trim().is_empty(),
                            egui::Button::new("Re-run").small(),
                        )
                        .on_hover_text("Re-run this Lua script immediately")
                        .clicked()
                    {
                        rerun_source = Some((
                            job.source_saved.clone(),
                            job.name.clone(),
                            job.description.clone(),
                        ));
                    }
                });

                if row_clicked {
                    toggle_select = Some(job.id.clone());
                }
            });
        });

    if let Some(clicked_id) = toggle_select {
        if status.ui_selected_job.as_deref() == Some(clicked_id.as_str()) {
            status.ui_selected_job = None;
        } else {
            status.ui_selected_job = Some(clicked_id);
        }
    }

    if let Some(selected_id) = status.ui_selected_job.clone() {
        if let Some(job) = status.jobs.iter().find(|job| job.id == selected_id) {
            ui.add_space(4.0);
            let scope = egui::Id::unique(("lua_inspector", job.id.as_str()));
            let action = ui
                .scope_builder(egui::UiBuilder::new().scope_id(scope), |ui| {
                    draw_job_inspector(ui, job, bridge_ready)
                })
                .inner;
            if action.close {
                status.ui_selected_job = None;
            }
            if action.rerun {
                rerun_source = Some((
                    job.source_saved.clone(),
                    job.name.clone(),
                    job.description.clone(),
                ));
            }
            if action.save {
                status.library_draft = Some(SavedDraft {
                    id: None,
                    name: job.name.clone().unwrap_or_default(),
                    description: job.description.clone().unwrap_or_default(),
                    source: Some(job.source_saved.clone()),
                });
            }
        } else {
            status.ui_selected_job = None;
        }
    }

    if let Some((source, name, description)) = rerun_source {
        status.command = Some(PanelCommand::RunNamed(source, name, description));
    }
}

fn history_cell(
    row: &mut egui_extras::TableRow<'_, '_>,
    job_id: &str,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let scope = egui::Id::unique(("lua_history_cell", job_id, row.col_index()));
    row.col(|ui| {
        ui.scope_builder(egui::UiBuilder::new().scope_id(scope), contents);
    });
}

#[derive(Default)]
struct InspectorAction {
    close: bool,
    rerun: bool,
    save: bool,
}

fn draw_job_inspector(ui: &mut egui::Ui, job: &Job, bridge_ready: bool) -> InspectorAction {
    let mut action = InspectorAction::default();
    let muted = egui::Color32::from_gray(150);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Job #{}", job.sequence));
            if let Some(name) = &job.name {
                ui.strong(name);
            }
            ui.colored_label(job.state.color(), job.state.label());
            ui.monospace(&job.id);
            if ui
                .add_enabled(
                    bridge_ready && !job.source_saved.trim().is_empty(),
                    egui::Button::new("Re-run").small(),
                )
                .clicked()
            {
                action.rerun = true;
            }
            if ui
                .add_enabled(
                    !job.source_saved.trim().is_empty(),
                    egui::Button::new("Save script").small(),
                )
                .on_hover_text("Save this execution's complete source to the script library")
                .clicked()
            {
                action.save = true;
            }
            if ui.small_button("Copy ID").clicked() {
                ui.ctx().copy_text(job.id.clone());
            }
            if ui.small_button("Close").clicked() {
                action.close = true;
            }
        });

        let finished_part = job
            .finished_at
            .map_or_else(|| "—".into(), LocalClockTime::format);
        ui.colored_label(
            muted,
            format!(
                "Queued: {} ({})  |  Finished: {}  |  Duration: {}  |  Size: {}",
                job.queued_at.format(),
                format_relative_age(job.queued_instant.elapsed()),
                finished_part,
                job.duration_text(),
                format_bytes(job.source_bytes),
            ),
        );

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Lua source");
            if job.source_truncated {
                ui.colored_label(muted, "(truncated to 4 KB)");
            }
            if ui.small_button("Copy source").clicked() {
                ui.ctx().copy_text(job.source_saved.clone());
            }
        });
        egui::ScrollArea::vertical()
            .id_salt(("debug_inspector_source", &job.id))
            .auto_shrink([false, true])
            .max_height(110.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(&job.source_saved).monospace())
                        .wrap()
                        .selectable(true),
                );
            });

        let result_body = format_job_detail_full(job);
        if !result_body.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.strong(if job.is_issue() {
                    "Error / Detail"
                } else {
                    "Output"
                });
                if ui.small_button("Copy output").clicked() {
                    ui.ctx().copy_text(result_body.clone());
                }
            });
            let text_color = if job.is_issue() {
                egui::Color32::from_rgb(255, 135, 135)
            } else {
                ui.visuals().text_color()
            };
            egui::ScrollArea::vertical()
                .id_salt(("debug_inspector_output", &job.id))
                .auto_shrink([false, true])
                .max_height(110.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&result_body)
                                .monospace()
                                .color(text_color),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
        }
    });
    action
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LocalClockTime {
    hour: u16,
    minute: u16,
    second: u16,
}

impl LocalClockTime {
    fn now() -> Self {
        let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        Self {
            hour: st.wHour,
            minute: st.wMinute,
            second: st.wSecond,
        }
    }

    fn format(self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn make_source_preview(source: &str) -> String {
    let first_line = source
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let collapsed = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    let has_more_lines = source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .count()
        > 1;
    let preview = truncate_chars(&collapsed, 52);
    if has_more_lines && !preview.ends_with('…') {
        format!("{preview} …")
    } else {
        preview
    }
}

fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}

fn format_relative_age(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m {}s ago", secs / 60, secs % 60)
    } else {
        format!("{}h {}m ago", secs / 3600, (secs % 3600) / 60)
    }
}

fn extract_error_text(detail: &Value) -> Option<String> {
    let error = &detail["error"];
    if let Some(text) = error.as_str().filter(|s| !s.is_empty()) {
        return Some(text.into());
    }
    if error.is_object() {
        let kind = error["kind"].as_str().filter(|s| !s.is_empty());
        let msg = error["message"].as_str().filter(|s| !s.is_empty());
        return match (kind, msg) {
            (Some(k), Some(m)) => Some(format!("[{k}] {m}")),
            (None, Some(m)) => Some(m.into()),
            (Some(k), None) => Some(format!("[{k}]")),
            (None, None) => serde_json::to_string(error).ok(),
        };
    }
    if !error.is_null() {
        return serde_json::to_string(error).ok();
    }
    detail["message"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(Into::into)
}

fn strip_chunk_prefix(text: &str) -> &str {
    // Strip `[string "trainer:<id>"]:` so the line number and message fit in the table cell.
    if let Some(rest) = text.strip_prefix("[string \"trainer:")
        && let Some(end) = rest.find("\"]:")
    {
        return &rest[end + 3..];
    }
    text
}

fn summarize_job_outcome(job: &Job) -> (String, egui::Color32) {
    let muted = egui::Color32::from_gray(150);
    match job.state {
        JobState::Queued => ("waiting for Lua bridge…".into(), muted),
        JobState::Running => ("executing…".into(), egui::Color32::from_rgb(100, 195, 255)),
        JobState::Failed => {
            let raw = extract_error_text(&job.detail).unwrap_or_else(|| "Lua error".into());
            let compact = if let Some(after_kind) = raw
                .strip_prefix('[')
                .and_then(|s| s.split_once("] "))
                .map(|(_, msg)| msg)
            {
                strip_chunk_prefix(after_kind)
            } else {
                strip_chunk_prefix(&raw)
            };
            let single = compact.split_whitespace().collect::<Vec<_>>().join(" ");
            (
                truncate_chars(&single, 48),
                egui::Color32::from_rgb(255, 130, 130),
            )
        }
        JobState::Canceled | JobState::Interrupted => {
            let msg = job.detail["message"].as_str().unwrap_or(job.state.label());
            let single = msg.split_whitespace().collect::<Vec<_>>().join(" ");
            (truncate_chars(&single, 48), job.state.color())
        }
        JobState::Succeeded => {
            let value = &job.detail["value"];
            if !value.is_null() {
                let compact = serde_json::to_string(value).unwrap_or_default();
                (truncate_chars(&compact, 48), egui::Color32::from_gray(220))
            } else if let Some(stdout) = job.detail["stdout"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let single = stdout.split_whitespace().collect::<Vec<_>>().join(" ");
                (
                    format!("stdout: {}", truncate_chars(&single, 40)),
                    egui::Color32::from_gray(210),
                )
            } else {
                ("(nil)".into(), muted)
            }
        }
    }
}

fn format_job_detail_full(job: &Job) -> String {
    let mut parts = Vec::new();
    if let Some(error) = extract_error_text(&job.detail) {
        parts.push(format!("error:\n{error}"));
    } else if let Some(message) = job.detail["message"]
        .as_str()
        .filter(|text| !text.is_empty())
    {
        parts.push(format!("message:\n{message}"));
    }
    let value = &job.detail["value"];
    if !value.is_null()
        && let Ok(pretty) = serde_json::to_string_pretty(value)
    {
        parts.push(format!("value:\n{pretty}"));
    }
    if let Some(stdout) = job.detail["stdout"]
        .as_str()
        .filter(|text| !text.is_empty())
    {
        parts.push(format!("stdout:\n{stdout}"));
    }
    parts.join("\n\n")
}

enum PanelCommand {
    Clear,
    RunNamed(String, Option<String>, Option<String>),
}

struct SavedDraft {
    id: Option<String>,
    name: String,
    description: String,
    source: Option<String>,
}

enum LibraryAction {
    List,
    View,
    Run {
        session: Option<String>,
        generation: u64,
    },
    Mutation {
        clear_draft: bool,
    },
}

#[derive(Default)]
struct Panel {
    listening: bool,
    ready: bool,
    session: Option<String>,
    lua_generation: u64,
    rpc_calls: u64,
    error: Option<String>,
    jobs: VecDeque<Arc<Job>>,
    command: Option<PanelCommand>,
    ui_failed_only: bool,
    ui_selected_job: Option<String>,
    ui_console_feedback: Option<String>,
    library_entries: Vec<saved::Entry>,
    library_pending: Option<(
        LibraryAction,
        std::sync::mpsc::Receiver<Result<Value, String>>,
    )>,
    library_last_refresh: Option<Instant>,
    library_feedback: Option<String>,
    library_search: String,
    library_preview: Option<(saved::Entry, String)>,
    library_draft: Option<SavedDraft>,
}

impl Panel {
    fn library_submit(
        &mut self,
        debug: &Service,
        action: LibraryAction,
        method: &str,
        params: Value,
    ) {
        if self.library_pending.is_some() {
            return;
        }
        let library = match debug.library.get() {
            Some(Ok(library)) => Ok(library),
            Some(Err(error)) => Err(error.clone()),
            None => Err("Script library unavailable".to_owned()),
        };
        match library.and_then(|library| library.request(method, params)) {
            Ok(receiver) => self.library_pending = Some((action, receiver)),
            Err(error) => self.library_feedback = Some(error),
        }
    }

    fn library_refresh(&mut self, debug: &Service) {
        let done =
            self.library_pending
                .as_ref()
                .and_then(|(_, receiver)| match receiver.try_recv() {
                    Ok(result) => Some(result),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err("Script library worker stopped".into()))
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                });
        if let Some(result) = done {
            let (action, _) = self
                .library_pending
                .take()
                .expect("pending library request");
            match result {
                Err(error) => self.library_feedback = Some(error),
                Ok(value) => match action {
                    LibraryAction::List => {
                        if let Ok(entries) =
                            serde_json::from_value::<Vec<saved::Entry>>(value["items"].clone())
                        {
                            self.library_entries = entries;
                        }
                        if let Some(errors) =
                            value["errors"].as_array().filter(|items| !items.is_empty())
                        {
                            self.library_feedback = Some(format!(
                                "Some saved scripts could not be read: {}",
                                errors
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join("; ")
                            ));
                        }
                        self.library_last_refresh = Some(Instant::now());
                    }
                    LibraryAction::View | LibraryAction::Run { .. } => {
                        if let (Ok(entry), Some(source)) = (
                            serde_json::from_value::<saved::Entry>(value["entry"].clone()),
                            value["source"].as_str(),
                        ) {
                            if let LibraryAction::Run {
                                session,
                                generation,
                            } = action
                            {
                                if self.session == session
                                    && self.lua_generation == generation
                                    && self.command.is_none()
                                    && self.ready
                                {
                                    self.command = Some(PanelCommand::RunNamed(
                                        source.to_owned(),
                                        Some(entry.name),
                                        Some(entry.description),
                                    ));
                                } else {
                                    self.library_feedback = Some("Debug session changed or another command is pending; script was not run".into());
                                }
                            } else {
                                self.library_preview = Some((entry, source.to_owned()));
                            }
                        } else {
                            self.library_feedback = Some("Invalid saved script response".into());
                        }
                    }
                    LibraryAction::Mutation { clear_draft } => {
                        if clear_draft {
                            self.library_draft = None;
                        }
                        self.library_feedback = Some("Saved script library updated".into());
                        self.library_last_refresh = None;
                    }
                },
            }
        }
        if self.library_pending.is_none()
            && self
                .library_last_refresh
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(2))
        {
            self.library_last_refresh = Some(Instant::now());
            self.library_submit(debug, LibraryAction::List, "list", json!({}));
        }
    }

    fn refresh(&mut self, debug: &Service, enabled: bool) {
        self.library_refresh(debug);
        // Keep drawing the previous snapshot while the worker services the pipe or bridge files.
        if let Ok(mut status) = debug.status.try_lock() {
            let mut queued = None;
            match self.command.take() {
                Some(PanelCommand::Clear) => status.jobs.retain(|job| !job.state.terminal()),
                Some(PanelCommand::RunNamed(source, name, description))
                    if enabled
                        && self.session == status.session
                        && self.lua_generation == status.lua_generation =>
                {
                    match status.queue_lua(None, &source, false) {
                        Ok(id) => {
                            status.set_job_metadata(&id, name, description);
                            queued = Some(id.clone());
                            self.ui_selected_job = Some(id);
                            self.ui_console_feedback = None;
                        }
                        Err((_, message)) => self.ui_console_feedback = Some(message.into()),
                    }
                }
                Some(PanelCommand::RunNamed(..)) => {
                    self.ui_console_feedback = Some("Debug session changed".into());
                }
                None => {}
            }
            self.listening = status.listening;
            self.ready = status.ready;
            self.rpc_calls = status.rpc_calls;
            self.session.clone_from(&status.session);
            self.lua_generation = status.lua_generation;
            self.error.clone_from(&status.error);
            self.jobs.clone_from(&status.jobs);
            drop(status);
            if let Some(id) = queued {
                debug.log(Level::Debug, &format!("Queued UI Lua job {id}"));
            }
        }
        if !enabled {
            self.listening = false;
            self.ready = false;
        }
    }
}

#[derive(Default)]
struct Status {
    listening: bool,
    ready: bool,
    session: Option<String>,
    lua_generation: u64,
    sequence: u64,
    rpc_calls: u64,
    error: Option<String>,
    jobs: VecDeque<Arc<Job>>,
}

impl Status {
    fn set_job_metadata(&mut self, id: &str, name: Option<String>, description: Option<String>) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
            let job = Arc::make_mut(job);
            job.name = name;
            job.description = description;
        }
    }
    fn queue_lua(
        &mut self,
        session_fallback: Option<&str>,
        source: &str,
        trace: bool,
    ) -> Result<String, (i32, &'static str)> {
        if source.trim().is_empty() || source.len() > MAX_SOURCE {
            return Err((-32602, "source must contain 1–65536 UTF-8 bytes"));
        }
        if !self.ready {
            return Err((-32001, "Lua bridge unavailable"));
        }
        if self.jobs.iter().filter(|job| !job.state.terminal()).count() >= MAX_PENDING {
            return Err((-32002, "Lua request queue is full"));
        }
        let session = self
            .session
            .as_deref()
            .or(session_fallback)
            .ok_or((-32001, "Debug session unavailable"))?
            .to_owned();
        self.sequence = self.sequence.saturating_add(1);
        let seq = self.sequence;
        let id = format!("{session}-{seq}");
        self.push(Job::new(id.clone(), seq, source, trace));
        Ok(id)
    }

    fn push(&mut self, job: Job) {
        if self.jobs.len() >= MAX_HISTORY
            && let Some(index) = self.jobs.iter().position(|job| job.state.terminal())
        {
            self.jobs.remove(index);
        }
        self.jobs.push_back(Arc::new(job));
    }

    fn cancel(&mut self, message: &str) -> Vec<Arc<Job>> {
        let mut changed = Vec::new();
        for job in &mut self.jobs {
            let terminal_state = match job.state {
                JobState::Queued => JobState::Canceled,
                JobState::Running => JobState::Interrupted,
                _ => continue,
            };
            Arc::make_mut(job).finish(terminal_state, json!({"message": message}));
            changed.push(Arc::clone(job));
        }
        changed
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum JobState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Canceled,
    Interrupted,
}

impl JobState {
    fn terminal(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Running => "Running",
            Self::Succeeded => "Succeeded",
            Self::Failed => "Failed",
            Self::Canceled => "Canceled",
            Self::Interrupted => "Interrupted",
        }
    }

    fn short_label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Running => "Running",
            Self::Succeeded => "OK",
            Self::Failed => "Failed",
            Self::Canceled => "Canceled",
            Self::Interrupted => "Interr.",
        }
    }

    fn color(self) -> egui::Color32 {
        match self {
            Self::Queued => egui::Color32::from_rgb(240, 200, 90),
            Self::Running => egui::Color32::from_rgb(100, 195, 255),
            Self::Succeeded => egui::Color32::from_rgb(110, 220, 130),
            Self::Failed => egui::Color32::from_rgb(255, 115, 115),
            Self::Canceled => egui::Color32::from_gray(160),
            Self::Interrupted => egui::Color32::from_rgb(235, 160, 95),
        }
    }
}

#[derive(Clone)]
struct Job {
    id: String,
    sequence: u64,
    state: JobState,
    source: Option<String>,
    source_preview: String,
    source_saved: String,
    source_bytes: usize,
    source_truncated: bool,
    name: Option<String>,
    description: Option<String>,
    trace: bool,
    queued_at: LocalClockTime,
    queued_instant: Instant,
    finished_at: Option<LocalClockTime>,
    detail: Value,
}

impl Job {
    fn new(id: String, sequence: u64, source: &str, trace: bool) -> Self {
        let save_end = source.floor_char_boundary(source.len().min(MAX_INSPECT_SOURCE));
        Self {
            id,
            sequence,
            state: JobState::Queued,
            source: Some(source.into()),
            source_preview: make_source_preview(source),
            source_saved: source[..save_end].into(),
            source_bytes: source.len(),
            source_truncated: save_end < source.len(),
            name: None,
            description: None,
            trace,
            queued_at: LocalClockTime::now(),
            queued_instant: Instant::now(),
            finished_at: None,
            detail: Value::Null,
        }
    }

    fn is_issue(&self) -> bool {
        matches!(
            self.state,
            JobState::Failed | JobState::Canceled | JobState::Interrupted
        )
    }

    fn duration_text(&self) -> String {
        if let Some(ms) = self.detail["elapsed_ms"].as_f64() {
            format!("{ms:.0} ms")
        } else if !self.state.terminal() {
            format!("{} ms", self.queued_instant.elapsed().as_millis())
        } else {
            "—".into()
        }
    }

    fn time_tooltip(&self) -> String {
        let mut tip = format!(
            "Queued: {} ({})",
            self.queued_at.format(),
            format_relative_age(self.queued_instant.elapsed())
        );
        if let Some(finished) = self.finished_at {
            tip.push_str(&format!("\nFinished: {}", finished.format()));
        }
        tip
    }

    fn finish(&mut self, state: JobState, detail: Value) {
        self.state = state;
        self.detail = detail;
        self.source = None;
        self.finished_at = Some(LocalClockTime::now());
    }

    fn report(&self) -> Value {
        json!({"job_id": self.id, "state": self.state, "detail": self.detail})
    }
}

struct Active {
    id: String,
    permitted: bool,
}

struct LuaHeartbeat {
    boot: String,
    sequence: u64,
    seen: Instant,
    checkpoint_trace: bool,
}

struct Bridge<'a> {
    directory: &'a Path,
    session: String,
    lua: Option<LuaHeartbeat>,
    active: Option<Active>,
    lease_refresh: Instant,
}

impl<'a> Bridge<'a> {
    fn start(directory: &'a Path) -> io::Result<Self> {
        let mut bridge = Self {
            directory,
            session: pipe::new_session_id()?,
            lua: None,
            active: None,
            lease_refresh: Instant::now(),
        };
        bridge.clear(&EXCHANGE_FILES);
        bridge.refresh_lease()?;
        Ok(bridge)
    }

    fn supports_trace(&self) -> bool {
        self.lua.as_ref().is_some_and(|lua| lua.checkpoint_trace)
    }

    fn trace_requested(&self, params: &Value) -> Result<bool, (i32, &'static str)> {
        let Some(requested) = params.get("trace") else {
            return Ok(false);
        };
        let requested = requested
            .as_bool()
            .ok_or((-32602, "trace must be a boolean"))?;
        if requested && !self.supports_trace() {
            return Err((-32001, "Lua bridge does not support checkpoint tracing"));
        }
        if requested && self.directory.to_str().is_none() {
            return Err((-32001, "Trace directory cannot be represented as UTF-8"));
        }
        Ok(requested)
    }

    fn with_trace_path(&self, mut response: Value, id: &str, trace: bool) -> Value {
        if trace {
            let path = self.directory.join(format!("trace-{id}.jsonl"));
            response["trace_path"] = json!(path.to_str());
        }
        response
    }

    fn jobs_dir(&self) -> PathBuf {
        self.directory.join("jobs")
    }

    fn is_safe_job_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }

    fn persist_job(&self, job: &Job) {
        if !Self::is_safe_job_id(&job.id) {
            return;
        }
        let dir = self.jobs_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let mut record = json!({
            "job_id": job.id,
            "sequence": job.sequence,
            "state": job.state,
            "queued_at": job.queued_at.format(),
            "finished_at": job.finished_at.map(|t| t.format()),
            "generation": crate::core::reload_status().0,
            "name": job.name,
            "description": job.description,
            "source": job.source_saved,
            "source_bytes": job.source_bytes,
            "source_truncated": job.source_truncated,
            "trace": job.trace,
            "detail": job.detail,
        });
        record = self.with_trace_path(record, &job.id, job.trace);
        let Ok(bytes) = serde_json::to_vec(&record) else {
            return;
        };
        let target = dir.join(format!("{}.json", job.id));
        let temp = dir.join(format!("{}.json.tmp", job.id));
        if let Ok(mut file) = fs::File::create(&temp)
            && file.write_all(&bytes).is_ok()
            && file.sync_all().is_ok()
        {
            drop(file);
            let _ = fs::rename(&temp, &target);
        } else {
            let _ = fs::remove_file(&temp);
        }
        Self::prune_persisted_jobs(&dir);
    }

    fn prune_persisted_jobs(dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, PathBuf)> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
            .filter_map(|p| {
                let modified = fs::metadata(&p).ok()?.modified().ok()?;
                Some((modified, p))
            })
            .collect();
        if files.len() <= MAX_HISTORY {
            return;
        }
        files.sort_by_key(|(modified, _)| *modified);
        let remove_count = files.len().saturating_sub(MAX_HISTORY);
        for (_, path) in files.into_iter().take(remove_count) {
            let _ = fs::remove_file(path);
        }
    }

    fn load_persisted_job(&self, id: &str) -> Option<Value> {
        if !Self::is_safe_job_id(id) {
            return None;
        }
        let path = self.jobs_dir().join(format!("{id}.json"));
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(MAX_JOB_RECORD as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > MAX_JOB_RECORD {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    fn load_persisted_report(&self, id: &str) -> Option<Value> {
        let record = self.load_persisted_job(id)?;
        let mut report = json!({
            "job_id": record["job_id"],
            "state": record["state"],
            "detail": record["detail"],
        });
        if let Some(trace_path) = record.get("trace_path").filter(|v| !v.is_null()) {
            report["trace_path"] = trace_path.clone();
        }
        Some(report)
    }

    fn refresh_lease(&mut self) -> io::Result<()> {
        let expires = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            + 5;
        self.write(
            CONTROL,
            &json!({"session": self.session, "expires": expires}),
        )?;
        self.lease_refresh = Instant::now();
        Ok(())
    }

    fn stop(&mut self, status: &mut Status, service: &Service) {
        self.clear(&[CONTROL, PERMIT]);
        self.collect(status, service);
        for job in
            status.cancel("Debug session closed; any permitted execution has an unknown outcome")
        {
            self.persist_job(&job);
        }
        status.ready = false;
        status.listening = false;
        status.session = None;
        self.clear(&EXCHANGE_FILES);
    }

    fn pump(&mut self, status: &mut Status, service: &Service) -> io::Result<()> {
        if !service.paused_for_reload.load(Ordering::Acquire)
            && let Some(req) = self.read("screenshot-req.json")
        {
            let _ = fs::remove_file(self.directory.join("screenshot-req.json"));
            let id = req.get("id").cloned().unwrap_or(Value::Null);
            let custom_path = req
                .get("path")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            let include_ui = req
                .get("include_ui")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let payload = match crate::screenshot::capture_and_wait(
                custom_path,
                include_ui,
                Duration::from_secs(2),
            ) {
                Ok(info) => json!({
                    "id": id,
                    "ok": true,
                    "path": info.path.to_string_lossy(),
                    "width": info.width,
                    "height": info.height,
                    "bytes": info.bytes,
                }),
                Err(err) => json!({
                    "id": id,
                    "ok": false,
                    "error": err,
                }),
            };
            let _ = self.write("screenshot-res.json", &payload);
        }
        if self.lease_refresh.elapsed() > Duration::from_secs(1) {
            self.refresh_lease()?;
        }
        self.collect(status, service);
        let was_ready = status.ready;
        if let Some(hello) = self.read(HELLO)
            && hello["session"] == self.session
            && let (Some(boot), Some(sequence)) =
                (hello["boot"].as_str(), hello["sequence"].as_u64())
            && boot.len() <= 128
        {
            if let Some(previous) = &self.lua
                && previous.boot != boot
            {
                status.lua_generation = status.lua_generation.wrapping_add(1);
                for job in status.cancel(
                    "REFramework Lua reloaded; any permitted execution has an unknown outcome",
                ) {
                    self.persist_job(&job);
                }
                self.clear_job();
                service.log(Level::Warn, "REFramework Lua bridge reloaded");
            }
            if self
                .lua
                .as_ref()
                .is_none_or(|lua| lua.boot != boot || lua.sequence != sequence)
            {
                self.lua = Some(LuaHeartbeat {
                    boot: boot.to_owned(),
                    sequence,
                    seen: Instant::now(),
                    checkpoint_trace: hello["checkpoint_trace"].as_bool() == Some(true),
                });
            }
        }
        status.ready = self
            .lua
            .as_ref()
            .is_some_and(|lua| lua.seen.elapsed() < HEARTBEAT);
        if status.ready != was_ready {
            service.log(
                Level::Debug,
                if status.ready {
                    "Lua bridge ready"
                } else {
                    "Lua bridge heartbeat expired"
                },
            );
        }
        if !status.ready {
            return Ok(());
        }
        let boot = self
            .lua
            .as_ref()
            .expect("ready bridge has a boot identifier")
            .boot
            .as_str();

        if let Some(active) = &self.active {
            if !active.permitted && self.matches(CLAIM, boot, &active.id) {
                // Persist `running` before publishing PERMIT so a crash inside the
                // permitted Lua execution always has a corresponding job record on disk.
                if let Some(job) = status.jobs.iter_mut().find(|job| job.id == active.id) {
                    let job = Arc::make_mut(job);
                    job.state = JobState::Running;
                    self.persist_job(job);
                }
                self.write(
                    PERMIT,
                    &json!({"session": self.session, "boot": boot, "id": active.id}),
                )?;
                self.active.as_mut().expect("active job").permitted = true;
            }
        } else if let Some(job) = status
            .jobs
            .iter_mut()
            .find(|job| job.state == JobState::Queued && job.source.is_some())
            && let Some(source) = Arc::make_mut(job).source.take()
        {
            self.write(
                OFFER,
                &json!({"session": self.session, "boot": boot, "id": job.id, "source": source, "trace": job.trace}),
            )?;
            self.active = Some(Active {
                id: job.id.clone(),
                permitted: false,
            });
        }
        Ok(())
    }

    fn collect(&mut self, status: &mut Status, service: &Service) {
        let (Some(active), Some(lua)) = (&self.active, &self.lua) else {
            return;
        };
        let boot = &lua.boot;
        if !active.permitted || !self.matches(COMMIT, boot, &active.id) {
            return;
        }
        if let Some(job) = status.jobs.iter_mut().find(|job| job.id == active.id) {
            let job = Arc::make_mut(job);
            if let Some(detail) = self.read(RESULT)
                && detail["id"] == active.id
                && detail["session"] == self.session
                && detail["boot"] == *boot
                && let Some(ok) = detail["ok"].as_bool()
            {
                let state = if ok {
                    JobState::Succeeded
                } else {
                    JobState::Failed
                };
                job.finish(
                    state,
                    json!({
                        "value": detail["value"], "stdout": detail["stdout"].as_str().unwrap_or(""),
                        "elapsed_ms": detail["elapsed_ms"], "error": detail["error"],
                    }),
                );
                service.log(
                    if ok { Level::Debug } else { Level::Warn },
                    &format!("Lua job {}: {}", job.id, state.label()),
                );
            } else {
                job.finish(
                    JobState::Interrupted,
                    json!({"message": "Lua result could not be read; outcome unknown"}),
                );
            }
            self.persist_job(job);
        }
        self.clear_job();
    }

    fn matches(&self, name: &str, boot: &str, id: &str) -> bool {
        self.read(name).is_some_and(|value| {
            value["session"] == self.session && value["id"] == id && value["boot"] == boot
        })
    }

    fn read(&self, name: &str) -> Option<Value> {
        let mut bytes = Vec::new();
        fs::File::open(self.directory.join(name))
            .ok()?
            .take(MAX_REPLY as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > MAX_REPLY {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    fn write(&self, name: &str, value: &Value) -> io::Result<()> {
        let target = self.directory.join(name);
        crate::fs_util::replace_file(&target, &serde_json::to_vec(value)?)
    }

    fn clear_job(&mut self) {
        self.active = None;
        self.clear(&[OFFER, CLAIM, PERMIT, RESULT, COMMIT]);
    }

    fn clear(&self, files: &[&str]) {
        for file in files {
            let _ = fs::remove_file(self.directory.join(file));
        }
    }
}

type RpcError = (i32, &'static str);
type RpcResult = Result<Value, RpcError>;
type ScriptMetadata = (Option<String>, Option<String>);

fn script_metadata(params: &Value) -> Result<ScriptMetadata, RpcError> {
    let get = |key: &str, max: usize| -> Result<Option<String>, (i32, &'static str)> {
        params
            .get(key)
            .map(|value| {
                value
                    .as_str()
                    .filter(|s| s.len() <= max)
                    .map(str::to_owned)
                    .ok_or((-32602, "Invalid script name or description"))
            })
            .transpose()
    };
    Ok((get("name", 256)?, get("description", 4096)?))
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn dispatch(frame: &[u8], mut call: impl FnMut(&str, &Value) -> RpcResult) -> Option<Value> {
    let Ok(request) = serde_json::from_slice::<Value>(frame) else {
        return Some(rpc_error(Value::Null, -32700, "Parse error"));
    };
    let mut process = |request: &Value, batched: bool| {
        let id = request.get("id");
        let Some(method) = request["method"].as_str().filter(|_| {
            request["jsonrpc"] == "2.0"
                && id.is_none_or(|id| id.is_null() || id.is_string() || id.is_number())
        }) else {
            return Some(rpc_error(Value::Null, -32600, "Invalid request"));
        };
        let params = &request["params"];
        if !params.is_null() && !params.is_object() {
            return id.map(|id| rpc_error(id.clone(), -32602, "Expected named parameters"));
        }
        let id = id?.clone();
        if batched && inspection::is_method(method) {
            return Some(rpc_error(id, -32602, "UI methods require a single request"));
        }
        Some(match call(method, params) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => rpc_error(id, code, message),
        })
    };
    if let Some(batch) = request.as_array() {
        if batch.is_empty() || batch.len() > 16 {
            return Some(rpc_error(Value::Null, -32600, "Invalid batch size"));
        }
        let replies: Vec<_> = batch
            .iter()
            .filter_map(|request| process(request, true))
            .collect();
        return (!replies.is_empty()).then_some(Value::Array(replies));
    }
    process(&request, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_registration_and_recording_in_child_process() {
        const CHILD_ENV: &str = "RE4R_LOG_TEST_CHILD";
        if std::env::var_os(CHILD_ENV).is_none() {
            for mode in ["success", "occupied"] {
                let status = std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "debug::tests::log_registration_and_recording_in_child_process",
                    ])
                    .env(CHILD_ENV, mode)
                    .status()
                    .unwrap();
                assert!(status.success());
            }
            return;
        }
        if std::env::var(CHILD_ENV).unwrap() == "occupied" {
            log::set_logger(&TRAINER_LOGGER).unwrap();
            assert!(initialize(None).is_err());
            assert!(service().is_none());
            return;
        }
        initialize(None).unwrap();
        apply_settings(5, false);
        let service = service().unwrap();
        for threshold in 0..=5 {
            service.level.store(threshold, Ordering::Relaxed);
            for level in [
                Level::Error,
                Level::Warn,
                Level::Info,
                Level::Debug,
                Level::Trace,
            ] {
                assert_eq!(service.log(level, "level"), (level as u8) <= threshold);
            }
        }
        log::info!(target: "egui", "ignored");
        for i in 0..(MAX_LOGS + 12) {
            let message = format!("{i}:{}", "界".repeat(400));
            assert!(service.log(Level::Info, &message));
        }
        {
            let logs = service.logs.lock().unwrap();
            assert_eq!(logs.len(), MAX_LOGS);
            assert!(logs.iter().all(|entry| entry.message.len() <= 1024));
            assert!(
                logs.iter()
                    .zip(logs.iter().skip(1))
                    .all(|(a, b)| a.seq + 1 == b.seq)
            );
            assert!(!logs.iter().any(|entry| entry.message == "ignored"));
        }
        let forwarded = std::cell::Cell::new(0);
        forward_info("host message", || forwarded.set(forwarded.get() + 1));
        service.level.store(Level::Off as u8, Ordering::Relaxed);
        forward_info("filtered", || forwarded.set(forwarded.get() + 1));
        assert_eq!(forwarded.get(), 1);
        shutdown();
        initialize(None).unwrap();
        assert!(super::service().unwrap().log(Level::Info, "after restart"));
        assert_eq!(
            super::service()
                .unwrap()
                .logs
                .lock()
                .unwrap()
                .back()
                .unwrap()
                .message,
            "after restart"
        );
        shutdown();
    }

    #[test]
    fn logger_records_concurrently_with_monotonic_sequences() {
        let service = Arc::new(Service::new(None));
        let mut threads = Vec::new();
        for n in 0..4 {
            let service = Arc::clone(&service);
            threads.push(std::thread::spawn(move || {
                for i in 0..200 {
                    record_facade(
                        &service,
                        &log::Record::builder()
                            .target(TRAINER_LOG_TARGET)
                            .level(log::Level::Info)
                            .args(format_args!("{n}:{i}"))
                            .build(),
                    );
                }
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        let logs = service.logs.lock().unwrap();
        assert_eq!(logs.len(), MAX_LOGS);
        assert_eq!(logs.back().unwrap().seq, 800);
        assert!(
            logs.iter()
                .zip(logs.iter().skip(1))
                .all(|(a, b)| a.seq + 1 == b.seq)
        );
    }

    #[test]
    fn debug_panel_keeps_history_and_clicks_when_worker_is_busy() {
        let service = Service::new(None);
        let mut panel = Panel::default();
        {
            let mut status = service.status.lock().unwrap();
            status.listening = true;
            status.ready = true;
            status.session = Some("active".into());
            status.queue_lua(None, "return 1", false).unwrap();
        }
        panel.refresh(&service, true);
        panel.ui_selected_job = Some("active-1".into());
        panel.command = Some(PanelCommand::RunNamed("return 2".into(), None, None));
        {
            let status = service.status.lock().unwrap();
            panel.refresh(&service, true);
            assert!(panel.ready);
            assert_eq!(panel.jobs.len(), 1);
            assert_eq!(panel.ui_selected_job.as_deref(), Some("active-1"));
            assert!(panel.command.is_some());
            assert_eq!(status.jobs.len(), 1);
        }
        panel.refresh(&service, true);
        assert_eq!(panel.jobs.len(), 2);
        assert_eq!(panel.ui_selected_job.as_deref(), Some("active-2"));
        assert!(panel.command.is_none());
    }

    #[test]
    fn rpc_matches_ids_and_does_not_execute_lua_notifications() {
        let mut called = 0;
        let reply = dispatch(
            br#"[
            {"jsonrpc":"2.0","method":"lua.eval","params":{"source":"return 1"}},
            {"jsonrpc":"2.0","id":"status","method":"status"},
            {}
        ]"#,
            |method, _| {
                called += 1;
                Ok(json!(method))
            },
        )
        .expect("batch response");
        assert_eq!(called, 1);
        assert_eq!(reply[0]["id"], "status");
        assert_eq!(reply[0]["result"], "status");
        assert_eq!(reply[1]["error"]["code"], -32600);
        assert_eq!(
            dispatch(b"{", |_, _| unreachable!()).unwrap()["error"]["code"],
            -32700
        );
    }

    #[test]
    fn ui_rpc_requires_an_id_and_a_single_request() {
        let reply = dispatch(
            br#"[
            {"jsonrpc":"2.0","method":"ui.click","params":{"snapshot":"old","id":"1"}},
            {"jsonrpc":"2.0","id":"tree","method":"ui.tree"},
            {"jsonrpc":"2.0","id":"status","method":"status"}
        ]"#,
            |method, _| {
                assert_eq!(method, "status");
                Ok(json!("status"))
            },
        )
        .unwrap();
        assert_eq!(reply.as_array().unwrap().len(), 2);
        assert_eq!(reply[0]["id"], "tree");
        assert_eq!(reply[0]["error"]["code"], -32602);
        assert_eq!(reply[1]["result"], "status");
        assert!(dispatch(
            br#"{"jsonrpc":"2.0","method":"ui.set","params":{"snapshot":"a","id":"1","value":4}}"#,
            |_, _| unreachable!()
        ).is_none());
    }

    #[test]
    fn saved_scripts_load_when_rpc_is_disabled() -> io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("re4r-saved-panel-test-{}", pipe::new_session_id()?));
        fs::create_dir(&root)?;
        let service = Service::new(None);
        let library = saved::Library::start(&root)?;
        library
            .call("save", json!({"name":"Offline", "source":"return 1"}))
            .map_err(io::Error::other)?;
        service
            .library
            .set(Ok(library))
            .map_err(|_| io::Error::other("library already initialized"))?;
        let mut panel = Panel::default();
        let deadline = Instant::now() + Duration::from_secs(3);
        while panel.library_entries.is_empty() && Instant::now() < deadline {
            panel.refresh(&service, false);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(panel.library_entries.len(), 1);
        assert_eq!(panel.library_entries[0].name, "Offline");
        assert!(!panel.ready);
        drop(panel);
        drop(service);
        let _ = std::process::Command::new("trash").arg(root).status();
        Ok(())
    }

    #[test]
    fn saved_rpc_keeps_execution_snapshots_after_update_and_delete() -> io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("re4r-saved-rpc-test-{}", pipe::new_session_id()?));
        fs::create_dir(&root)?;
        let ipc = root.join("ipc");
        fs::create_dir(&ipc)?;
        let service = Service::new(None);
        service
            .library
            .set(Ok(saved::Library::start(&root)?))
            .map_err(|_| io::Error::other("library already initialized"))?;
        let mut bridge = Bridge::start(&ipc)?;
        let mut status = Status {
            ready: true,
            session: Some(bridge.session.clone()),
            ..Status::default()
        };
        let call = |method: &str, params: Value, status: &mut Status, bridge: &mut Bridge<'_>| {
            service
                .call(method, &params, status, bridge)
                .map_err(|(code, message)| io::Error::other(format!("{code}: {message}")))
        };
        let first = call(
            "lua.eval",
            json!({"source":"return 1", "name":"Position", "description":"original"}),
            &mut status,
            &mut bridge,
        )?;
        let first_id = first["job_id"]
            .as_str()
            .ok_or_else(|| io::Error::other("missing job id"))?;
        let saved = call(
            "lua.saved.save",
            json!({"job_id":first_id}),
            &mut status,
            &mut bridge,
        )?;
        let id = saved["id"]
            .as_str()
            .ok_or_else(|| io::Error::other("missing script id"))?;
        call(
            "lua.saved.update",
            json!({"id":id,"name":"Changed","source":"return 2"}),
            &mut status,
            &mut bridge,
        )?;
        let second = call("lua.saved.run", json!({"id":id}), &mut status, &mut bridge)?;
        assert!(second["job_id"].is_string());
        call(
            "lua.saved.delete",
            json!({"id":id}),
            &mut status,
            &mut bridge,
        )?;
        assert_eq!(status.jobs[0].source_saved, "return 1");
        assert_eq!(status.jobs[0].name.as_deref(), Some("Position"));
        assert_eq!(status.jobs[1].source_saved, "return 2");
        assert_eq!(status.jobs[1].name.as_deref(), Some("Changed"));
        let history = call("lua.history", json!({}), &mut status, &mut bridge)?;
        assert_eq!(history[0]["name"], "Changed");
        assert_eq!(history[1]["name"], "Position");
        assert!(
            service
                .call(
                    "lua.saved.get",
                    &json!({"id":"../escape"}),
                    &mut status,
                    &mut bridge
                )
                .is_err()
        );
        drop(bridge);
        drop(service);
        let _ = std::process::Command::new("trash").arg(root).status();
        Ok(())
    }

    #[test]
    fn bridge_requires_claim_and_commit_and_does_not_replay_after_reload() -> io::Result<()> {
        let directory =
            std::env::temp_dir().join(format!("rustic-trainer-test-{}", pipe::new_session_id()?));
        Access::for_current_logon()?.protect_directory(&directory)?;
        let mut bridge = Bridge::start(&directory)?;
        let service = Service::new(None);
        let mut status = Status::default();
        assert_eq!(
            service.call(
                "lua.eval",
                &json!({"source": "return 42"}),
                &mut status,
                &mut bridge
            ),
            Err((-32001, "Lua bridge unavailable")),
        );
        bridge.write(
            HELLO,
            &json!({"session": bridge.session, "boot": "first", "sequence": 1}),
        )?;
        bridge.pump(&mut status, &service)?;

        assert_eq!(
            service.call(
                "lua.eval",
                &json!({"source": "return 42", "trace": true}),
                &mut status,
                &mut bridge,
            ),
            Err((-32001, "Lua bridge does not support checkpoint tracing"))
        );
        assert!(status.jobs.is_empty());
        bridge.write(
            HELLO,
            &json!({"session": bridge.session, "boot": "first", "sequence": 2, "checkpoint_trace": true}),
        )?;
        bridge.pump(&mut status, &service)?;
        let submit = |status: &mut Status, bridge: &mut Bridge<'_>| {
            service
                .call("lua.eval", &json!({"source": "return 42"}), status, bridge)
                .expect("job accepted")["job_id"]
                .as_str()
                .expect("job ID")
                .to_owned()
        };
        let id = submit(&mut status, &mut bridge);
        bridge.pump(&mut status, &service)?;
        assert_eq!(bridge.read(OFFER).unwrap()["id"], id);
        assert_eq!(bridge.read(OFFER).unwrap()["trace"], false);
        assert!(bridge.read(PERMIT).is_none());
        let key = json!({"session": bridge.session, "boot": "first", "id": id});
        bridge.write(CLAIM, &key)?;
        bridge.pump(&mut status, &service)?;
        assert_eq!(status.jobs[0].report()["state"], "running");
        let mut result = key.clone();
        result["ok"] = json!(true);
        result["value"] = json!(42);
        bridge.write(RESULT, &result)?;
        bridge.pump(&mut status, &service)?;
        assert_eq!(status.jobs[0].report()["state"], "running");
        bridge.write(COMMIT, &key)?;
        bridge.pump(&mut status, &service)?;
        assert_eq!(status.jobs[0].report()["state"], "succeeded");
        assert_eq!(status.jobs[0].report()["detail"]["value"], 42);

        let request = service
            .call(
                "lua.eval",
                &json!({"source": "checkpoint('before call')", "trace": true}),
                &mut status,
                &mut bridge,
            )
            .expect("trace job accepted");
        let id = request["job_id"].as_str().unwrap();
        let trace_path = directory.join(format!("trace-{id}.jsonl"));
        assert_eq!(request["trace_path"].as_str(), trace_path.to_str());
        let report = service
            .call(
                "lua.result",
                &json!({"job_id": id}),
                &mut status,
                &mut bridge,
            )
            .expect("trace job result");
        assert_eq!(request["trace_path"], report["trace_path"]);
        submit(&mut status, &mut bridge);
        bridge.pump(&mut status, &service)?;
        assert_eq!(bridge.read(OFFER).unwrap()["trace"], true);
        bridge.write(
            CLAIM,
            &json!({"session": bridge.session, "boot": "first", "id": id}),
        )?;
        bridge.pump(&mut status, &service)?;
        fs::write(&trace_path, b"trace data")?;
        bridge.write(
            HELLO,
            &json!({"session": bridge.session, "boot": "second", "sequence": 1}),
        )?;
        bridge.pump(&mut status, &service)?;
        assert_eq!(status.jobs[1].report()["state"], "interrupted");
        assert_eq!(status.jobs[2].report()["state"], "canceled");
        assert_eq!(
            bridge.load_persisted_job(id).unwrap()["state"],
            "interrupted"
        );
        assert_eq!(
            bridge.load_persisted_job(&status.jobs[2].id).unwrap()["state"],
            "canceled"
        );
        assert!(bridge.read(OFFER).is_none());
        bridge.stop(&mut status, &service);
        let reopened = Bridge::start(&directory)?;
        assert_ne!(bridge.session, reopened.session);
        assert!(reopened.read(PERMIT).is_none());
        assert_eq!(fs::read(&trace_path)?, b"trace data");
        reopened.clear(&EXCHANGE_FILES);
        fs::remove_file(trace_path)?;
        fs::remove_dir_all(directory)
    }

    #[test]
    fn persisted_job_records_survive_reload_and_prune_to_history_limit() -> io::Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "re4r_job_persist_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&directory)?;
        let bridge = Bridge::start(&directory)?;

        let mut job = Job::new("sess1234-1".into(), 1, "return { ok = true }", false);
        job.name = Some("Probe".into());
        job.finish(
            JobState::Succeeded,
            json!({"value": {"ok": true}, "stdout": "hi", "elapsed_ms": 2.5, "error": null}),
        );
        bridge.persist_job(&job);

        // Simulate a fresh core after hot-reload reading the previous job from disk.
        let reloaded = Bridge::start(&directory)?;
        let loaded = reloaded
            .load_persisted_job("sess1234-1")
            .expect("persisted job should be readable across reloads");
        assert_eq!(loaded["job_id"], "sess1234-1");
        assert_eq!(loaded["state"], "succeeded");
        assert_eq!(loaded["source"], "return { ok = true }");
        assert_eq!(loaded["detail"]["value"]["ok"], true);
        assert_eq!(loaded["detail"]["stdout"], "hi");
        assert!(reloaded.load_persisted_job("../escape").is_none());

        // A legal 64 KiB source + ~470 KiB detail exceeds MAX_REPLY (512 KiB) on disk,
        // yet must still round-trip via load_persisted_job and load_persisted_report.
        let large_source = "a".repeat(MAX_SOURCE);
        let large_stdout = "b".repeat(470 * 1024);
        let mut large_job = Job::new("sess1234-2".into(), 2, &large_source, false);
        large_job.finish(
            JobState::Succeeded,
            json!({"value": null, "stdout": large_stdout, "elapsed_ms": 5.0, "error": null}),
        );
        bridge.persist_job(&large_job);
        let disk_len = fs::metadata(bridge.jobs_dir().join("sess1234-2.json"))?.len();
        assert!(disk_len as usize > MAX_REPLY);
        let large_loaded = reloaded
            .load_persisted_job("sess1234-2")
            .expect("large persisted job over 512 KiB should still be readable");
        assert_eq!(large_loaded["source_bytes"], MAX_SOURCE);
        let report = reloaded
            .load_persisted_report("sess1234-2")
            .expect("online fallback report should load and omit source");
        assert_eq!(report["job_id"], "sess1234-2");
        assert!(report.get("source").is_none());

        fs::remove_dir_all(&directory)
    }

    #[test]
    fn job_preview_and_outcome_summaries_handle_multiline_and_errors() {
        assert_eq!(
            make_source_preview("\n   local a = 1\n   return a + 2\n"),
            "local a = 1 …"
        );
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");

        let mut job = Job::new("abcdef0123456789-7".into(), 7, "return 42", false);
        assert_eq!(job.sequence, 7);
        assert_eq!(job.source_preview, "return 42");
        assert_eq!(job.source_bytes, 9);
        assert!(!job.source_truncated);
        assert!(job.finished_at.is_none());

        job.finish(
            JobState::Succeeded,
            json!({"value": 42, "stdout": "", "elapsed_ms": 12.4, "error": null}),
        );
        assert!(job.source.is_none());
        assert_eq!(job.source_saved, "return 42");
        assert!(job.finished_at.is_some());
        assert_eq!(job.duration_text(), "12 ms");
        assert_eq!(summarize_job_outcome(&job).0, "42");

        let mut failed = Job::new("abcdef0123456789-8".into(), 8, "error('boom')", false);
        failed.finish(
            JobState::Failed,
            json!({
                "value": null,
                "stdout": "",
                "elapsed_ms": 1.0,
                "error": {
                    "kind": "runtime",
                    "message": "[string \"trainer:abcdef0123456789-8\"]:2: attempt to index nil"
                }
            }),
        );
        assert!(failed.is_issue());
        assert_eq!(summarize_job_outcome(&failed).0, "2: attempt to index nil");
        assert!(format_job_detail_full(&failed).contains("[runtime]"));
    }
}
