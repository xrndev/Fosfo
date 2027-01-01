//! OpenGL context in which mpv draws.
//! On Android the interface uses Skia, which remembers the state of OpenGL and fails if someone else changes it: mpv has
//! its own context and paints onto a texture, which the interface copies to the window from its own. If both painted
//! on the window, the first video would come out black. On the desktop they share the interface's context.

use std::ffi::{CStr, c_char, c_void};

/// Whether the computer draws without a graphics card. It must be called with the context active.
pub fn no_gpu(proc: &dyn Fn(&CStr) -> *const c_void) -> bool {
    type GetString = unsafe extern "system" fn(u32) -> *const c_char;
    const RENDERER: u32 = 0x1F01;
    let p = proc(c"glGetString");
    if p.is_null() { return false }
    // SAFETY: glGetString pointer supplied by the context itself; the signature is OpenGL's and it owns the text.
    let name = unsafe {
        let s = std::mem::transmute::<*const c_void, GetString>(p)(RENDERER);
        if s.is_null() { return false }
        CStr::from_ptr(s).to_string_lossy()
    };
    software(&name)
}
fn software(name: &str) -> bool { ["llvmpipe", "softpipe", "software rasterizer", "software renderer", "swiftshader"].iter().any(|s| name.to_lowercase().contains(s)) }

#[test]
fn sin_tarjeta() {
    assert!(software("llvmpipe (LLVM 20.1.2, 256 bits)"));
    assert!(!software("NVIDIA GeForce RTX 3060/PCIe/SSE2") && !software("Mesa Intel(R) UHD Graphics 620 (KBL GT2)"));
}

#[cfg(not(target_os = "android"))]
#[derive(Default)]
pub struct Canvas(());
#[cfg(not(target_os = "android"))]
impl Canvas {
    pub fn with<R>(&mut self, f: impl FnOnce() -> R) -> Option<R> { Some(f()) }
    /// `draw` receives where to paint; `look` can read what was painted.
    pub fn paint(&mut self, _w: u32, _h: u32, draw: impl FnOnce(i32), look: impl FnOnce()) { draw(0); look() }
    pub fn free(&mut self) {}
}

#[cfg(target_os = "android")]
pub use android::Canvas;
#[cfg(target_os = "android")]
mod android {
    use std::ffi::c_void;
    use std::ptr;
    type P = *mut c_void;
    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetCurrentDisplay() -> P;
        fn eglGetCurrentContext() -> P;
        fn eglGetCurrentSurface(which: i32) -> P;
        fn eglQueryContext(display: P, context: P, name: i32, value: *mut i32) -> u32;
        fn eglChooseConfig(display: P, wanted: *const i32, out: *mut P, size: i32, found: *mut i32) -> u32;
        fn eglCreateContext(display: P, config: P, share: P, attributes: *const i32) -> P;
        fn eglMakeCurrent(display: P, draw: P, read: P, context: P) -> u32;
        fn eglDestroyContext(display: P, context: P) -> u32;
    }
    type Sync = *mut c_void;
    #[link(name = "GLESv3")]
    unsafe extern "C" {
        fn glGetIntegerv(name: u32, out: *mut i32);
        fn glIsEnabled(what: u32) -> u8;
        fn glEnable(what: u32);
        fn glDisable(what: u32);
        fn glGenTextures(n: i32, out: *mut u32);
        fn glDeleteTextures(n: i32, names: *const u32);
        fn glBindTexture(target: u32, name: u32);
        fn glTexStorage2D(target: u32, levels: i32, format: u32, w: i32, h: i32);
        fn glGenFramebuffers(n: i32, out: *mut u32);
        fn glDeleteFramebuffers(n: i32, names: *const u32);
        fn glBindFramebuffer(target: u32, name: u32);
        fn glFramebufferTexture2D(target: u32, at: u32, kind: u32, texture: u32, level: i32);
        fn glCheckFramebufferStatus(target: u32) -> u32;
        fn glBlitFramebuffer(x0: i32, y0: i32, x1: i32, y1: i32, a0: i32, b0: i32, a1: i32, b1: i32, mask: u32, filter: u32);
        fn glFenceSync(condition: u32, flags: u32) -> Sync;
        fn glWaitSync(sync: Sync, flags: u32, timeout: u64);
        fn glDeleteSync(sync: Sync);
        fn glFlush();
    }
    const TEXTURE: u32 = 0x0DE1;
    const READ_FB: u32 = 0x8CA8;
    const DRAW_FB: u32 = 0x8CA9;
    const SCISSOR: u32 = 0x0C11;

    /// Image mpv paints onto. The contexts share the texture, but each needs its own framebuffer.
    struct Sheet { size: (i32, i32), texture: u32, mpv: u32, ui: u32 }
    /// Framebuffer for `texture` in the active context, left bound for reading.
    unsafe fn frame(texture: u32) -> Option<u32> {
        let mut name = 0;
        // SAFETY: guaranteed by the caller: there is an active context and the texture is its own or shared.
        unsafe {
            glGenFramebuffers(1, &mut name);
            glBindFramebuffer(READ_FB, name);
            glFramebufferTexture2D(READ_FB, 0x8CE0, TEXTURE, texture, 0);
            if glCheckFramebufferStatus(READ_FB) == 0x8CD5 { return Some(name) }
            glDeleteFramebuffers(1, &name);
        }
        None
    }
    const DRAW: i32 = 0x3059;
    const READ: i32 = 0x305A;
    const CONFIG_ID: i32 = 0x3028;
    const VERSION: i32 = 0x3098;
    const END: i32 = 0x3038;

    #[derive(Default)]
    pub struct Canvas(Option<(P, P)>, Option<Sheet>);
    impl Canvas {
        /// Runs `f` with mpv's context and gives the interface its own back. It must be called while the interface is drawing.
        pub fn with<R>(&mut self, f: impl FnOnce() -> R) -> Option<R> {
            // SAFETY: only the context and window active on this thread are used, and they stay alive during the call.
            unsafe {
                let (display, ui, draw, read) = (eglGetCurrentDisplay(), eglGetCurrentContext(), eglGetCurrentSurface(DRAW), eglGetCurrentSurface(READ));
                if ui.is_null() { return None }
                if self.0.is_none() {
                    // Same format as the window, or it could not be drawn on it.
                    let (mut id, mut config, mut found) = (0, ptr::null_mut(), 0);
                    if eglQueryContext(display, ui, CONFIG_ID, &mut id) == 0 || eglChooseConfig(display, [CONFIG_ID, id, END].as_ptr(), &mut config, 1, &mut found) == 0 || found < 1 { return None }
                    let own = eglCreateContext(display, config, ui, [VERSION, 3, END].as_ptr());
                    if own.is_null() { return None }
                    self.0 = Some((display, own));
                }
                if eglMakeCurrent(display, draw, read, self.0?.1) == 0 { return None }
                let r = f();
                eglMakeCurrent(display, draw, read, ui);
                Some(r)
            }
        }
        /// Paints with mpv onto the texture and copies it to the window. `draw` receives where to paint; `look` can read what was painted.
        pub fn paint(&mut self, w: u32, h: u32, draw: impl FnOnce(i32), look: impl FnOnce()) {
            let size = (w as i32, h as i32);
            if w == 0 || h == 0 { return }
            if self.1.as_ref().is_some_and(|s| s.size != size) { self.free() }
            // SAFETY: each block runs with its context active, and the interface's is left as it was.
            unsafe {
                let old = self.1.as_ref().map(|s| (s.texture, s.mpv));
                let made = self.with(|| {
                    let (texture, to) = match old {
                        Some(o) => o,
                        None => {
                            let mut texture = 0;
                            glGenTextures(1, &mut texture);
                            glBindTexture(TEXTURE, texture);
                            glTexStorage2D(TEXTURE, 1, 0x8058, size.0, size.1);
                            glBindTexture(TEXTURE, 0);
                            let Some(to) = frame(texture) else { glDeleteTextures(1, &texture); return None };
                            (texture, to)
                        }
                    };
                    draw(to as i32);
                    glBindFramebuffer(READ_FB, to);
                    look();
                    glBindFramebuffer(READ_FB, 0);
                    let done = glFenceSync(0x9117, 0);
                    glFlush();
                    Some((texture, to, done))
                }).flatten();
                let Some((texture, mpv, done)) = made else { return };
                if !done.is_null() { glWaitSync(done, 0, u64::MAX); glDeleteSync(done) }
                let (mut read, mut window, cut) = (0, 0, glIsEnabled(SCISSOR) != 0);
                glGetIntegerv(0x8CAA, &mut read);
                glGetIntegerv(0x8CA6, &mut window);
                let sheet = match &self.1 {
                    Some(s) => { glBindFramebuffer(READ_FB, s.ui); true }
                    None => match frame(texture) { Some(ui) => { self.1 = Some(Sheet { size, texture, mpv, ui }); true } None => false },
                };
                if sheet {
                    if cut { glDisable(SCISSOR) }
                    glBindFramebuffer(DRAW_FB, 0);
                    glBlitFramebuffer(0, 0, size.0, size.1, 0, 0, size.0, size.1, 0x4000, 0x2600);
                    if cut { glEnable(SCISSOR) }
                }
                glBindFramebuffer(READ_FB, read as u32);
                glBindFramebuffer(DRAW_FB, window as u32);
            }
        }
        /// Releases the image, which takes as much as the screen. It must be called while the interface is drawing.
        pub fn free(&mut self) {
            let Some(s) = self.1.take() else { return };
            // SAFETY: the framebuffers are each deleted in their own context; deleting the one bound for reading leaves the window's, which is the one the interface uses.
            unsafe { glDeleteFramebuffers(1, &s.ui); }
            self.with(|| unsafe { glDeleteFramebuffers(1, &s.mpv); glDeleteTextures(1, &s.texture) });
        }
    }
    impl Drop for Canvas {
        // SAFETY: the context is ours and is not active outside `with`.
        fn drop(&mut self) { if let Some((display, own)) = self.0 { unsafe { eglDestroyContext(display, own); } } }
    }
}
