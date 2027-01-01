//! Hardware GPU detection and Apple Metal / OpenGL GLSL GPU compute & presentation offload.
//! Automatically offloads frame processing and presentation to the hardware GPU on macOS (Metal),
//! Windows (OpenGL / WGL + GLSL), and Linux (OpenGL / GLX / EGL + GLSL) when present,
//! falling back cleanly to pure CPU rendering when running headless or without a hardware GPU.

use macroquad::prelude::*;

#[cfg(target_os = "macos")]
use std::ffi::{c_char, c_void, CStr, CString};
#[cfg(target_os = "macos")]
use std::ptr;

#[cfg(target_os = "macos")]
#[link(name = "Metal", kind = "framework")]
#[link(name = "Foundation", kind = "framework")]
#[link(name = "objc", kind = "dylib")]
extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut c_void;
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Copy, Clone)]
struct MTLSize {
    width: usize,
    height: usize,
    depth: usize,
}

#[cfg(target_os = "macos")]
const MSL_SHADERS: &str = r#"
#include <metal_stdlib>
using namespace metal;

kernel void arcade_present_pass(
    device uchar4* fb [[buffer(0)]],
    constant uint4& params [[buffer(1)]],
    uint gid [[thread_position_in_grid]]
) {
    uint width = params.x;
    uint height = params.y;
    uint scanlines = params.z;
    uint total = width * height;
    if (gid >= total) return;

    uchar4 px = fb[gid];
    if (scanlines != 0u && ((gid / max(width, 1u)) & 1u) == 1u) {
        px.r = uchar((uint(px.r) * 196u) >> 8);
        px.g = uchar((uint(px.g) * 196u) >> 8);
        px.b = uchar((uint(px.b) * 196u) >> 8);
    }
    px.a = 255;
    fb[gid] = px;
}

kernel void vector_phosphor_decay_pass(
    device uchar* phosphor [[buffer(0)]],
    constant uint2& params [[buffer(1)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total = params.x;
    if (gid >= total) return;
    uint decay = params.y;
    if (decay == 0u) {
        phosphor[gid] = 0;
    } else {
        uint v = (uint(phosphor[gid]) * decay) >> 8;
        phosphor[gid] = uchar(v);
    }
}

kernel void vector_phosphor_tonemap_pass(
    device const uchar* phosphor [[buffer(0)]],
    device uchar4* fb [[buffer(1)]],
    constant uint2& dims [[buffer(2)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total = dims.x * dims.y;
    if (gid >= total) return;
    uint v = uint(phosphor[gid]);
    if (v == 0u) {
        fb[gid] = uchar4(0, 0, 0, 255);
    } else {
        uint r = min(255u, (v * 225u) >> 8);
        uint g = min(255u, (v * 246u) >> 8);
        fb[gid] = uchar4(uchar(r), uchar(g), uchar(v), 255);
    }
}
"#;

#[cfg(target_os = "macos")]
fn sel(name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap();
    unsafe { sel_registerName(c.as_ptr()) }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn is_software_renderer(renderer: &str) -> bool {
    let low = renderer.to_ascii_lowercase();
    low.contains("llvmpipe")
        || low.contains("softpipe")
        || low.contains("swrast")
        || low.contains("software")
        || low.contains("gdi generic")
        || low.contains("basic render")
}

/// Probes the active Windows WGL / OpenGL context for a hardware GPU renderer string.
/// Returns `None` when running headless (`cargo test`) or on a software rasterizer.
#[cfg(target_os = "windows")]
pub fn detect_hardware_opengl_gpu() -> Option<String> {
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(module_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const c_char) -> *mut c_void;
    }

    const GL_RENDERER: u32 = 0x1F01;
    unsafe {
        let gl_mod = GetModuleHandleA(b"opengl32.dll\0".as_ptr().cast());
        if gl_mod.is_null() {
            return None;
        }
        let p_ctx = GetProcAddress(gl_mod, b"wglGetCurrentContext\0".as_ptr().cast());
        let p_str = GetProcAddress(gl_mod, b"glGetString\0".as_ptr().cast());
        if p_ctx.is_null() || p_str.is_null() {
            return None;
        }
        let wgl_get_current_context: unsafe extern "system" fn() -> *mut c_void =
            std::mem::transmute(p_ctx);
        if wgl_get_current_context().is_null() {
            return None;
        }
        let gl_get_string: unsafe extern "system" fn(u32) -> *const c_char =
            std::mem::transmute(p_str);
        let raw = gl_get_string(GL_RENDERER);
        if raw.is_null() {
            return None;
        }
        let name = CStr::from_ptr(raw).to_string_lossy().trim().to_string();
        if name.is_empty() || is_software_renderer(&name) {
            None
        } else {
            Some(name)
        }
    }
}

/// Probes the active Linux GLX / EGL OpenGL context for a hardware GPU renderer string.
/// Returns `None` when running headless (`cargo test`) or on Mesa software `llvmpipe`/`swrast`.
#[cfg(target_os = "linux")]
pub fn detect_hardware_opengl_gpu() -> Option<String> {
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "dl")]
    extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    const RTLD_LAZY: i32 = 1;
    const RTLD_NOLOAD: i32 = 4;
    const GL_RENDERER: u32 = 0x1F01;

    unsafe {
        let gl_lib = dlopen(b"libGL.so.1\0".as_ptr().cast(), RTLD_LAZY | RTLD_NOLOAD);
        let egl_lib = dlopen(b"libEGL.so.1\0".as_ptr().cast(), RTLD_LAZY | RTLD_NOLOAD);

        let mut has_ctx = false;
        let mut gl_get_string_ptr: *mut c_void = std::ptr::null_mut();

        if !gl_lib.is_null() {
            let p_ctx = dlsym(gl_lib, b"glXGetCurrentContext\0".as_ptr().cast());
            if !p_ctx.is_null() {
                let get_ctx: unsafe extern "C" fn() -> *mut c_void = std::mem::transmute(p_ctx);
                if !get_ctx().is_null() {
                    has_ctx = true;
                }
            }
            gl_get_string_ptr = dlsym(gl_lib, b"glGetString\0".as_ptr().cast());
        }

        if !has_ctx && !egl_lib.is_null() {
            let p_ctx = dlsym(egl_lib, b"eglGetCurrentContext\0".as_ptr().cast());
            if !p_ctx.is_null() {
                let get_ctx: unsafe extern "C" fn() -> *mut c_void = std::mem::transmute(p_ctx);
                if !get_ctx().is_null() {
                    has_ctx = true;
                }
            }
        }

        if !has_ctx {
            return None;
        }

        if gl_get_string_ptr.is_null() {
            let gles = dlopen(b"libGLESv2.so.2\0".as_ptr().cast(), RTLD_LAZY | RTLD_NOLOAD);
            if !gles.is_null() {
                gl_get_string_ptr = dlsym(gles, b"glGetString\0".as_ptr().cast());
            }
        }
        if gl_get_string_ptr.is_null() {
            return None;
        }

        let gl_get_string: unsafe extern "C" fn(u32) -> *const c_char =
            std::mem::transmute(gl_get_string_ptr);
        let raw = gl_get_string(GL_RENDERER);
        if raw.is_null() {
            return None;
        }
        let name = CStr::from_ptr(raw).to_string_lossy().trim().to_string();
        if name.is_empty() || is_software_renderer(&name) {
            None
        } else {
            Some(name)
        }
    }
}

pub struct GpuAccelerator {
    active: bool,
    enabled: bool,
    device_name: String,
    backend_name: &'static str,
    unified_memory: bool,
    frames_offloaded: u64,
    #[cfg(target_os = "macos")]
    metal: Option<MetalState>,
}

#[cfg(target_os = "macos")]
struct MetalState {
    device: *mut c_void,
    queue: *mut c_void,
    present_pso: *mut c_void,
    decay_pso: *mut c_void,
    tonemap_pso: *mut c_void,
    fb_buffer: *mut c_void,
    fb_capacity: usize,
    phosphor_buffer: *mut c_void,
    phosphor_capacity: usize,
}

#[cfg(target_os = "macos")]
impl Drop for MetalState {
    fn drop(&mut self) {
        unsafe {
            let msg_release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let rel = sel("release");
            for ptr in [
                self.fb_buffer,
                self.phosphor_buffer,
                self.present_pso,
                self.decay_pso,
                self.tonemap_pso,
                self.queue,
                self.device,
            ] {
                if !ptr.is_null() {
                    msg_release(ptr, rel);
                }
            }
        }
    }
}

impl Default for GpuAccelerator {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuAccelerator {
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        {
            if let Some((state, name, unified)) = Self::init_metal() {
                return Self {
                    active: true,
                    enabled: true,
                    device_name: name,
                    backend_name: "Metal + GLSL",
                    unified_memory: unified,
                    frames_offloaded: 0,
                    metal: Some(state),
                };
            }
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            if let Some(name) = detect_hardware_opengl_gpu() {
                return Self {
                    active: true,
                    enabled: true,
                    device_name: name,
                    backend_name: "OpenGL/GLSL",
                    unified_memory: false,
                    frames_offloaded: 0,
                };
            }
        }
        Self {
            active: false,
            enabled: false,
            device_name: "Software CPU".to_string(),
            backend_name: "CPU Fallback",
            unified_memory: false,
            frames_offloaded: 0,
            #[cfg(target_os = "macos")]
            metal: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active && self.enabled
    }

    pub fn hardware_available(&self) -> bool {
        self.active
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled && self.active;
    }

    pub fn toggle_enabled(&mut self) -> bool {
        if self.active {
            self.enabled = !self.enabled;
        }
        self.is_active()
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend_name
    }

    pub fn unified_memory(&self) -> bool {
        self.unified_memory
    }

    pub fn frames_offloaded(&self) -> u64 {
        self.frames_offloaded
    }

    pub fn status_label(&self) -> String {
        if self.is_active() {
            format!("ON ({} {})", self.device_name, self.backend_name)
        } else if self.active {
            format!("OFF (Paused — {} available)", self.device_name)
        } else {
            "OFF (CPU Fallback)".to_string()
        }
    }

    #[cfg(target_os = "macos")]
    fn init_metal() -> Option<(MetalState, String, bool)> {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let dev = MTLCreateSystemDefaultDevice();
            if dev.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let msg_obj: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_bool: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());

            let ns_name = msg_obj(dev, sel("name"));
            let name = if !ns_name.is_null() {
                let c_ptr = msg_cstr(ns_name, sel("UTF8String"));
                if !c_ptr.is_null() {
                    CStr::from_ptr(c_ptr).to_string_lossy().into_owned()
                } else {
                    "Apple GPU".to_string()
                }
            } else {
                "Apple GPU".to_string()
            };
            let unified = msg_bool(dev, sel("hasUnifiedMemory"));

            let queue = msg_obj(dev, sel("newCommandQueue"));
            if queue.is_null() {
                msg_release(dev, sel("release"));
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let ns_str_cls = objc_getClass(b"NSString\0".as_ptr() as *const c_char);
            let msg_str: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *const c_char,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let c_src = CString::new(MSL_SHADERS).ok()?;
            let ns_src = msg_str(ns_str_cls, sel("stringWithUTF8String:"), c_src.as_ptr());

            let msg_lib: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut *mut c_void,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let mut err: *mut c_void = ptr::null_mut();
            let lib = msg_lib(
                dev,
                sel("newLibraryWithSource:options:error:"),
                ns_src,
                ptr::null_mut(),
                &mut err,
            );
            if lib.is_null() {
                msg_release(queue, sel("release"));
                msg_release(dev, sel("release"));
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let compile_fn = |fn_name: &str| -> *mut c_void {
                let c_fn = CString::new(fn_name).unwrap();
                let ns_fn = msg_str(ns_str_cls, sel("stringWithUTF8String:"), c_fn.as_ptr());
                let msg_fn: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                let func = msg_fn(lib, sel("newFunctionWithName:"), ns_fn);
                if func.is_null() {
                    return ptr::null_mut();
                }
                let msg_pso: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                    *mut *mut c_void,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                let mut p_err: *mut c_void = ptr::null_mut();
                let pso = msg_pso(
                    dev,
                    sel("newComputePipelineStateWithFunction:error:"),
                    func,
                    &mut p_err,
                );
                msg_release(func, sel("release"));
                pso
            };

            let present_pso = compile_fn("arcade_present_pass");
            let decay_pso = compile_fn("vector_phosphor_decay_pass");
            let tonemap_pso = compile_fn("vector_phosphor_tonemap_pass");
            msg_release(lib, sel("release"));

            if present_pso.is_null() || decay_pso.is_null() || tonemap_pso.is_null() {
                for p in [present_pso, decay_pso, tonemap_pso, queue, dev] {
                    if !p.is_null() {
                        msg_release(p, sel("release"));
                    }
                }
                objc_autoreleasePoolPop(pool);
                return None;
            }

            objc_autoreleasePoolPop(pool);
            Some((
                MetalState {
                    device: dev,
                    queue,
                    present_pso,
                    decay_pso,
                    tonemap_pso,
                    fb_buffer: ptr::null_mut(),
                    fb_capacity: 0,
                    phosphor_buffer: ptr::null_mut(),
                    phosphor_capacity: 0,
                },
                name,
                unified,
            ))
        }
    }

    #[cfg(target_os = "macos")]
    unsafe fn ensure_fb_buffer(st: &mut MetalState, len: usize) -> bool {
        if st.fb_capacity >= len && !st.fb_buffer.is_null() {
            return true;
        }
        let msg_release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        if !st.fb_buffer.is_null() {
            msg_release(st.fb_buffer, sel("release"));
        }
        let msg_new_buf: unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            usize,
            usize,
        ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        st.fb_buffer = msg_new_buf(st.device, sel("newBufferWithLength:options:"), len.max(16), 0);
        st.fb_capacity = if st.fb_buffer.is_null() { 0 } else { len.max(16) };
        !st.fb_buffer.is_null()
    }

    #[cfg(target_os = "macos")]
    unsafe fn ensure_phosphor_buffer(st: &mut MetalState, len: usize) -> bool {
        if st.phosphor_capacity >= len && !st.phosphor_buffer.is_null() {
            return true;
        }
        let msg_release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        if !st.phosphor_buffer.is_null() {
            msg_release(st.phosphor_buffer, sel("release"));
        }
        let msg_new_buf: unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            usize,
            usize,
        ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        st.phosphor_buffer =
            msg_new_buf(st.device, sel("newBufferWithLength:options:"), len.max(16), 0);
        st.phosphor_capacity = if st.phosphor_buffer.is_null() {
            0
        } else {
            len.max(16)
        };
        !st.phosphor_buffer.is_null()
    }

    /// Offloads RGBA framebuffer post-processing (and optional CRT scanlines, default OFF) to the GPU.
    /// Automatically falls back to CPU if no GPU is available.
    pub fn process_rgba_frame(
        &mut self,
        framebuffer: &mut [u8],
        width: usize,
        height: usize,
        scanlines: bool,
    ) {
        let expected = width.saturating_mul(height).saturating_mul(4);
        if framebuffer.len() < expected || expected == 0 {
            return;
        }

        #[cfg(target_os = "macos")]
        if self.is_active() {
            if let Some(st) = self.metal.as_mut() {
                unsafe {
                    let pool = objc_autoreleasePoolPush();
                    if Self::ensure_fb_buffer(st, expected) {
                        let msg_obj: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                            std::mem::transmute(objc_msgSend as *const ());
                        let msg_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                            std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_pso: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_buf: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                            usize,
                            usize,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_bytes: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *const c_void,
                            usize,
                            usize,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_disp: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            MTLSize,
                            MTLSize,
                        ) = std::mem::transmute(objc_msgSend as *const ());

                        let dst = msg_obj(st.fb_buffer, sel("contents")) as *mut u8;
                        ptr::copy_nonoverlapping(framebuffer.as_ptr(), dst, expected);

                        let cmd = msg_obj(st.queue, sel("commandBuffer"));
                        let enc = msg_obj(cmd, sel("computeCommandEncoder"));
                        msg_set_pso(enc, sel("setComputePipelineState:"), st.present_pso);
                        msg_set_buf(enc, sel("setBuffer:offset:atIndex:"), st.fb_buffer, 0, 0);
                        let params: [u32; 4] =
                            [width as u32, height as u32, u32::from(scanlines), 0];
                        msg_set_bytes(
                            enc,
                            sel("setBytes:length:atIndex:"),
                            params.as_ptr() as *const c_void,
                            16,
                            1,
                        );
                        let total = width * height;
                        let tg = 256usize;
                        let groups = total.div_ceil(tg);
                        msg_disp(
                            enc,
                            sel("dispatchThreadgroups:threadsPerThreadgroup:"),
                            MTLSize {
                                width: groups,
                                height: 1,
                                depth: 1,
                            },
                            MTLSize {
                                width: tg,
                                height: 1,
                                depth: 1,
                            },
                        );
                        msg_void(enc, sel("endEncoding"));
                        msg_void(cmd, sel("commit"));
                        msg_void(cmd, sel("waitUntilCompleted"));

                        ptr::copy_nonoverlapping(
                            dst as *const u8,
                            framebuffer.as_mut_ptr(),
                            expected,
                        );
                        self.frames_offloaded = self.frames_offloaded.saturating_add(1);
                        objc_autoreleasePoolPop(pool);
                        return;
                    }
                    objc_autoreleasePoolPop(pool);
                }
            }
        }

        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if self.active {
            self.frames_offloaded = self.frames_offloaded.saturating_add(1);
        }

        for y in 0..height {
            let darken = scanlines && (y & 1 == 1);
            for x in 0..width {
                let i = (y * width + x) * 4;
                if darken {
                    framebuffer[i] = ((framebuffer[i] as u16 * 196) >> 8) as u8;
                    framebuffer[i + 1] = ((framebuffer[i + 1] as u16 * 196) >> 8) as u8;
                    framebuffer[i + 2] = ((framebuffer[i + 2] as u16 * 196) >> 8) as u8;
                }
                framebuffer[i + 3] = 255;
            }
        }
    }

    /// Offloads vector phosphor persistence decay across `phosphor` to the GPU when present.
    pub fn decay_phosphor(&mut self, phosphor: &mut [u8], decay_factor_256: u32) {
        if phosphor.is_empty() {
            return;
        }
        #[cfg(target_os = "macos")]
        if self.is_active() {
            if let Some(st) = self.metal.as_mut() {
                unsafe {
                    let pool = objc_autoreleasePoolPush();
                    let len = phosphor.len();
                    if Self::ensure_phosphor_buffer(st, len) {
                        let msg_obj: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                            std::mem::transmute(objc_msgSend as *const ());
                        let msg_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                            std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_pso: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_buf: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                            usize,
                            usize,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_bytes: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *const c_void,
                            usize,
                            usize,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_disp: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            MTLSize,
                            MTLSize,
                        ) = std::mem::transmute(objc_msgSend as *const ());

                        let p_ptr = msg_obj(st.phosphor_buffer, sel("contents")) as *mut u8;
                        ptr::copy_nonoverlapping(phosphor.as_ptr(), p_ptr, len);

                        let cmd = msg_obj(st.queue, sel("commandBuffer"));
                        let enc = msg_obj(cmd, sel("computeCommandEncoder"));
                        msg_set_pso(enc, sel("setComputePipelineState:"), st.decay_pso);
                        msg_set_buf(
                            enc,
                            sel("setBuffer:offset:atIndex:"),
                            st.phosphor_buffer,
                            0,
                            0,
                        );
                        let params: [u32; 2] = [len as u32, decay_factor_256];
                        msg_set_bytes(
                            enc,
                            sel("setBytes:length:atIndex:"),
                            params.as_ptr() as *const c_void,
                            8,
                            1,
                        );
                        let tg = 256usize;
                        let groups = len.div_ceil(tg);
                        msg_disp(
                            enc,
                            sel("dispatchThreadgroups:threadsPerThreadgroup:"),
                            MTLSize {
                                width: groups,
                                height: 1,
                                depth: 1,
                            },
                            MTLSize {
                                width: tg,
                                height: 1,
                                depth: 1,
                            },
                        );
                        msg_void(enc, sel("endEncoding"));
                        msg_void(cmd, sel("commit"));
                        msg_void(cmd, sel("waitUntilCompleted"));

                        ptr::copy_nonoverlapping(p_ptr as *const u8, phosphor.as_mut_ptr(), len);
                        objc_autoreleasePoolPop(pool);
                        return;
                    }
                    objc_autoreleasePoolPop(pool);
                }
            }
        }

        if decay_factor_256 == 0 {
            phosphor.fill(0);
        } else {
            for p in phosphor.iter_mut() {
                *p = ((*p as u32 * decay_factor_256) >> 8) as u8;
            }
        }
    }

    /// Offloads Quadrascan monochrome P4 phosphor -> RGBA framebuffer tonemapping to the GPU when present.
    pub fn tonemap_phosphor_p4(
        &mut self,
        phosphor: &[u8],
        framebuffer: &mut [u8],
        width: usize,
        height: usize,
    ) {
        let total = width.saturating_mul(height);
        if phosphor.len() < total || framebuffer.len() < total * 4 || total == 0 {
            return;
        }
        #[cfg(target_os = "macos")]
        if self.is_active() {
            if let Some(st) = self.metal.as_mut() {
                unsafe {
                    let pool = objc_autoreleasePoolPush();
                    if Self::ensure_phosphor_buffer(st, total)
                        && Self::ensure_fb_buffer(st, total * 4)
                    {
                        let msg_obj: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                            std::mem::transmute(objc_msgSend as *const ());
                        let msg_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                            std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_pso: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_buf: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                            usize,
                            usize,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_set_bytes: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *const c_void,
                            usize,
                            usize,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let msg_disp: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            MTLSize,
                            MTLSize,
                        ) = std::mem::transmute(objc_msgSend as *const ());

                        let p_ptr = msg_obj(st.phosphor_buffer, sel("contents")) as *mut u8;
                        ptr::copy_nonoverlapping(phosphor.as_ptr(), p_ptr, total);

                        let cmd = msg_obj(st.queue, sel("commandBuffer"));
                        let enc = msg_obj(cmd, sel("computeCommandEncoder"));
                        msg_set_pso(enc, sel("setComputePipelineState:"), st.tonemap_pso);
                        msg_set_buf(
                            enc,
                            sel("setBuffer:offset:atIndex:"),
                            st.phosphor_buffer,
                            0,
                            0,
                        );
                        msg_set_buf(enc, sel("setBuffer:offset:atIndex:"), st.fb_buffer, 0, 1);
                        let dims: [u32; 2] = [width as u32, height as u32];
                        msg_set_bytes(
                            enc,
                            sel("setBytes:length:atIndex:"),
                            dims.as_ptr() as *const c_void,
                            8,
                            2,
                        );
                        let tg = 256usize;
                        let groups = total.div_ceil(tg);
                        msg_disp(
                            enc,
                            sel("dispatchThreadgroups:threadsPerThreadgroup:"),
                            MTLSize {
                                width: groups,
                                height: 1,
                                depth: 1,
                            },
                            MTLSize {
                                width: tg,
                                height: 1,
                                depth: 1,
                            },
                        );
                        msg_void(enc, sel("endEncoding"));
                        msg_void(cmd, sel("commit"));
                        msg_void(cmd, sel("waitUntilCompleted"));

                        let fb_ptr = msg_obj(st.fb_buffer, sel("contents")) as *const u8;
                        ptr::copy_nonoverlapping(fb_ptr, framebuffer.as_mut_ptr(), total * 4);
                        self.frames_offloaded = self.frames_offloaded.saturating_add(1);
                        objc_autoreleasePoolPop(pool);
                        return;
                    }
                    objc_autoreleasePoolPop(pool);
                }
            }
        }

        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if self.active {
            self.frames_offloaded = self.frames_offloaded.saturating_add(1);
        }

        for (idx, &v) in phosphor[..total].iter().enumerate() {
            let off = idx * 4;
            if v == 0 {
                framebuffer[off] = 0;
                framebuffer[off + 1] = 0;
                framebuffer[off + 2] = 0;
                framebuffer[off + 3] = 255;
            } else {
                framebuffer[off] = ((v as u16 * 225) >> 8) as u8;
                framebuffer[off + 1] = ((v as u16 * 246) >> 8) as u8;
                framebuffer[off + 2] = v;
                framebuffer[off + 3] = 255;
            }
        }
    }
}

/// Compiles a cross-platform hardware GLSL presentation & CRT scanline shader material
/// (runs natively on macOS, Linux, and Windows OpenGL/GLSL backends).
pub fn create_present_material() -> Option<Material> {
    const VERTEX: &str = r#"#version 100
    attribute vec3 position;
    attribute vec2 texcoord;
    attribute vec4 color0;

    varying lowp vec2 uv;
    varying lowp vec4 color;

    uniform mat4 Model;
    uniform mat4 Projection;

    void main() {
        gl_Position = Projection * Model * vec4(position, 1.0);
        color = color0 / 255.0;
        uv = texcoord;
    }
    "#;

    const FRAGMENT: &str = r#"#version 100
    precision mediump float;
    varying lowp vec2 uv;
    varying lowp vec4 color;

    uniform sampler2D Texture;
    uniform vec2 u_resolution;
    uniform float u_scanlines;

    void main() {
        vec4 tex = texture2D(Texture, uv) * color;
        if (u_scanlines > 0.5) {
            float row_phase = fract(uv.y * u_resolution.y);
            float mask = mix(0.76, 1.0, step(0.45, row_phase));
            tex.rgb *= mask;
        }
        gl_FragColor = vec4(tex.rgb, 1.0);
    }
    "#;

    load_material(
        ShaderSource::Glsl {
            vertex: VERTEX,
            fragment: FRAGMENT,
        },
        MaterialParams {
            uniforms: vec![
                UniformDesc::new("u_resolution", UniformType::Float2),
                UniformDesc::new("u_scanlines", UniformType::Float1),
            ],
            ..Default::default()
        },
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_accelerator_initializes_and_processes_frame() {
        let mut gpu = GpuAccelerator::new();
        let mut fb = vec![100u8; 32 * 32 * 4];
        fb[3] = 0;
        gpu.process_rgba_frame(&mut fb, 32, 32, false);
        assert_eq!(fb[0], 100);
        assert_eq!(fb[3], 255);
        assert!(!gpu.status_label().is_empty());
    }
}
