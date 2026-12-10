use std::ffi::{CString, c_void};
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LoadLibraryExW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_F12, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP};
use windows::core::{PCSTR, PCWSTR};

use crate::bindings::{REFrameworkPluginInitializeParam, REFrameworkPluginVersion};
use crate::reload_api::{CORE_PATH, CoreApi, HostApi, RELOAD_ABI, ReloadStatus, staged_core_path};

const CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);
static LOADER: OnceLock<Loader> = OnceLock::new();
static STATUS: AtomicU32 = AtomicU32::new(ReloadStatus::Inactive as u32);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static PREVIOUS_UNLOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SHADOW_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static RELOAD_KEY_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Loader {
    // REFramework owns the pointed-to parameter block for the life of the game process.
    params: usize,
    source: PathBuf,
    state: RwLock<State>,
}

#[derive(Default)]
struct State {
    active: Option<Module>,
    pending: Option<Pending>,
}

struct Pending {
    module: Module,
    deadline: Instant,
    staged: Option<PathBuf>,
}

fn discard_staged(path: Option<&Path>) {
    if let Some(path) = path {
        let _ = fs::remove_file(path);
    }
}
struct Module {
    handle: Option<NonZeroUsize>,
    shadow: PathBuf,
    api: CoreApi,
}

impl Module {
    fn open(source: &Path) -> Result<Self, String> {
        let shadow = copy_core(source).map_err(|error| error.to_string())?;
        let wide: Vec<u16> = shadow.as_os_str().encode_wide().chain([0]).collect();
        let loaded = unsafe {
            LoadLibraryExW(
                PCWSTR(wide.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
        };
        let handle = match loaded {
            Ok(handle) => handle,
            Err(error) => {
                let _ = fs::remove_file(&shadow);
                return Err(format!("LoadLibraryExW: {error}"));
            }
        };
        let Some(api) = read_core_api(handle) else {
            let _ = unsafe { FreeLibrary(handle) };
            let _ = fs::remove_file(&shadow);
            return Err("Trainer core export or ABI version did not match.".into());
        };
        Ok(Self {
            handle: NonZeroUsize::new(handle.0.expose_provenance()),
            shadow,
            api,
        })
    }

    fn start(&self, params: usize) -> bool {
        // Only a locally installed core with the validated ABI reaches this entry.
        unsafe { (self.api.start)(std::ptr::with_exposed_provenance(params), HOST_API) }
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

impl Module {
    fn release(&mut self) -> bool {
        let Some(handle) = self.handle.take() else {
            return false;
        };
        let handle = HMODULE(std::ptr::with_exposed_provenance_mut(handle.get()));
        let wide: Vec<u16> = self.shadow.as_os_str().encode_wide().chain([0]).collect();
        let released = unsafe {
            FreeLibrary(handle).is_ok() && GetModuleHandleW(PCWSTR(wide.as_ptr())).is_err()
        };
        if released {
            let _ = fs::remove_file(&self.shadow);
        }
        released
    }
}

fn copy_core(source: &Path) -> io::Result<PathBuf> {
    let parent = source
        .parent()
        .ok_or_else(|| io::Error::other("Invalid core path"))?;
    let directory = parent.join("loaded");
    fs::create_dir_all(&directory)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = SHADOW_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let shadow = directory.join(format!("core-{}-{stamp}-{seq}.dll", std::process::id()));

    let before = fs::metadata(source)?;
    let result = (|| {
        let size = fs::copy(source, &shadow)?;
        let after = fs::metadata(source)?;
        if size != before.len() || size != after.len() || before.modified()? != after.modified()? {
            return Err(io::Error::other("Trainer core changed during the copy"));
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&shadow);
        return Err(error);
    }
    Ok(shadow)
}

fn read_core_api(handle: HMODULE) -> Option<CoreApi> {
    let symbol =
        unsafe { GetProcAddress(handle, PCSTR(c"rustic_trainer_core_api".as_ptr().cast()))? };
    let entry: unsafe extern "C" fn() -> *const CoreApi = unsafe { std::mem::transmute(symbol) };
    let api = unsafe { entry() };
    let header = api.cast::<u32>();
    if header.is_null()
        || unsafe { header.read() } != RELOAD_ABI
        || unsafe { header.add(1).read() } != std::mem::size_of::<CoreApi>() as u32
    {
        return None;
    }
    Some(unsafe { api.read() })
}

const HOST_API: HostApi = HostApi {
    request_reload,
    generation,
    status,
    previous_unloaded,
};

extern "C" fn request_reload() -> bool {
    STATUS
        .try_update(Ordering::AcqRel, Ordering::Acquire, |status| {
            if status == ReloadStatus::Requested as u32 || status == ReloadStatus::Preparing as u32
            {
                None
            } else {
                Some(ReloadStatus::Requested as u32)
            }
        })
        .is_ok()
}

extern "C" fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

extern "C" fn previous_unloaded() -> bool {
    PREVIOUS_UNLOADED.load(Ordering::Acquire)
}

extern "C" fn status() -> ReloadStatus {
    match STATUS.load(Ordering::Acquire) {
        value if value == ReloadStatus::Requested as u32 => ReloadStatus::Requested,
        value if value == ReloadStatus::Preparing as u32 => ReloadStatus::Preparing,
        value if value == ReloadStatus::Active as u32 => ReloadStatus::Active,
        value if value == ReloadStatus::CandidateRejected as u32 => ReloadStatus::CandidateRejected,
        value if value == ReloadStatus::CleanupTimedOut as u32 => ReloadStatus::CleanupTimedOut,
        value if value == ReloadStatus::RolledBack as u32 => ReloadStatus::RolledBack,
        value if value == ReloadStatus::StartFailed as u32 => ReloadStatus::StartFailed,
        _ => ReloadStatus::Inactive,
    }
}

fn set_status(status: ReloadStatus) {
    STATUS.store(status as u32, Ordering::Release);
}

impl Loader {
    fn log(&self, message: &str) {
        let param = unsafe {
            &*std::ptr::with_exposed_provenance::<REFrameworkPluginInitializeParam>(self.params)
        };
        let callback = unsafe { param.functions.as_ref().and_then(|f| f.log_info) };
        if let (Some(log), Ok(message)) = (callback, CString::new(message)) {
            unsafe { log(c"[Trainer loader] %s".as_ptr(), message.as_ptr()) };
        }
    }

    fn advance(&self) {
        let Ok(mut state) = self.state.try_write() else {
            return;
        };
        if status() == ReloadStatus::Requested {
            let staged = staged_core_path(&self.source);
            // Always start from the installed core; an interrupted package update is
            // only applied by a new reload request after startup.
            let staged = (state.active.is_some() && staged.exists()).then_some(staged);
            let input = staged.as_deref().unwrap_or(&self.source);
            let candidate = match Module::open(input) {
                Ok(candidate) => candidate,
                Err(error) => {
                    discard_staged(staged.as_deref());
                    self.log(&format!("Candidate rejected: {error}"));
                    set_status(ReloadStatus::CandidateRejected);
                    return;
                }
            };
            state.pending = Some(Pending {
                module: candidate,
                deadline: Instant::now() + CLEANUP_TIMEOUT,
                staged,
            });
            set_status(ReloadStatus::Preparing);
        }
        let Some(pending) = &state.pending else {
            return;
        };
        if let Some(old) = &state.active {
            if !(old.api.prepare_reload)() {
                if Instant::now() >= pending.deadline {
                    (old.api.cancel_reload)();
                    discard_staged(pending.staged.as_deref());
                    state.pending = None;
                    self.log("Reload canceled: the active trainer did not finish cleanup.");
                    set_status(ReloadStatus::CleanupTimedOut);
                }
                return;
            }
            (old.api.shutdown)();
        }

        let pending = state.pending.take().expect("validated pending core");
        let mut old = state.active.take();
        let started = pending.module.start(self.params);
        let installed = if started && let Some(staged) = &pending.staged {
            match fs::rename(staged, &self.source) {
                Ok(()) => true,
                Err(error) => {
                    self.log(&format!("Could not install the validated core: {error}"));
                    (pending.module.api.shutdown)();
                    false
                }
            }
        } else {
            started
        };
        if installed {
            let next = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
            let unloaded = old.as_mut().is_some_and(Module::release);
            PREVIOUS_UNLOADED.store(unloaded, Ordering::Release);
            if old.is_some() && !unloaded {
                self.log("Previous core was stopped but Windows still has a reference to its DLL.");
            }
            self.log(&format!(
                "Generation {next} active: {}",
                pending.module.shadow.display()
            ));
            state.active = Some(pending.module);
            set_status(ReloadStatus::Active);
        } else {
            discard_staged(pending.staged.as_deref());
            if let Some(old) = old.filter(|old| old.start(self.params)) {
                self.log("Candidate could not be activated. Previous core restored.");
                state.active = Some(old);
                set_status(ReloadStatus::RolledBack);
            } else {
                self.log("Core startup failed. Ctrl+Shift+F12 can retry after replacing the core.");
                set_status(ReloadStatus::StartFailed);
            }
        }
    }

    fn dispatch<R>(&self, callback: impl FnOnce(&CoreApi) -> R) -> Option<R> {
        let state = self.state.try_read().ok()?;
        if state.pending.is_some() {
            return None;
        }
        state.active.as_ref().map(|module| callback(&module.api))
    }
}

extern "C" fn on_update() {
    if let Some(loader) = LOADER.get() {
        if matches!(status(), ReloadStatus::Requested | ReloadStatus::Preparing) {
            loader.advance();
        }
        loader.dispatch(|api| (api.on_update)());
    }
}

extern "C" fn on_late_update() {
    if let Some(loader) = LOADER.get() {
        loader.dispatch(|api| (api.on_late_update)());
    }
}

extern "C" fn on_pre_render() {
    if let Some(loader) = LOADER.get() {
        loader.dispatch(|api| (api.on_pre_begin_rendering)());
    }
}

extern "C" fn on_present() {
    if let Some(loader) = LOADER.get() {
        loader.dispatch(|api| (api.on_present)());
    }
}

extern "C" fn on_device_reset() {
    if let Some(loader) = LOADER.get() {
        loader.dispatch(|api| (api.on_device_reset)());
    }
}

extern "C" fn on_message(hwnd: *mut c_void, msg: u32, wparam: u64, lparam: i64) -> bool {
    if wparam == u64::from(VK_F12.0) {
        if msg == WM_KEYUP && RELOAD_KEY_DOWN.swap(false, Ordering::AcqRel) {
            return false;
        }
        if msg == WM_KEYDOWN
            && unsafe {
                GetKeyState(i32::from(VK_CONTROL.0)) < 0 && GetKeyState(i32::from(VK_SHIFT.0)) < 0
            }
        {
            if !RELOAD_KEY_DOWN.swap(true, Ordering::AcqRel) {
                request_reload();
            }
            return false;
        }
    }
    LOADER
        .get()
        .and_then(|loader| loader.dispatch(|api| (api.on_message)(hwnd, msg, wparam, lparam)))
        .unwrap_or(true)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reframework_plugin_required_version(version: *mut REFrameworkPluginVersion) {
    if let Some(version) = unsafe { version.as_mut() } {
        *version = REFrameworkPluginVersion {
            major: 1,
            minor: 3,
            patch: 0,
            game_name: c"RE4".as_ptr(),
        };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reframework_plugin_initialize(
    parameters: *const REFrameworkPluginInitializeParam,
) -> bool {
    let Some(functions) = (unsafe { parameters.as_ref().and_then(|p| p.functions.as_ref()) })
    else {
        return false;
    };
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(root) = exe.parent() else {
        return false;
    };
    let loader = LOADER.get_or_init(|| Loader {
        params: parameters.expose_provenance(),
        source: root.join(CORE_PATH),
        state: RwLock::new(State::default()),
    });
    // After registering any callback the resident DLL must stay mapped, even on partial failure.
    let registered = unsafe {
        [
            functions
                .on_post_application_entry
                .is_some_and(|f| f(c"UpdateBehavior".as_ptr(), Some(on_update))),
            functions
                .on_post_application_entry
                .is_some_and(|f| f(c"LateUpdateBehavior".as_ptr(), Some(on_late_update))),
            functions
                .on_pre_application_entry
                .is_some_and(|f| f(c"BeginRendering".as_ptr(), Some(on_pre_render))),
            functions.on_present.is_some_and(|f| f(Some(on_present))),
            functions
                .on_device_reset
                .is_some_and(|f| f(Some(on_device_reset))),
            functions.on_message.is_some_and(|f| f(Some(on_message))),
        ]
    };
    if registered.into_iter().all(|ok| ok) {
        request_reload();
    } else {
        loader.log("Could not register all resident callbacks. Trainer core remains inactive.");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::{
        REFrameworkManagedObject, REFrameworkMethodHandle, REFrameworkPluginFunctions,
        REFrameworkRendererData, REFrameworkSDKData, REFrameworkSDKFunctions, REFrameworkTDB,
        REFrameworkTDBField, REFrameworkTDBMethod, REFrameworkTDBTypeDefinition,
    };

    unsafe extern "C" fn remove_test_hook(_: REFrameworkMethodHandle, _: u32) {}

    #[test]
    #[ignore = "requires a packaged core DLL in RE4R_RELOAD_TEST_CORE"]
    fn switches_real_core_dlls_without_restarting_the_host_process() {
        let core = std::env::var_os("RE4R_RELOAD_TEST_CORE").expect("packaged Windows core path");
        let core = fs::canonicalize(core).expect("packaged core");
        let directory = std::env::temp_dir().join(format!(
            "re4r-reload-smoke-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        fs::create_dir(&directory).unwrap();
        let source = directory.join("rustic_trainer_core.dll");
        fs::copy(&core, &source).unwrap();
        let staged = staged_core_path(&source);
        // The real core only starts its local services in this test. Game calls and the renderer
        // see absent callbacks, and no pointer is retained outside this test process.
        let sdk_functions = REFrameworkSDKFunctions {
            remove_hook: Some(remove_test_hook),
            ..unsafe { std::mem::zeroed() }
        };
        let plugin: REFrameworkPluginFunctions = unsafe { std::mem::zeroed() };
        let tdb: REFrameworkTDB = unsafe { std::mem::zeroed() };
        let types: REFrameworkTDBTypeDefinition = unsafe { std::mem::zeroed() };
        let methods: REFrameworkTDBMethod = unsafe { std::mem::zeroed() };
        let fields: REFrameworkTDBField = unsafe { std::mem::zeroed() };
        let objects: REFrameworkManagedObject = unsafe { std::mem::zeroed() };
        let renderer: REFrameworkRendererData = unsafe { std::mem::zeroed() };
        let sdk = REFrameworkSDKData {
            functions: &sdk_functions,
            tdb: &tdb,
            type_definition: &types,
            method: &methods,
            field: &fields,
            managed_object: &objects,
            ..unsafe { std::mem::zeroed() }
        };
        let mut version = unsafe { std::mem::zeroed() };
        unsafe { reframework_plugin_required_version(&mut version) };
        let params = REFrameworkPluginInitializeParam {
            reframework_module: std::ptr::null_mut(),
            version: &version,
            functions: &plugin,
            renderer_data: &renderer,
            sdk: &sdk,
        };
        let loader = Loader {
            params: std::ptr::from_ref(&params).expose_provenance(),
            source: source.clone(),
            state: RwLock::new(State::default()),
        };
        let pid = std::process::id();
        assert!(request_reload());
        loader.advance();
        assert_eq!(status(), ReloadStatus::Active);
        assert_eq!(generation(), 1);
        let first_path = loader
            .state
            .read()
            .unwrap()
            .active
            .as_ref()
            .unwrap()
            .shadow
            .clone();

        fs::write(&staged, b"invalid core").unwrap();
        assert!(request_reload());
        loader.advance();
        assert_eq!(status(), ReloadStatus::CandidateRejected);
        assert_eq!(generation(), 1);
        assert!(first_path.exists());
        assert!(!staged.exists());
        assert_eq!(fs::read(&source).unwrap(), fs::read(&core).unwrap());

        fs::copy(&core, &staged).unwrap();
        assert!(request_reload());
        loader.advance();
        assert_eq!(std::process::id(), pid);
        assert_eq!(status(), ReloadStatus::Active);
        assert_eq!(generation(), 2);
        assert!(previous_unloaded());
        assert!(!first_path.exists());
        assert!(!staged.exists());
        assert_eq!(fs::read(&source).unwrap(), fs::read(&core).unwrap());

        let mut state = loader.state.write().unwrap();
        let mut active = state.active.take().unwrap();
        assert_ne!(active.shadow, first_path);
        (active.api.shutdown)();
        assert!(active.release());
        fs::remove_file(source).unwrap();
        fs::remove_dir(directory.join("loaded")).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
