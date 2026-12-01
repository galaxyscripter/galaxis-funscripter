//! The native view mpv draws into, placed inside the Electron window *under* the web page.
//! The page is transparent over the video area, so the UI draws on top of the video.
//!
//! Mac: mpv's own Mac video output can't draw into another app's view, so we use mpv's
//! OpenGL render API with a CAOpenGLLayer (the approach IINA uses). Windows embedding
//! arrives in Phase 6.
//! `attach`, `set_rect`, `set_visible` and drop must run on the main thread — Electron's main
//! process JavaScript runs there, so calls from JS are fine.

use crate::mpv::Mpv;
use std::sync::Arc;

/// Position of the video inside the window, in CSS pixels from the top-left of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // OpenGL is deprecated on Mac but is the only render API libmpv offers there.
mod imp {
    use super::{Arc, Mpv, Rect};
    use crate::mpv::RenderContext;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{
        class, define_class, msg_send, AllocAnyThread, DefinedClass, Encoding, MainThreadMarker,
        RefEncode,
    };
    use objc2_app_kit::{NSView, NSWindowOrderingMode};
    use objc2_core_foundation::CFTimeInterval;
    use objc2_core_video::CVTimeStamp;
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use objc2_open_gl::{
        CGLChoosePixelFormat, CGLContextObj, CGLLockContext, CGLPixelFormatAttribute,
        CGLPixelFormatObj, CGLSetCurrentContext, CGLUnlockContext,
    };
    use objc2_quartz_core::{kCAGravityResizeAspect, CAOpenGLLayer, CATransaction};
    use std::ffi::{c_char, c_void, CStr};
    use std::ptr::NonNull;
    use std::sync::{Mutex, OnceLock};

    const GL_VIEWPORT: u32 = 0x0BA2;
    const GL_DRAW_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
    const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

    #[link(name = "OpenGL", kind = "framework")]
    extern "C" {
        fn glGetIntegerv(pname: u32, data: *mut i32);
        fn glClearColor(r: f32, g: f32, b: f32, a: f32);
        fn glClear(mask: u32);
    }

    /// Looks up OpenGL functions for mpv.
    unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
        static GL: OnceLock<Option<libloading::Library>> = OnceLock::new();
        let lib = GL.get_or_init(|| unsafe {
            libloading::Library::new("/System/Library/Frameworks/OpenGL.framework/OpenGL").ok()
        });
        let Some(lib) = lib else {
            return std::ptr::null_mut();
        };
        let name = unsafe { CStr::from_ptr(name) }.to_bytes_with_nul();
        unsafe {
            lib.get::<*mut c_void>(name)
                .map(|s| *s)
                .unwrap_or(std::ptr::null_mut())
        }
    }

    struct Cgl(CGLContextObj);
    // SAFETY: a CGL context may be used from any thread while locked (CGLLockContext).
    unsafe impl Send for Cgl {}

    #[derive(Default)]
    struct LayerState {
        mpv: Option<Arc<Mpv>>,
        render: Option<RenderContext>,
        cgl: Option<Cgl>,
        /// Draw even without a new frame (after a resize, so the frame isn't stretched).
        force: bool,
        /// Draws still owed to the latest frame. One isn't always enough: while paused, a frame
        /// could stay unseen until the next one came.
        again: u8,
        /// Size (pixels) the layer should be drawn at, and the size it was last drawn at: until
        /// they agree it keeps redrawing, so an old frame never stays stretched.
        want: (i32, i32),
        drawn: (i32, i32),
        failed: bool,
    }

    pub struct Ivars {
        state: Mutex<LayerState>,
    }

    define_class!(
        // SAFETY: CAOpenGLLayer has no subclassing requirements beyond overriding these methods;
        // the class has no Drop impl.
        #[unsafe(super(CAOpenGLLayer))]
        #[name = "GalaxyVideoLayer"]
        #[ivars = Ivars]
        struct VideoLayer;

        impl VideoLayer {
            #[unsafe(method(copyCGLPixelFormatForDisplayMask:))]
            fn pixel_format(&self, _mask: u32) -> CGLPixelFormatObj {
                // 3.2 core profile, hardware accelerated, double buffered; falls back to legacy.
                for profile in [0x3200u32, 0x1000] {
                    let attrs = [99, profile, 73, 5, 96, 101, 0].map(CGLPixelFormatAttribute);
                    let mut pf: CGLPixelFormatObj = std::ptr::null_mut();
                    let mut n = 0;
                    let r = unsafe {
                        CGLChoosePixelFormat(
                            NonNull::from(&attrs[0]),
                            NonNull::from(&mut pf),
                            NonNull::from(&mut n),
                        )
                    };
                    if r.0 == 0 && !pf.is_null() {
                        return pf;
                    }
                }
                unsafe { msg_send![super(self), copyCGLPixelFormatForDisplayMask: _mask] }
            }

            #[unsafe(method(canDrawInCGLContext:pixelFormat:forLayerTime:displayTime:))]
            fn can_draw(
                &self,
                ctx: CGLContextObj,
                _pf: CGLPixelFormatObj,
                _t: CFTimeInterval,
                _ts: *const CVTimeStamp,
            ) -> Bool {
                Bool::new(self.can_draw_inner(ctx))
            }

            #[unsafe(method(drawInCGLContext:pixelFormat:forLayerTime:displayTime:))]
            fn draw(&self, ctx: CGLContextObj, pf: CGLPixelFormatObj, t: CFTimeInterval, ts: *const CVTimeStamp) {
                {
                    let mut s = self.ivars().state.lock().unwrap();
                    s.force = false;
                    s.again = s.again.saturating_sub(1);
                    let mut fbo = 0;
                    let mut viewport = [0i32; 4];
                    unsafe {
                        glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &mut fbo);
                        glGetIntegerv(GL_VIEWPORT, viewport.as_mut_ptr());
                    }
                    s.drawn = (viewport[2], viewport[3]);
                    match &s.render {
                        Some(r) => r.render(fbo, viewport[2], viewport[3]),
                        None => unsafe {
                            glClearColor(0.0, 0.0, 0.0, 1.0);
                            glClear(GL_COLOR_BUFFER_BIT);
                        },
                    }
                }
                // The superclass flushes the frame to the screen.
                unsafe {
                    let _: () = msg_send![super(self), drawInCGLContext: ctx, pixelFormat: pf, forLayerTime: t, displayTime: ts];
                }
            }
        }
    );

    impl VideoLayer {
        fn can_draw_inner(&self, ctx: CGLContextObj) -> bool {
            let mut s = self.ivars().state.lock().unwrap();
            if s.failed {
                return false;
            }
            let Some(mpv) = s.mpv.clone() else {
                return s.force;
            };
            if s.render.is_none() {
                unsafe { CGLSetCurrentContext(ctx) };
                match RenderContext::create_gl(&mpv, get_proc_address) {
                    Ok(r) => {
                        s.render = Some(r);
                        s.cgl = Some(Cgl(ctx));
                        s.force = true;
                    }
                    Err(e) => {
                        eprintln!("galaxy: {e}");
                        s.failed = true;
                        return false;
                    }
                }
            }
            let new_frame = s.render.as_ref().is_some_and(|r| r.has_new_frame());
            let off = |a: i32, b: i32| (a - b).abs() > 1;
            let resized = off(s.want.0, s.drawn.0) || off(s.want.1, s.drawn.1);
            if new_frame {
                s.again = 3;
            }
            s.again > 0 || s.force || resized
        }

        fn create(mpv: Arc<Mpv>) -> Retained<Self> {
            let this = Self::alloc().set_ivars(Ivars {
                state: Mutex::new(LayerState {
                    mpv: Some(mpv),
                    force: true,
                    ..Default::default()
                }),
            });
            let layer: Retained<Self> = unsafe { msg_send![super(this), init] };
            layer.setAsynchronous(true);
            layer.setOpaque(true);
            layer.setNeedsDisplayOnBoundsChange(true);
            // For the moment before the first frame at a new size: keep the picture's shape.
            layer.setContentsGravity(unsafe { kCAGravityResizeAspect });
            layer
        }

        fn force_redraw(&self, want: (i32, i32)) {
            let mut s = self.ivars().state.lock().unwrap();
            s.force = true;
            s.want = want;
        }

        /// Frees mpv's render context (with its OpenGL context current) and stops drawing.
        /// Must happen before mpv itself is destroyed.
        fn shutdown(&self) {
            let mut s = self.ivars().state.lock().unwrap();
            if let (Some(render), Some(cgl)) = (s.render.take(), s.cgl.as_ref()) {
                unsafe {
                    CGLLockContext(cgl.0);
                    CGLSetCurrentContext(cgl.0);
                    drop(render);
                    CGLSetCurrentContext(std::ptr::null_mut());
                    CGLUnlockContext(cgl.0);
                }
            }
            s.mpv = None;
            s.cgl = None;
        }
    }

    /// A CGColor, only ever passed on.
    #[repr(C)]
    struct CgColor {
        _private: [u8; 0],
    }
    unsafe impl RefEncode for CgColor {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
    }

    fn paint(view: &NSView, rgb: [f64; 3]) {
        let Some(layer) = view.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: NSColor and CALayer calls with the types they document, on the main thread.
        unsafe {
            let c: Retained<AnyObject> = msg_send![class!(NSColor), colorWithSRGBRed: rgb[0], green: rgb[1], blue: rgb[2], alpha: 1.0f64];
            let cg: *const CgColor = msg_send![&*c, CGColor];
            let _: () = msg_send![&*layer, setBackgroundColor: cg];
        }
        CATransaction::commit();
    }

    pub struct VideoView {
        /// Solid, under the picture: while that is being redrawn at another size nothing shows through the window.
        back: Retained<NSView>,
        parent: Retained<NSView>,
        view: Retained<NSView>,
        layer: Retained<VideoLayer>,
    }

    impl VideoView {
        /// `parent_ptr` is the window's content view (`BrowserWindow.getNativeWindowHandle()`).
        pub fn attach(parent_ptr: usize, mpv: Arc<Mpv>) -> Result<VideoView, String> {
            let mtm = MainThreadMarker::new()
                .ok_or("the video view must be created on the main thread")?;
            if parent_ptr == 0 {
                return Err("window handle is null".into());
            }
            // SAFETY: Electron hands us a live NSView*; retaining keeps it alive while we use it.
            let parent: Retained<NSView> = unsafe { Retained::retain(parent_ptr as *mut NSView) }
                .ok_or("window handle is not a view")?;
            let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
            let view = NSView::initWithFrame(mtm.alloc::<NSView>(), frame);
            let layer = VideoLayer::create(mpv);
            // Layer-hosting view: set the layer first, then turn layers on.
            view.setLayer(Some(&layer));
            view.setWantsLayer(true);
            // Below every other subview: the web page stays on top.
            parent.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
            let back = NSView::initWithFrame(mtm.alloc::<NSView>(), frame);
            back.setWantsLayer(true);
            paint(&back, [0.0; 3]);
            parent.addSubview_positioned_relativeTo(
                &back,
                NSWindowOrderingMode::Below,
                Some(&view),
            );
            Ok(VideoView {
                back,
                parent,
                view,
                layer,
            })
        }

        pub fn set_rect(&self, r: Rect) {
            let bounds = self.parent.bounds();
            // Cocoa views count y from the bottom unless flipped.
            let y = if self.parent.isFlipped() {
                r.y
            } else {
                bounds.size.height - r.y - r.height
            };
            let (w, h) = (r.width.max(1.0), r.height.max(1.0));
            // Draw at full Retina resolution.
            let scale = self
                .view
                .window()
                .map(|w| w.backingScaleFactor())
                .unwrap_or(2.0);
            self.layer
                .force_redraw(((w * scale).round() as i32, (h * scale).round() as i32));
            // No implicit animation: the layer would glide to its new shape, stretching the frame.
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.view
                .setFrame(NSRect::new(NSPoint::new(r.x, y), NSSize::new(w, h)));
            // The whole window but its round corners.
            let b = bounds.size;
            self.back.setFrame(NSRect::new(
                NSPoint::new(10.0, 10.0),
                NSSize::new((b.width - 20.0).max(1.0), (b.height - 20.0).max(1.0)),
            ));
            self.layer.setContentsScale(scale);
            CATransaction::commit();
        }

        /// Draws it anew for a moment: the picture was moved or enlarged, and while paused no new
        /// frame would show that.
        pub fn nudge(&self) {
            self.layer.ivars().state.lock().unwrap().again = 20;
        }

        pub fn set_visible(&self, visible: bool) {
            self.view.setHidden(!visible);
            self.back.setHidden(!visible);
        }

        /// The colour around the picture, "#rrggbb".
        pub fn set_background(&self, hex: &str) {
            let part = |i: usize| {
                hex.get(i..i + 2)
                    .and_then(|s| u8::from_str_radix(s, 16).ok())
            };
            if let (Some(r), Some(g), Some(b)) = (part(1), part(3), part(5)) {
                paint(&self.back, [r, g, b].map(|v| f64::from(v) / 255.0));
            }
        }

        /// Stops rendering; call before destroying mpv.
        pub fn shutdown(&self) {
            self.layer.shutdown();
        }
    }

    impl Drop for VideoView {
        fn drop(&mut self) {
            self.layer.shutdown();
            if MainThreadMarker::new().is_some() {
                self.view.removeFromSuperview();
                self.back.removeFromSuperview();
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{Arc, Mpv, Rect};

    pub struct VideoView;

    impl VideoView {
        pub fn attach(_parent_ptr: usize, _mpv: Arc<Mpv>) -> Result<VideoView, String> {
            Err("embedded video is Mac-only until Phase 6".into())
        }
        pub fn set_rect(&self, _r: Rect) {}
        pub fn nudge(&self) {}
        pub fn set_background(&self, _hex: &str) {}
        pub fn set_visible(&self, _visible: bool) {}
        pub fn shutdown(&self) {}
    }
}

pub use imp::VideoView;
