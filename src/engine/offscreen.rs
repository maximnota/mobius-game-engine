//! OpenGL with no window: a context straight from macOS, and a picture in memory that stands in
//! for the window wherever the engine draws "to the screen" (framebuffer 0).
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use ogl33::*;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const c_int, format: *mut *mut c_void, count: *mut c_int) -> c_int;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, context: *mut *mut c_void) -> c_int;
    fn CGLSetCurrentContext(context: *mut c_void) -> c_int;
}

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
//(macOS's "look everywhere")
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

static SCREEN: AtomicU32 = AtomicU32::new(0);
static BIND: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// glBindFramebuffer, with the picture in memory as framebuffer 0.
unsafe extern "system" fn bind_framebuffer(target: GLenum, framebuffer: GLuint) {
    let real: unsafe extern "system" fn(GLenum, GLuint) = unsafe { std::mem::transmute(BIND.load(Ordering::Relaxed)) };
    unsafe { real(target, if framebuffer == 0 { SCREEN.load(Ordering::Relaxed) } else { framebuffer }) };
}

pub(super) fn start(width: i32, height: i32) -> Result<(), String> {
    unsafe {
        //a 3.2+ core profile, 24 bits of depth, hardware drawn
        let attributes: [c_int; 6] = [99, 0x3200, 12, 24, 73, 0];
        let (mut format, mut context, mut count) = (std::ptr::null_mut(), std::ptr::null_mut(), 0);
        if CGLChoosePixelFormat(attributes.as_ptr(), &mut format, &mut count) != 0 || format.is_null()
            || CGLCreateContext(format, std::ptr::null_mut(), &mut context) != 0 || CGLSetCurrentContext(context) != 0 {
            return Err("Couldn't start OpenGL without a window".into());
        }
        load_gl_with(|name| {
            let name = name.cast::<c_char>();
            let found = dlsym(RTLD_DEFAULT, name);
            if CStr::from_ptr(name) == c"glBindFramebuffer" {
                BIND.store(found, Ordering::Relaxed);
                return bind_framebuffer as *const () as *mut c_void;
            }
            found
        });
        let (mut framebuffer, mut buffers) = (0, [0u32; 2]);
        glGenFramebuffers(1, &mut framebuffer);
        glBindFramebuffer(GL_FRAMEBUFFER, framebuffer);
        glGenRenderbuffers(2, buffers.as_mut_ptr());
        for (buffer, kind, place) in [(buffers[0], GL_RGBA8, GL_COLOR_ATTACHMENT0), (buffers[1], GL_DEPTH_COMPONENT24, GL_DEPTH_ATTACHMENT)] {
            glBindRenderbuffer(GL_RENDERBUFFER, buffer);
            glRenderbufferStorage(GL_RENDERBUFFER, kind, width, height);
            glFramebufferRenderbuffer(GL_FRAMEBUFFER, place, GL_RENDERBUFFER, buffer);
        }
        if glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE {
            return Err("Couldn't make a picture to draw in".into());
        }
        SCREEN.store(framebuffer, Ordering::Relaxed);
    }
    Ok(())
}
