//! A genuine windowless EGL pbuffer. ANGLE is linked into the worker; no
//! browser DLL search, model-adjacent DLL, hidden desktop window, or shell.
use super::policy::{with_fallback, Backend};
use mozangle::egl::{ffi as egl, get_proc_address};
use std::{ffi::c_void, ptr, sync::Arc};
type Handle = *const c_void;
const END: i32 = 0x3038;
const HARDWARE: i32 = 0x320a;
const WARP: i32 = 0x320b;

struct Pbuffer {
    display: Handle,
    surface: Handle,
    context: Handle,
}
impl Drop for Pbuffer {
    fn drop(&mut self) {
        unsafe {
            if !self.display.is_null() {
                if !self.context.is_null() {
                    egl::MakeCurrent(
                        self.display,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    egl::DestroyContext(self.display, self.context);
                }
                if !self.surface.is_null() {
                    egl::DestroySurface(self.display, self.surface);
                }
                egl::Terminate(self.display);
            }
        }
    }
}

fn error(stage: &str) -> String {
    format!("{}: EGL 0x{:04x}", stage, unsafe { egl::GetError() })
}

impl Pbuffer {
    fn new(device: i32) -> Result<Self, String> {
        // The specified extension is provided by our statically linked ANGLE.
        type DisplayFn = unsafe extern "system" fn(u32, *mut c_void, *const i32) -> Handle;
        let address = get_proc_address("eglGetPlatformDisplayEXT");
        if address.is_null() {
            return Err("ANGLE EGL platform extension missing".into());
        }
        unsafe {
            let display_fn: DisplayFn = std::mem::transmute(address);
            let display = display_fn(
                0x3202,
                ptr::null_mut(),
                [0x3203, 0x3208, 0x3209, device, END].as_ptr(),
            );
            if display.is_null() {
                return Err(error("D3D11 display"));
            }
            if egl::Initialize(display, ptr::null_mut(), ptr::null_mut()) == 0 {
                return Err(error("D3D11 initialization"));
            }
            let mut p = Self {
                display,
                surface: ptr::null_mut(),
                context: ptr::null_mut(),
            };
            if egl::BindAPI(0x30a0) == 0 {
                return Err(error("OpenGL ES API"));
            }
            let mut config: Handle = ptr::null_mut();
            let mut count = 0;
            let attrs = [
                0x3033, 1, 0x3040, 0x40, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, END,
            ];
            if egl::ChooseConfig(display, attrs.as_ptr(), &mut config, 1, &mut count) == 0
                || count == 0
            {
                return Err(error("ES3 pbuffer config"));
            }
            p.surface =
                egl::CreatePbufferSurface(display, config, [0x3057, 1, 0x3056, 1, END].as_ptr());
            if p.surface.is_null() {
                return Err(error("pbuffer creation"));
            }
            p.context =
                egl::CreateContext(display, config, ptr::null_mut(), [0x3098, 3, END].as_ptr());
            if p.context.is_null() {
                return Err(error("OpenGL ES 3 context"));
            }
            if egl::MakeCurrent(display, p.surface, p.surface, p.context) == 0 {
                return Err(error("pbuffer activation"));
            }
            Ok(p)
        }
    }
}

pub(super) fn with_context<T>(
    preferred: Backend,
    op: impl Fn(&three_d::Context) -> Result<T, String>,
) -> Result<T, String> {
    // Strict backend overrides for diagnostics/benchmarks; no asset metadata
    // or user-configurable path can select a driver or load foreign DLLs.
    let flag = |name| std::env::var_os(name).as_deref() == Some(std::ffi::OsStr::new("1"));
    if flag("FILELANE_MODEL_PREVIEW_FORCE_WARP") {
        return try_backend(Backend::Warp, &op);
    }
    if flag("FILELANE_MODEL_PREVIEW_FORCE_HARDWARE") {
        return try_backend(Backend::Hardware, &op);
    }
    with_fallback(preferred, |backend| try_backend(backend, &op))
}

fn try_backend<T>(
    backend: Backend,
    op: &impl Fn(&three_d::Context) -> Result<T, String>,
) -> Result<T, String> {
    // A renderer panic after EGL successfully initialized must not prevent
    // trying the other backend. Pbuffer's guard unwinds after GL objects.
    // Native process/driver crashes remain fatal to this isolated worker.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let device = match backend {
            Backend::Hardware => HARDWARE,
            Backend::Warp => WARP,
        };
        let _pbuffer = Pbuffer::new(device)?;
        let gl = unsafe { three_d::context::Context::from_loader_function(get_proc_address) };
        if std::env::var_os("FILELANE_MODEL_PREVIEW_DIAGNOSTICS").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            use three_d::context::HasContext;
            eprintln!("three-d/ANGLE: {}", unsafe {
                gl.get_parameter_string(three_d::context::RENDERER)
            });
        }
        let context = three_d::Context::from_gl_context(Arc::new(gl)).map_err(|e| e.to_string())?;
        let result = op(&context)?;
        use three_d::context::HasContext;
        let gl_error = unsafe { context.get_error() };
        if gl_error != three_d::context::NO_ERROR {
            return Err(format!("OpenGL rendering error 0x{gl_error:04x}"));
        }
        Ok(result)
    }))
    .map_err(|cause| {
        let detail = cause
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| cause.downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        format!("Renderer panic: {detail}")
    })?
}
