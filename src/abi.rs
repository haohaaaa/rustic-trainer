use std::ffi::{CStr, CString, c_void};
use std::mem::size_of;
use std::num::NonZeroUsize;
use std::ptr;
use std::ptr::NonNull;
use std::sync::Mutex;

use crate::bindings::{
    REFPostHookFn, REFPreHookFn, REFRAMEWORK_ERROR_NONE, REFRAMEWORK_HOOK_CALL_ORIGINAL,
    REFRAMEWORK_HOOK_SKIP_ORIGINAL, REFRAMEWORK_RENDERER_D3D12, REFrameworkManagedObject,
    REFrameworkManagedObjectHandle, REFrameworkPluginFunctions, REFrameworkRendererData,
    REFrameworkResource, REFrameworkResourceManager, REFrameworkResult, REFrameworkSDKFunctions,
    REFrameworkTDB, REFrameworkTDBField, REFrameworkTDBHandle, REFrameworkTDBMethod,
    REFrameworkTDBTypeDefinition,
};
pub use crate::bindings::{
    REFrameworkPluginInitializeParam as Initialize,
    REFrameworkTypeDefinitionHandle as TypeDefinitionHandle,
};

pub const HOOK_CALL_ORIGINAL: i32 = REFRAMEWORK_HOOK_CALL_ORIGINAL as i32;
pub const HOOK_SKIP_ORIGINAL: i32 = REFRAMEWORK_HOOK_SKIP_ORIGINAL as i32;

static REGISTERED_HOOKS: Mutex<Vec<(Method, u32)>> = Mutex::new(Vec::new());

// InvokeRet contains 128 bytes of result data followed by an exception byte.
// Give the buffer native pointer alignment for writes through the C ABI.
#[repr(C, align(8))]
struct InvokeRet([u8; 129]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, align(16))]
pub(crate) struct GameGuid(pub [u8; 16]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object(REFrameworkManagedObjectHandle);

impl Object {
    pub(crate) fn from_addr(addr: usize) -> Self {
        Self(ptr::with_exposed_provenance_mut(addr))
    }
}

pub struct RetainedObject {
    api: Api,
    handle: NonZeroUsize,
}

impl RetainedObject {
    pub fn get(&self) -> Object {
        Object(ptr::with_exposed_provenance_mut(self.handle.get()))
    }
}

impl Drop for RetainedObject {
    fn drop(&mut self) {
        // Only the game callback owns and advances the retained object.
        if let Some(release) = unsafe { (*self.api.objects).release } {
            unsafe { release(self.get().0) };
        }
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct RayValue(pub [u8; 32]);

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z, w: 0.0 }
    }
}

#[derive(Clone, Copy)]
pub struct Method {
    // These TDB metadata handles remain valid for the lifetime of this process.
    handle: NonZeroUsize,
    declaring_type: NonZeroUsize,
    parameters: u32,
    is_static: bool,
}

#[derive(Clone, Copy)]
pub struct Field {
    handle: NonZeroUsize,
    declaring_type: NonZeroUsize,
}

#[derive(Clone, Copy)]
pub struct StaticObjectField(Field);

#[derive(Clone, Copy)]
pub struct Api {
    plugin: *const REFrameworkPluginFunctions,
    renderer: *const REFrameworkRendererData,
    sdk: *const REFrameworkSDKFunctions,
    tdb: *const REFrameworkTDB,
    types: *const REFrameworkTDBTypeDefinition,
    methods: *const REFrameworkTDBMethod,
    fields: *const REFrameworkTDBField,
    objects: *const REFrameworkManagedObject,
    resource_manager: *const REFrameworkResourceManager,
    resource: *const REFrameworkResource,
}

pub struct D3D12RendererPointers {
    pub device: *mut c_void,
    pub swapchain: *mut c_void,
    pub command_queue: *mut c_void,
}

// The host owns immutable, process-lifetime tables. Game object methods remain
// confined to the game callback; the bridge thread only calls the host logger.
// Raw pointers let us access individual slots on hosts with shorter tables.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

impl Api {
    // The plugin loader owns the structures and function tables for the process lifetime.
    pub unsafe fn from_host(param: *const Initialize) -> Option<Self> {
        let param = unsafe { param.as_ref()? };
        let version = unsafe { param.version.as_ref()? };
        if version.major != 1
            || version.minor < 3
            || version.game_name.is_null()
            || unsafe { CStr::from_ptr(version.game_name) } != c"RE4"
        {
            return None;
        }

        let sdk = param.sdk;
        if sdk.is_null() {
            return None;
        }
        let api = unsafe {
            Self {
                plugin: param.functions,
                renderer: param.renderer_data,
                sdk: (*sdk).functions,
                tdb: (*sdk).tdb,
                types: (*sdk).type_definition,
                methods: (*sdk).method,
                fields: (*sdk).field,
                objects: (*sdk).managed_object,
                resource_manager: (*sdk).resource_manager,
                resource: (*sdk).resource,
            }
        };
        if api.plugin.is_null()
            || api.renderer.is_null()
            || api.sdk.is_null()
            || api.tdb.is_null()
            || api.types.is_null()
            || api.methods.is_null()
            || api.objects.is_null()
        {
            return None;
        }
        Some(api)
    }

    pub fn is_drawing_ui(self) -> bool {
        unsafe {
            (*self.plugin)
                .is_drawing_ui
                .is_some_and(|drawing| drawing())
        }
    }

    pub fn d3d12_renderer(self) -> Option<D3D12RendererPointers> {
        let data = unsafe { self.renderer.as_ref()? };
        if data.renderer_type != REFRAMEWORK_RENDERER_D3D12 as i32
            || data.device.is_null()
            || data.swapchain.is_null()
            || data.command_queue.is_null()
        {
            return None;
        }
        Some(D3D12RendererPointers {
            device: data.device,
            swapchain: data.swapchain,
            command_queue: data.command_queue,
        })
    }

    pub fn log(self, message: &CStr) {
        crate::debug::forward_info(&message.to_string_lossy(), || {
            if let Some(log) = unsafe { (*self.plugin).log_info } {
                unsafe { log(c"[Rustic Trainer] %s".as_ptr(), message.as_ptr()) };
            }
        });
    }

    pub fn log_str(self, message: &str) {
        if let Ok(cstr) = CString::new(message.replace('\0', " ")) {
            self.log(&cstr);
        }
    }

    fn database(self) -> Option<REFrameworkTDBHandle> {
        let database = unsafe { ((*self.sdk).get_tdb?)() };
        (!database.is_null()).then_some(database)
    }

    pub fn game_thread_ready(self) -> bool {
        let has_context = unsafe {
            (*self.sdk)
                .get_vm_context
                .is_some_and(|context| !context().is_null())
        };
        has_context && self.database().is_some()
    }

    pub fn singleton(self, name: &CStr) -> Option<Object> {
        Object::from_handle(unsafe { ((*self.sdk).get_managed_singleton?)(name.as_ptr()) })
    }

    pub fn type_name(self, object: Object) -> Option<String> {
        let get_ty = unsafe { (*self.objects).get_type_definition? };
        let get_name = unsafe { (*self.types).get_name? };
        let ty = unsafe { get_ty(object.0) };
        if ty.is_null() {
            return None;
        }
        let name_ptr = unsafe { get_name(ty) };
        if name_ptr.is_null() {
            return None;
        }
        Some(
            unsafe { CStr::from_ptr(name_ptr) }
                .to_string_lossy()
                .into_owned(),
        )
    }

    pub fn create_managed_string(self, text: &CStr) -> Option<Object> {
        Object::from_handle(unsafe { ((*self.sdk).create_managed_string_normal?)(text.as_ptr()) })
    }

    pub fn runtime_type(self, type_name: &CStr) -> Option<Object> {
        let database = self.database()?;
        let ty = unsafe { ((*self.tdb).find_type?)(database, type_name.as_ptr()) };
        if ty.is_null() {
            return None;
        }
        Object::from_handle(unsafe { ((*self.types).get_runtime_type?)(ty) })
    }

    pub fn create_instance(self, type_name: &CStr) -> Option<Object> {
        let database = self.database()?;
        let ty = unsafe { ((*self.tdb).find_type?)(database, type_name.as_ptr()) };
        if ty.is_null() {
            return None;
        }
        Object::from_handle(unsafe { ((*self.types).create_instance?)(ty, 0) })
    }

    pub fn create_managed_array(self, element_type: &CStr, size: u32) -> Option<Object> {
        let runtime_ty = self.runtime_type(element_type)?;
        let create = self
            .static_method(
                c"System.Array",
                c"CreateInstance(System.Type, System.Int32)",
                c"System.Array",
                2,
            )
            .ok()?;
        let mut args = [
            runtime_ty.0.cast(),
            ptr::without_provenance_mut(size as i32 as isize as usize),
        ];
        Self::read_object(self.invoke_static(create, &mut args)?)
    }

    pub fn retain(self, object: Object) -> Option<RetainedObject> {
        let handle = NonZeroUsize::new(object.0.expose_provenance())?;
        unsafe {
            (*self.objects).release?;
            ((*self.objects).add_ref?)(object.0);
        }
        Some(RetainedObject { api: self, handle })
    }

    pub fn resource_manager_object(self) -> Option<Object> {
        let manager = unsafe { ((*self.sdk).get_resource_manager?)() };
        Object::from_handle(manager.cast())
    }

    pub fn create_resource_holder(
        self,
        resource_type: &CStr,
        path: &CStr,
        holder_type: &CStr,
    ) -> Option<RetainedObject> {
        if self.resource_manager.is_null() || self.resource.is_null() {
            return None;
        }
        let manager = unsafe { ((*self.sdk).get_resource_manager?)() };
        if manager.is_null() {
            return None;
        }
        let resource = unsafe {
            ((*self.resource_manager).create_resource?)(
                manager,
                resource_type.as_ptr(),
                path.as_ptr(),
            )
        };
        if resource.is_null() {
            return None;
        }
        let holder = Object::from_handle(unsafe {
            ((*self.resource).create_holder?)(resource, holder_type.as_ptr())
        })?;
        self.retain(holder)
    }

    pub fn method(
        self,
        type_name: &CStr,
        name: &'static CStr,
        return_type: &CStr,
        parameters: u32,
    ) -> Result<Method, &'static CStr> {
        self.find_method(type_name, name, return_type, parameters, false)
    }

    pub fn method_any_return(
        self,
        type_name: &CStr,
        name: &CStr,
        parameters: u32,
    ) -> Option<Method> {
        let database = self.database()?;
        let handle =
            unsafe { ((*self.tdb).find_method?)(database, type_name.as_ptr(), name.as_ptr()) };
        let handle_id = NonZeroUsize::new(handle.expose_provenance())?;
        if unsafe {
            ((*self.methods).get_num_params?)(handle) != parameters
                || ((*self.methods).is_static?)(handle)
        } {
            return None;
        }
        let declaring_type = unsafe { ((*self.methods).get_declaring_type?)(handle) };
        Some(Method {
            handle: handle_id,
            declaring_type: NonZeroUsize::new(declaring_type.expose_provenance())?,
            parameters,
            is_static: false,
        })
    }

    pub fn static_method(
        self,
        type_name: &CStr,
        name: &'static CStr,
        return_type: &CStr,
        parameters: u32,
    ) -> Result<Method, &'static CStr> {
        self.find_method(type_name, name, return_type, parameters, true)
    }

    fn find_method(
        self,
        type_name: &CStr,
        name: &'static CStr,
        return_type: &CStr,
        parameters: u32,
        expect_static: bool,
    ) -> Result<Method, &'static CStr> {
        let database = self.database().ok_or(name)?;
        let handle = unsafe {
            ((*self.tdb).find_method.ok_or(name)?)(database, type_name.as_ptr(), name.as_ptr())
        };
        let handle_id = NonZeroUsize::new(handle.expose_provenance()).ok_or(name)?;
        let expected_return =
            unsafe { ((*self.tdb).find_type.ok_or(name)?)(database, return_type.as_ptr()) };
        if expected_return.is_null()
            || unsafe {
                ((*self.methods).get_return_type.ok_or(name)?)(handle) != expected_return
                    || ((*self.methods).get_num_params.ok_or(name)?)(handle) != parameters
                    || ((*self.methods).is_static.ok_or(name)?)(handle) != expect_static
            }
        {
            return Err(name);
        }
        let declaring_type = unsafe { ((*self.methods).get_declaring_type.ok_or(name)?)(handle) };
        Ok(Method {
            handle: handle_id,
            declaring_type: NonZeroUsize::new(declaring_type.expose_provenance()).ok_or(name)?,
            parameters,
            is_static: expect_static,
        })
    }

    pub fn add_hook(
        self,
        method: Method,
        pre_hook: REFPreHookFn,
        post_hook: REFPostHookFn,
        ignore_jmp: bool,
    ) -> Option<u32> {
        let hook_fn = unsafe { (*self.sdk).add_hook? };
        let mut registered = REGISTERED_HOOKS.lock().ok()?;
        let id = unsafe {
            hook_fn(
                ptr::with_exposed_provenance_mut(method.handle.get()),
                pre_hook,
                post_hook,
                ignore_jmp,
            )
        };
        if id == 0 {
            return None;
        }
        registered.push((method, id));
        Some(id)
    }

    pub fn can_remove_hooks(self) -> bool {
        unsafe { (*self.sdk).remove_hook.is_some() }
    }

    pub fn remove_registered_hooks(self) {
        let remove = unsafe { (*self.sdk).remove_hook }.expect("validated remove_hook");
        let registered = std::mem::take(&mut *REGISTERED_HOOKS.lock().expect("hook registry"));
        for (method, id) in registered.into_iter().rev() {
            // REFramework takes the method hook's exclusive lock before removing its callback.
            unsafe { remove(ptr::with_exposed_provenance_mut(method.handle.get()), id) };
        }
    }

    pub fn field(self, type_name: &CStr, name: &CStr, field_type: &CStr) -> Option<Field> {
        self.find_field(type_name, name, field_type, false)
    }

    pub fn static_object_field(
        self,
        type_name: &CStr,
        name: &CStr,
        field_type: &CStr,
    ) -> Option<StaticObjectField> {
        self.find_field(type_name, name, field_type, true)
            .map(StaticObjectField)
    }

    fn find_field(
        self,
        type_name: &CStr,
        name: &CStr,
        field_type: &CStr,
        expect_static: bool,
    ) -> Option<Field> {
        if self.fields.is_null() {
            return None;
        }
        let database = self.database()?;
        let handle =
            unsafe { ((*self.tdb).find_field?)(database, type_name.as_ptr(), name.as_ptr()) };
        let handle_id = NonZeroUsize::new(handle.expose_provenance())?;
        let expected_type = unsafe { ((*self.tdb).find_type?)(database, field_type.as_ptr()) };
        let fields = unsafe { &*self.fields };
        if expected_type.is_null()
            || unsafe {
                (fields.get_type?)(handle) != expected_type
                    || (fields.is_static?)(handle) != expect_static
                    || (fields.is_literal?)(handle)
            }
        {
            return None;
        }
        let declaring_type = unsafe { (fields.get_declaring_type?)(handle) };
        Some(Field {
            handle: handle_id,
            declaring_type: NonZeroUsize::new(declaring_type.expose_provenance())?,
        })
    }

    fn is_instance_of(self, object: Object, declaring_type: NonZeroUsize) -> bool {
        let Some(get_type) = (unsafe { (*self.objects).get_type_definition }) else {
            return false;
        };
        let actual = unsafe { get_type(object.0) };
        let declared = ptr::with_exposed_provenance_mut(declaring_type.get());
        if actual.is_null() {
            return false;
        }
        if actual == declared {
            return true;
        }
        unsafe { ((*self.types).is_derived_from).is_some_and(|derived| derived(actual, declared)) }
    }

    fn invoke(self, method: Method, object: Object, args: &mut [*mut c_void]) -> Option<InvokeRet> {
        if method.is_static || !self.is_instance_of(object, method.declaring_type) {
            return None;
        }
        self.invoke_raw(method, object.0.cast(), args)
    }

    fn invoke_static(self, method: Method, args: &mut [*mut c_void]) -> Option<InvokeRet> {
        if !method.is_static {
            return None;
        }
        self.invoke_raw(method, ptr::null_mut(), args)
    }

    fn invoke_raw(
        self,
        method: Method,
        object_ptr: *mut c_void,
        args: &mut [*mut c_void],
    ) -> Option<InvokeRet> {
        if args.len() as u32 != method.parameters {
            return None;
        }

        let mut result = InvokeRet([0; 129]);
        let status = unsafe {
            ((*self.methods).invoke?)(
                ptr::with_exposed_provenance_mut(method.handle.get()),
                object_ptr,
                args.as_mut_ptr(),
                size_of_val(args) as u32,
                ptr::from_mut(&mut result).cast(),
                size_of::<InvokeRet>() as u32,
            )
        };
        (status == REFRAMEWORK_ERROR_NONE as REFrameworkResult && result.0[128] == 0)
            .then_some(result)
    }

    fn read_object(result: InvokeRet) -> Option<Object> {
        // This method was resolved with a managed reference return type.
        Object::from_handle(unsafe {
            result
                .0
                .as_ptr()
                .cast::<REFrameworkManagedObjectHandle>()
                .read_unaligned()
        })
    }

    fn read_f32_invoke_ret(result: InvokeRet) -> f32 {
        // REFramework's VM invoke wrapper converts System.Single returns into 64-bit doubles.
        let mut bytes = [0; size_of::<f64>()];
        result.copy_prefix(&mut bytes);
        f64::from_ne_bytes(bytes) as f32
    }

    pub fn object(self, method: Method, object: Object) -> Option<Object> {
        Self::read_object(self.invoke(method, object, &mut [])?)
    }

    pub fn object_with_i32(self, method: Method, object: Object, value: i32) -> Option<Object> {
        let mut args = [ptr::without_provenance_mut(value as isize as usize)];
        Self::read_object(self.invoke(method, object, &mut args)?)
    }

    pub fn try_get_object_with_u32(
        self,
        method: Method,
        object: Object,
        key: u32,
    ) -> Option<Object> {
        let mut value: REFrameworkManagedObjectHandle = ptr::null_mut();
        let mut args = [
            ptr::without_provenance_mut(key as usize),
            ptr::from_mut(&mut value).cast(),
        ];
        let result = self.invoke(method, object, &mut args)?;
        (result.0[0] != 0)
            .then(|| Object::from_handle(value))
            .flatten()
    }

    pub fn object_with_object(self, method: Method, object: Object, arg: Object) -> Option<Object> {
        let mut args = [arg.0.cast()];
        Self::read_object(self.invoke(method, object, &mut args)?)
    }

    pub fn object_with_guid_object(
        self,
        method: Method,
        object: Object,
        mut id: GameGuid,
        arg: Object,
    ) -> Option<Object> {
        let mut args = [ptr::from_mut(&mut id).cast(), arg.0.cast()];
        Self::read_object(self.invoke(method, object, &mut args)?)
    }

    pub fn u32_with_object(self, method: Method, object: Object, arg: Object) -> Option<u32> {
        let mut args = [arg.0.cast()];
        let result = self.invoke(method, object, &mut args)?;
        let mut bytes = [0; size_of::<u32>()];
        result.copy_prefix(&mut bytes);
        Some(u32::from_ne_bytes(bytes))
    }

    pub fn static_object(self, method: Method) -> Option<Object> {
        Self::read_object(self.invoke_static(method, &mut [])?)
    }

    pub fn static_object_with_guid(self, method: Method, mut id: GameGuid) -> Option<Object> {
        let mut args = [ptr::from_mut(&mut id).cast()];
        Self::read_object(self.invoke_static(method, &mut args)?)
    }

    pub fn static_boolean(self, method: Method) -> Option<bool> {
        Some(self.invoke_static(method, &mut [])?.0[0] != 0)
    }

    pub fn static_object_with_object(self, method: Method, arg: Object) -> Option<Object> {
        let mut args = [arg.0.cast()];
        Self::read_object(self.invoke_static(method, &mut args)?)
    }

    pub fn call_static_object(self, method: Method, arg: Object) -> Option<()> {
        let mut args = [arg.0.cast()];
        self.invoke_static(method, &mut args).map(|_| ())
    }

    pub fn call_static_object_pair(
        self,
        method: Method,
        first: Object,
        second: Object,
    ) -> Option<()> {
        let mut args = [first.0.cast(), second.0.cast()];
        self.invoke_static(method, &mut args).map(|_| ())
    }

    pub fn call_static_object_u32_u32(
        self,
        method: Method,
        object: Object,
        first: u32,
        second: u32,
    ) -> Option<()> {
        let mut args = [
            object.0.cast(),
            ptr::without_provenance_mut(first as usize),
            ptr::without_provenance_mut(second as usize),
        ];
        self.invoke_static(method, &mut args).map(|_| ())
    }

    pub fn call_void(self, method: Method, object: Object) -> Option<()> {
        self.invoke(method, object, &mut []).map(|_| ())
    }

    pub fn call_object(self, method: Method, object: Object, arg: Object) -> Option<()> {
        let mut args = [arg.0.cast()];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_object_i32_i32(
        self,
        method: Method,
        object: Object,
        arg: Object,
        first: i32,
        second: i32,
    ) -> Option<()> {
        let mut args = [
            arg.0.cast(),
            ptr::without_provenance_mut(first as isize as usize),
            ptr::without_provenance_mut(second as isize as usize),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn request_costume_change(
        self,
        method: Method,
        manager: Object,
        context: Object,
        preset: u32,
    ) -> Option<()> {
        let mut args = [
            context.0.cast(),
            ptr::without_provenance_mut(preset as usize),
            ptr::null_mut(),
        ];
        self.invoke(method, manager, &mut args).map(|_| ())
    }

    pub fn request_character_spawn(
        self,
        method: Method,
        manager: Object,
        id: Object,
        kind: u32,
        purpose: u32,
        costume: u32,
    ) -> Option<()> {
        let mut args = [
            id.0.cast(),
            id.0.cast(),
            ptr::without_provenance_mut(kind as usize),
            ptr::without_provenance_mut(purpose as usize),
            ptr::without_provenance_mut(costume as usize),
        ];
        self.invoke(method, manager, &mut args).map(|_| ())
    }

    pub fn request_character_part(
        self,
        method: Method,
        manager: Object,
        id: Object,
        kind: u32,
        purpose: u32,
        has_callback: bool,
    ) -> Option<i32> {
        let mut args = [
            id.0.cast(),
            ptr::without_provenance_mut(kind as usize),
            ptr::without_provenance_mut(purpose as usize),
            ptr::null_mut(),
        ];
        let count = if has_callback { 4 } else { 3 };
        let result = self.invoke(method, manager, &mut args[..count])?;
        let mut bytes = [0; size_of::<i32>()];
        result.copy_prefix(&mut bytes);
        let request = i32::from_ne_bytes(bytes);
        (request >= 0).then_some(request)
    }

    pub fn integer_at(self, method: Method, object: Object, index: i32) -> Option<i32> {
        let mut args = [ptr::without_provenance_mut(index as isize as usize)];
        let result = self.invoke(method, object, &mut args)?;
        let mut bytes = [0; size_of::<i32>()];
        result.copy_prefix(&mut bytes);
        Some(i32::from_ne_bytes(bytes))
    }

    pub fn call_i32_bool(self, method: Method, object: Object, a: i32, b: bool) -> Option<()> {
        let mut args = [
            ptr::without_provenance_mut(a as isize as usize),
            ptr::without_provenance_mut(usize::from(b)),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_i32_i32(self, method: Method, object: Object, a: i32, b: i32) -> Option<()> {
        let mut args = [
            ptr::without_provenance_mut(a as isize as usize),
            ptr::without_provenance_mut(b as isize as usize),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_i32_object(self, method: Method, object: Object, a: i32, b: Object) -> Option<()> {
        let mut args = [ptr::without_provenance_mut(a as isize as usize), b.0.cast()];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_u32(self, method: Method, object: Object, value: u32) -> Option<()> {
        let mut args = [ptr::without_provenance_mut(value as usize)];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_object_object(
        self,
        method: Method,
        object: Object,
        a: Object,
        b: Object,
    ) -> Option<()> {
        let mut args = [a.0.cast(), b.0.cast()];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_u32_object(self, method: Method, object: Object, a: u32, b: Object) -> Option<()> {
        let mut args = [ptr::without_provenance_mut(a as usize), b.0.cast()];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_skip_timeline(self, method: Method, object: Object, flow_no: i32) -> Option<bool> {
        let mut args = [
            object.0.cast(),
            ptr::without_provenance_mut(flow_no as isize as usize),
            ptr::null_mut(),
            ptr::null_mut(),
        ];
        let result = self.invoke(method, object, &mut args)?;
        Some(result.0[0] != 0)
    }

    pub fn vec3(self, method: Method, object: Object) -> Option<Vec3> {
        let result = self.invoke(method, object, &mut [])?;
        let mut bytes = [0u8; size_of::<Vec3>()];
        result.copy_prefix(&mut bytes);
        let x = f32::from_ne_bytes(bytes[0..4].try_into().ok()?);
        let y = f32::from_ne_bytes(bytes[4..8].try_into().ok()?);
        let z = f32::from_ne_bytes(bytes[8..12].try_into().ok()?);
        let w = f32::from_ne_bytes(bytes[12..16].try_into().ok()?);
        (x.is_finite() && y.is_finite() && z.is_finite()).then_some(Vec3 { x, y, z, w })
    }

    pub fn ray_contact_position(
        self,
        method: Method,
        object: Object,
        index: u32,
    ) -> Option<[f32; 3]> {
        self.ray_contact_surface(method, object, index)
            .map(|(position, _)| position)
    }

    pub fn ray_contact_surface(
        self,
        method: Method,
        object: Object,
        index: u32,
    ) -> Option<([f32; 3], f32)> {
        let mut args = [ptr::without_provenance_mut(index as usize)];
        let result = self.invoke(method, object, &mut args)?;
        // The unboxed ContactPoint starts with Position, then Normal at byte 16.
        let mut bytes = [0u8; 24];
        result.copy_prefix(&mut bytes);
        let (floats, _) = bytes.as_chunks::<4>();
        let position = [floats[0], floats[1], floats[2]].map(f32::from_ne_bytes);
        let normal_y = f32::from_ne_bytes(floats[5]);
        position
            .iter()
            .all(|v| v.is_finite())
            .then_some((position, normal_y))
    }

    pub fn set_vec3(self, method: Method, object: Object, mut value: Vec3) -> Option<()> {
        let mut args = [ptr::from_mut(&mut value).cast()];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_vec3_quat(
        self,
        method: Method,
        object: Object,
        mut pos: Vec3,
        mut rot: Vec3,
    ) -> Option<()> {
        let mut args = [
            ptr::from_mut(&mut pos).cast(),
            ptr::from_mut(&mut rot).cast(),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_vec3_quat_bool(
        self,
        method: Method,
        object: Object,
        mut pos: Vec3,
        mut rot: Vec3,
        flag: bool,
    ) -> Option<()> {
        let mut args = [
            ptr::from_mut(&mut pos).cast(),
            ptr::from_mut(&mut rot).cast(),
            ptr::without_provenance_mut(usize::from(flag)),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn mat4(self, method: Method, object: Object) -> Option<[f32; 16]> {
        let result = self.invoke(method, object, &mut [])?;
        let mut bytes = [0u8; size_of::<[f32; 16]>()];
        result.copy_prefix(&mut bytes);
        let mut out = [0.0f32; 16];
        let (chunks, _) = bytes.as_chunks::<4>();
        for (slot, chunk) in out.iter_mut().zip(chunks) {
            let val = f32::from_ne_bytes(*chunk);
            if !val.is_finite() {
                return None;
            }
            *slot = val;
        }
        Some(out)
    }

    pub fn boolean(self, method: Method, object: Object) -> Option<bool> {
        let result = self.invoke(method, object, &mut [])?;
        Some(result.0[0] != 0)
    }

    pub fn boolean_with_i32(self, method: Method, object: Object, value: i32) -> Option<bool> {
        let mut args = [ptr::without_provenance_mut(value as isize as usize)];
        Some(self.invoke(method, object, &mut args)?.0[0] != 0)
    }

    pub fn boolean_with_object(self, method: Method, object: Object, arg: Object) -> Option<bool> {
        let mut args = [arg.0.cast()];
        let result = self.invoke(method, object, &mut args)?;
        Some(result.0[0] != 0)
    }

    pub fn boolean_with_object_pair(
        self,
        method: Method,
        object: Object,
        a: Object,
        b: Object,
    ) -> Option<bool> {
        let mut args = [a.0.cast(), b.0.cast()];
        Some(self.invoke(method, object, &mut args)?.0[0] != 0)
    }

    pub fn ray_value(self, method: Method, object: Object) -> Option<RayValue> {
        let result = self.invoke(method, object, &mut [])?;
        let mut ray = RayValue([0; 32]);
        result.copy_prefix(&mut ray.0);
        Some(ray)
    }

    pub fn bounds(self, method: Method, object: Object) -> Option<[f32; 8]> {
        let result = self.invoke(method, object, &mut [])?;
        let mut bytes = [0u8; 32];
        result.copy_prefix(&mut bytes);
        let mut values = [0f32; 8];
        let (chunks, _) = bytes.as_chunks::<4>();
        for (value, chunk) in values.iter_mut().zip(chunks) {
            *value = f32::from_ne_bytes(*chunk);
            if !value.is_finite() {
                return None;
            }
        }
        Some(values)
    }

    pub fn mesh_cast_ray(
        self,
        method: Method,
        object: Object,
        result: Object,
        mut ray: RayValue,
        length: f32,
    ) -> Option<bool> {
        let mut args = [
            result.0.cast(),
            ptr::from_mut(&mut ray).cast(),
            ptr::without_provenance_mut((length as f64).to_bits() as usize),
        ];
        Some(self.invoke(method, object, &mut args)?.0[0] != 0)
    }

    pub fn matrix_with_object_pair(
        self,
        method: Method,
        object: Object,
        a: Object,
        b: Object,
    ) -> Option<[f32; 16]> {
        let mut args = [a.0.cast(), b.0.cast()];
        let result = self.invoke(method, object, &mut args)?;
        let mut bytes = [0u8; 64];
        result.copy_prefix(&mut bytes);
        let mut matrix = [0f32; 16];
        let (chunks, _) = bytes.as_chunks::<4>();
        for (value, chunk) in matrix.iter_mut().zip(chunks) {
            *value = f32::from_ne_bytes(*chunk);
            if !value.is_finite() {
                return None;
            }
        }
        Some(matrix)
    }

    pub fn boolean_with_u64(self, method: Method, object: Object, index: u64) -> Option<bool> {
        let mut args = [ptr::without_provenance_mut(index as usize)];
        let result = self.invoke(method, object, &mut args)?;
        Some(result.0[0] != 0)
    }

    pub fn boolean_with_two_u32(
        self,
        method: Method,
        object: Object,
        a: u32,
        b: u32,
    ) -> Option<bool> {
        let mut args = [
            ptr::without_provenance_mut(a as usize),
            ptr::without_provenance_mut(b as usize),
        ];
        let result = self.invoke(method, object, &mut args)?;
        Some(result.0[0] != 0)
    }

    pub fn call_void_u32_bool(
        self,
        method: Method,
        object: Object,
        value: u32,
        flag: bool,
    ) -> Option<()> {
        let mut args = [
            ptr::without_provenance_mut(value as usize),
            ptr::without_provenance_mut(usize::from(flag)),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn u32_with_bool(self, method: Method, object: Object, value: bool) -> Option<u32> {
        let mut args = [ptr::without_provenance_mut(usize::from(value))];
        let result = self.invoke(method, object, &mut args)?;
        Some(u32::from_ne_bytes(result.0[..4].try_into().ok()?))
    }

    pub fn call_void_i32_u32_u32_f32(
        self,
        method: Method,
        object: Object,
        a: i32,
        b: u32,
        c: u32,
        d: f32,
    ) -> Option<()> {
        let mut args = [
            ptr::without_provenance_mut(a as isize as usize),
            ptr::without_provenance_mut(b as usize),
            ptr::without_provenance_mut(c as usize),
            ptr::without_provenance_mut((d as f64).to_bits() as usize),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_void_u32_u32_f32(
        self,
        method: Method,
        object: Object,
        a: u32,
        b: u32,
        c: f32,
    ) -> Option<()> {
        let mut args = [
            ptr::without_provenance_mut(a as usize),
            ptr::without_provenance_mut(b as usize),
            ptr::without_provenance_mut((c as f64).to_bits() as usize),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn u32_with_u32(self, method: Method, object: Object, value: u32) -> Option<u32> {
        let mut args = [ptr::without_provenance_mut(value as usize)];
        let result = self.invoke(method, object, &mut args)?;
        Some(u32::from_ne_bytes(result.0[..4].try_into().ok()?))
    }

    pub fn object_with_u32(self, method: Method, object: Object, value: u32) -> Option<Object> {
        let mut args = [ptr::without_provenance_mut(value as usize)];
        Self::read_object(self.invoke(method, object, &mut args)?)
    }

    pub fn boolean_with_u32_u32_object(
        self,
        method: Method,
        object: Object,
        a: u32,
        b: u32,
        c: Object,
    ) -> Option<bool> {
        let mut args = [
            ptr::without_provenance_mut(a as usize),
            ptr::without_provenance_mut(b as usize),
            c.0.cast(),
        ];
        let result = self.invoke(method, object, &mut args)?;
        Some(result.0[0] != 0)
    }

    pub fn byte_with_u64(self, method: Method, object: Object, index: u64) -> Option<u8> {
        let mut args = [ptr::without_provenance_mut(index as usize)];
        Some(self.invoke(method, object, &mut args)?.0[0])
    }

    pub fn string_value(self, length: Method, char_at: Method, object: Object) -> Option<String> {
        let length = self.integer(length, object)?;
        if length <= 0 {
            return None;
        }
        let chars = (0..length.min(96))
            .map(|index| {
                let mut args = [ptr::without_provenance_mut(index as usize)];
                let result = self.invoke(char_at, object, &mut args)?;
                Some(u16::from_ne_bytes([result.0[0], result.0[1]]))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(String::from_utf16_lossy(&chars))
    }

    pub fn string_starts_with_ascii_ci(
        self,
        length: Method,
        char_at: Method,
        object: Object,
        prefix: &[u8],
    ) -> bool {
        let Some(length) = self.integer(length, object) else {
            return false;
        };
        if length < prefix.len() as i32 {
            return false;
        }
        for (index, &expected) in prefix.iter().enumerate() {
            let mut args = [ptr::without_provenance_mut(index)];
            let Some(result) = self.invoke(char_at, object, &mut args) else {
                return false;
            };
            let code_unit = u16::from_ne_bytes([result.0[0], result.0[1]]);
            if code_unit > 0x7f || !(code_unit as u8).eq_ignore_ascii_case(&expected) {
                return false;
            }
        }
        true
    }

    pub fn call_u64_bool(
        self,
        method: Method,
        object: Object,
        index: u64,
        value: bool,
    ) -> Option<()> {
        let mut args = [
            ptr::without_provenance_mut(index as usize),
            ptr::without_provenance_mut(usize::from(value)),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_object_bool(
        self,
        method: Method,
        object: Object,
        arg0: Object,
        arg1: bool,
    ) -> Option<()> {
        let mut args = [
            arg0.0.cast(),
            ptr::without_provenance_mut(usize::from(arg1)),
        ];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_generate_item(self, method: Method, item_id: i32, count: i32) -> Option<Object> {
        let mut args = [
            ptr::without_provenance_mut(item_id as isize as usize),
            ptr::without_provenance_mut(count as isize as usize),
            ptr::without_provenance_mut((-1isize) as usize),
            ptr::without_provenance_mut((-1isize) as usize),
            ptr::without_provenance_mut((-1isize) as usize),
            ptr::without_provenance_mut(0),
        ];
        Self::read_object(self.invoke_static(method, &mut args)?)
    }

    pub fn integer(self, method: Method, object: Object) -> Option<i32> {
        let result = self.invoke(method, object, &mut [])?;
        let mut bytes = [0; size_of::<i32>()];
        result.copy_prefix(&mut bytes);
        Some(i32::from_ne_bytes(bytes))
    }

    pub fn u64(self, method: Method, object: Object) -> Option<u64> {
        let result = self.invoke(method, object, &mut [])?;
        let mut bytes = [0; size_of::<u64>()];
        result.copy_prefix(&mut bytes);
        Some(u64::from_ne_bytes(bytes))
    }

    pub fn float(self, method: Method, object: Object) -> Option<f32> {
        self.invoke(method, object, &mut [])
            .map(Self::read_f32_invoke_ret)
    }

    pub fn set_bool(self, method: Method, object: Object, value: bool) -> Option<()> {
        let mut args = [ptr::without_provenance_mut(usize::from(value))];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn set_integer(self, method: Method, object: Object, value: i32) -> Option<()> {
        // REFramework passes primitive arguments as values in pointer-width slots.
        let mut args = [ptr::without_provenance_mut(value as isize as usize)];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn call_void_u32(self, method: Method, object: Object, value: u32) -> Option<()> {
        let mut args = [ptr::without_provenance_mut(value as usize)];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn set_u64(self, method: Method, object: Object, value: u64) -> Option<()> {
        let mut args = [ptr::without_provenance_mut(value as usize)];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn set_float(self, method: Method, object: Object, value: f32) -> Option<()> {
        // REFramework passes System.Single arguments to invoke() as f64 bit patterns.
        let mut args = [ptr::without_provenance_mut(
            (value as f64).to_bits() as usize
        )];
        self.invoke(method, object, &mut args).map(|_| ())
    }

    pub fn static_float(self, method: Method) -> Option<f32> {
        self.invoke_static(method, &mut [])
            .map(Self::read_f32_invoke_ret)
    }

    pub fn set_static_float(self, method: Method, value: f32) -> Option<()> {
        // REFramework passes System.Single arguments to invoke() as f64 bit patterns.
        let mut args = [ptr::without_provenance_mut(
            (value as f64).to_bits() as usize
        )];
        self.invoke_static(method, &mut args).map(|_| ())
    }

    pub fn field_offset_from_base(self, field: Field) -> Option<u32> {
        if self.fields.is_null() {
            return None;
        }
        let offset = unsafe {
            ((*self.fields).get_offset_from_base?)(ptr::with_exposed_provenance_mut(
                field.handle.get(),
            ))
        };
        (offset > 0).then_some(offset)
    }

    fn field_raw(self, field: Field, object: Object) -> Option<*mut c_void> {
        if self.fields.is_null() || !self.is_instance_of(object, field.declaring_type) {
            return None;
        }
        let raw = unsafe {
            ((*self.fields).get_data_raw?)(
                ptr::with_exposed_provenance_mut(field.handle.get()),
                object.0.cast(),
                false,
            )
        };
        (!raw.is_null()).then_some(raw)
    }

    pub fn object_field(self, field: Field, object: Object) -> Option<Object> {
        let raw = self.field_raw(field, object)?;
        Object::from_handle(unsafe {
            raw.cast::<REFrameworkManagedObjectHandle>()
                .read_unaligned()
        })
    }

    pub fn set_object_field(self, field: Field, object: Object, value: Object) -> Option<()> {
        let raw = self.field_raw(field, object)?;
        unsafe {
            raw.cast::<REFrameworkManagedObjectHandle>()
                .write_unaligned(value.0);
        }
        Some(())
    }

    pub fn read_static_object(self, field: StaticObjectField) -> Option<Object> {
        let raw = unsafe {
            ((*self.fields).get_data_raw?)(
                ptr::with_exposed_provenance_mut(field.0.handle.get()),
                ptr::null_mut(),
                false,
            )
        };
        let raw = NonNull::new(raw)?;
        Object::from_handle(unsafe {
            raw.cast::<REFrameworkManagedObjectHandle>()
                .read_unaligned()
        })
    }

    pub fn u16_field(self, field: Field, object: Object) -> Option<u16> {
        let raw = self.field_raw(field, object)?;
        Some(unsafe { raw.cast::<u16>().read_unaligned() })
    }

    pub fn i32_field(self, field: Field, object: Object) -> Option<i32> {
        let raw = self.field_raw(field, object)?;
        Some(unsafe { raw.cast::<i32>().read_unaligned() })
    }

    pub fn guid_field(self, field: Field, object: Object) -> Option<GameGuid> {
        let raw = self.field_raw(field, object)?;
        Some(GameGuid(unsafe { raw.cast::<[u8; 16]>().read_unaligned() }))
    }

    pub fn u64_field(self, field: Field, object: Object) -> Option<u64> {
        let raw = self.field_raw(field, object)?;
        Some(unsafe { raw.cast::<u64>().read_unaligned() })
    }

    pub fn set_i32_field(self, field: Field, object: Object, value: i32) -> Option<()> {
        let raw = self.field_raw(field, object)?;
        unsafe { raw.cast::<i32>().write_unaligned(value) };
        Some(())
    }

    pub fn bool_field(self, field: Field, object: Object) -> Option<bool> {
        let raw = self.field_raw(field, object)?;
        Some(unsafe { raw.cast::<u8>().read_unaligned() } != 0)
    }

    pub fn set_bool_field(self, field: Field, object: Object, value: bool) -> Option<()> {
        let raw = self.field_raw(field, object)?;
        unsafe { raw.cast::<u8>().write_unaligned(u8::from(value)) };
        Some(())
    }

    pub fn f32_field(self, field: Field, object: Object) -> Option<f32> {
        let raw = self.field_raw(field, object)?;
        Some(unsafe { raw.cast::<f32>().read_unaligned() })
    }

    pub fn set_f32_field(self, field: Field, object: Object, value: f32) -> Option<()> {
        let raw = self.field_raw(field, object)?;
        unsafe { raw.cast::<f32>().write_unaligned(value) };
        Some(())
    }

    pub fn vec3_field(self, field: Field, object: Object) -> Option<Vec3> {
        let raw = self.field_raw(field, object)?;
        let v = unsafe { raw.cast::<Vec3>().read_unaligned() };
        (v.x.is_finite() && v.y.is_finite() && v.z.is_finite()).then_some(v)
    }

    pub fn set_vec3_field(self, field: Field, object: Object, value: Vec3) -> Option<()> {
        let raw = self.field_raw(field, object)?;
        unsafe { raw.cast::<Vec3>().write_unaligned(value) };
        Some(())
    }
}

impl Object {
    pub(crate) fn from_handle(handle: REFrameworkManagedObjectHandle) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }

    pub fn addr(self) -> usize {
        self.0 as usize
    }
}

impl InvokeRet {
    fn copy_prefix(&self, destination: &mut [u8]) {
        destination.copy_from_slice(&self.0[..destination.len()]);
    }
}
