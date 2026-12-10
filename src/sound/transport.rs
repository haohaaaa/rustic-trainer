use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{PCSTR, w};

use crate::abi::{
    Api, Field, HOOK_CALL_ORIGINAL, Method, Object, StaticObjectField, TypeDefinitionHandle,
};

use super::preview::{CONTAINER, valid_id};

const MANAGER: &CStr = c"soundlib.SoundManager";
const REQUEST: &CStr = c"soundlib.SoundManager.RequestInfo";
const REQUESTS: &CStr =
    c"System.Collections.Generic.Dictionary`2<System.UInt32,soundlib.SoundManager.RequestInfo>";
const DURATION_CALLBACK: &CStr = c"via.simplewwise.DurationCallbackInfo";
// via.simplewwise.CallbackType.Duration | EnableGetSourcePlayPosition
const POSITION_CALLBACKS: i32 = 8 | 0x10_0000;

type ExecuteAction = unsafe extern "system" fn(i32, u32, i32, i32);
type GetPosition = unsafe extern "system" fn(u32, *mut i32, bool) -> i32;
type Seek = unsafe extern "system" fn(u32, u64, i32, bool, u32) -> i32;
type GetEvent = unsafe extern "system" fn(u32) -> u32;
type Export = unsafe extern "system" fn() -> isize;

const AK_SUCCESS: i32 = 1;
const AK_PAUSE: i32 = 1;
const AK_RESUME: i32 = 2;
const AK_LINEAR: i32 = 4;

#[derive(Clone, Copy, Default)]
pub(crate) struct EventTransport {
    pub playing_id: Option<u32>,
    pub paused: bool,
    pub position_ms: Option<u32>,
    pub duration_ms: Option<u32>,
}

struct TransportTargets {
    requests: StaticObjectField,
    contains: Method,
    item: Method,
    container: Field,
    playing_id: Field,
    emitter: Field,
    execute_action: ExecuteAction,
    get_position: GetPosition,
    get_event: GetEvent,
    seek: Seek,
}

struct DurationCapture {
    api: Api,
    playing_id: Method,
    duration: Method,
}

static TRANSPORT: OnceLock<Option<TransportTargets>> = OnceLock::new();
static CAPTURE: OnceLock<DurationCapture> = OnceLock::new();
static DURATIONS: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
thread_local! {
    static PREVIEW_SOURCE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

impl TransportTargets {
    fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, params| api.method(ty, name, ret, params).ok();
        let container = api.field(REQUEST, c"<Container>k__BackingField", CONTAINER)?;
        let module = unsafe { GetModuleHandleW(w!("re4.exe")).ok()? };
        let export =
            |symbol: &CStr| unsafe { GetProcAddress(module, PCSTR(symbol.as_ptr().cast())) };
        // Resolve the exact MSVC x64 signatures from the game executable's export table.
        let execute_action = unsafe {
            std::mem::transmute::<Export, ExecuteAction>(
            export(c"?ExecuteActionOnPlayingID@SoundEngine@AK@@YAXW4AkActionOnEventType@12@IHW4AkCurveInterpolation@@@Z")?)
        };
        let get_position = unsafe {
            std::mem::transmute::<Export, GetPosition>(export(
                c"?GetSourcePlayPosition@SoundEngine@AK@@YA?AW4AKRESULT@@IPEAH_N@Z",
            )?)
        };
        let get_event = unsafe {
            std::mem::transmute::<Export, GetEvent>(export(
                c"?GetEventIDFromPlayingID@Query@SoundEngine@AK@@YAII@Z",
            )?)
        };
        let seek = unsafe {
            std::mem::transmute::<Export, Seek>(export(
                c"?SeekOnEvent@SoundEngine@AK@@YA?AW4AKRESULT@@I_KH_NI@Z",
            )?)
        };
        let targets = Self {
            requests: api.static_object_field(MANAGER, c"_RequestInfoDict", REQUESTS)?,
            contains: method(REQUESTS, c"ContainsKey", c"System.Boolean", 1)?,
            item: method(REQUESTS, c"get_Item", REQUEST, 1)?,
            container,
            playing_id: api.field(REQUEST, c"<PlayingId>k__BackingField", c"System.UInt32")?,
            emitter: api.field(REQUEST, c"<GameObjId>k__BackingField", c"System.UInt64")?,
            execute_action,
            get_position,
            get_event,
            seek,
        };
        DurationCapture::install(api);
        Some(targets)
    }
}

impl DurationCapture {
    fn install(api: Api) -> Option<()> {
        let create = api.method(
            CONTAINER,
            c"createRequestInfo(soundlib.SoundTriggerInfo, via.GameObject, via.GameObject, System.UInt32, System.Boolean, System.Boolean, System.UInt32, via.simplewwise.CallbackType, System.Action`1<soundlib.SoundManager.RequestInfo>, System.Action`1<soundlib.SoundManager.RequestInfo>, System.Action`1<soundlib.SoundManager.RequestInfo>, System.Action`1<soundlib.SoundManager.RequestInfo>)",
            REQUEST,
            12,
        ).ok()?;
        let on_duration = api
            .static_method(MANAGER, c"onDuration", c"System.Void", 1)
            .ok()?;
        let capture = Self {
            api,
            playing_id: api
                .method(
                    c"via.simplewwise.EventCallbackInfo",
                    c"get_PlayingId",
                    c"System.UInt32",
                    0,
                )
                .ok()?,
            duration: api
                .method(
                    DURATION_CALLBACK,
                    c"get_EstimatedDuration",
                    c"System.Single",
                    0,
                )
                .ok()?,
        };
        api.add_hook(on_duration, Some(capture_duration), None, false)?;
        CAPTURE.set(capture).ok()?;
        api.add_hook(create, Some(enable_preview_callbacks), None, false)?;
        Some(())
    }
}

pub(super) fn enable_position_tracking<T>(
    api: Api,
    container: Object,
    info: Object,
    trigger: impl FnOnce() -> T,
) -> T {
    TRANSPORT.get_or_init(|| TransportTargets::resolve(api));
    let previous = PREVIEW_SOURCE.replace((container.addr(), info.addr()));
    let result = trigger();
    PREVIEW_SOURCE.set(previous);
    result
}

unsafe extern "C" fn enable_preview_callbacks(
    argc: i32,
    argv: *mut *mut c_void,
    _types: *mut TypeDefinitionHandle,
    _return_address: u64,
) -> i32 {
    let (container, info) = PREVIEW_SOURCE.get();
    // VM context, this, and the twelve createRequestInfo parameters.
    // Only the SoundTriggerInfo being previewed should acquire the extra flags.
    if container != 0
        && argc >= 14
        && !argv.is_null()
        && unsafe { (*argv.add(1)).addr() == container && (*argv.add(2)).addr() == info }
    {
        let callback = unsafe { &mut *argv.add(9) };
        *callback = std::ptr::without_provenance_mut(callback.addr() | POSITION_CALLBACKS as usize);
    }
    HOOK_CALL_ORIGINAL
}

unsafe extern "C" fn capture_duration(
    argc: i32,
    argv: *mut *mut c_void,
    _types: *mut TypeDefinitionHandle,
    _return_address: u64,
) -> i32 {
    if argc >= 2
        && !argv.is_null()
        && let Some(capture) = CAPTURE.get()
        && let Some(pointer) = std::ptr::NonNull::new(unsafe { *argv.add(1) })
    {
        let info = Object::from_addr(pointer.as_ptr().expose_provenance());
        if let (Some(id), Some(ms)) = (
            capture.api.integer(capture.playing_id, info),
            capture.api.float(capture.duration, info),
        ) && valid_id(id as u32)
            && ms.is_finite()
            && ms >= 1.0
        {
            DURATIONS[id as usize % DURATIONS.len()].store(
                (u64::from(id as u32) << 32) | u64::from(ms.round() as u32),
                Ordering::Relaxed,
            );
        }
    }
    HOOK_CALL_ORIGINAL
}

pub(super) struct Voice {
    pub id: u32,
    emitter: u64,
    event: u32,
    targets: &'static TransportTargets,
}

pub(super) fn voice(api: Api, owner: Object, request: u32) -> Option<Voice> {
    let targets = TRANSPORT.get()?.as_ref()?;
    let requests = api.read_static_object(targets.requests)?;
    if !api.boolean_with_i32(targets.contains, requests, request as i32)? {
        return None;
    }
    let info = api.object_with_u32(targets.item, requests, request)?;
    if api.object_field(targets.container, info)? != owner {
        return None;
    }
    let id = api.i32_field(targets.playing_id, info)? as u32;
    if !valid_id(id) {
        return None;
    }
    let event = unsafe { (targets.get_event)(id) };
    valid_id(event).then_some(Voice {
        id,
        emitter: api.u64_field(targets.emitter, info)?,
        event,
        targets,
    })
}

impl Voice {
    fn position(&self) -> Option<u32> {
        let mut ms = -1;
        let result = unsafe { (self.targets.get_position)(self.id, &mut ms, false) };
        (result == AK_SUCCESS && ms >= 0).then_some(ms as u32)
    }

    fn duration(&self) -> Option<u32> {
        let sample = DURATIONS[self.id as usize % DURATIONS.len()].load(Ordering::Relaxed);
        ((sample >> 32) as u32 == self.id).then_some(sample as u32)
    }

    pub fn transport(&self, paused: bool) -> EventTransport {
        EventTransport {
            playing_id: Some(self.id),
            paused,
            position_ms: self.position(),
            duration_ms: self.duration(),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let action = if paused { AK_PAUSE } else { AK_RESUME };
        unsafe { (self.targets.execute_action)(action, self.id, 0, AK_LINEAR) };
    }

    pub fn seek(&self, milliseconds: u32) -> Result<(), &'static str> {
        self.position()
            .ok_or("This preview has no playback position.")?;
        let position = self.duration().map_or(milliseconds, |duration| {
            milliseconds.min(duration.saturating_sub(1))
        });
        let position = i32::try_from(position).map_err(|_| "Seek position is out of range.")?;
        let result =
            unsafe { (self.targets.seek)(self.event, self.emitter, position, false, self.id) };
        if result == AK_SUCCESS {
            Ok(())
        } else {
            Err("The audio engine declined the seek.")
        }
    }
}
