// SPDX-License-Identifier: Apache-2.0

use alloc::{boxed::Box, rc::Rc, vec};
use core::{
    cell::{Cell, RefCell},
    ptr::NonNull,
};

use crate::{LvHandle, LvObj, class, ffi};
use bitbox_lottie::Animation;

#[derive(Debug)]
pub enum LottieError {
    Animation(bitbox_lottie::Error),
    CreateFailed,
    Deleted,
}

struct Frame {
    animation: Animation,
    pixels: Box<[u32]>,
    last_frame: Option<u32>,
}

struct State {
    canvas: Cell<Option<NonNull<ffi::lv_obj_t>>>,
    frame: RefCell<Frame>,
}

struct LottieClass(ffi::lv_obj_class_t);

// LVGL only reads class descriptors and the base class has static storage.
unsafe impl Sync for LottieClass {}

static CLASS: LottieClass = LottieClass(ffi::lv_obj_class_t {
    base_class: &raw const ffi::lv_canvas_class,
    destructor_cb: Some(destructor),
    name: c"bitbox_lottie".as_ptr(),
    // Zero instance size and dimensions inherit the canvas defaults.
    ..unsafe { core::mem::zeroed() }
});

unsafe extern "C" fn destructor(_: *const ffi::lv_obj_class_t, obj: *mut ffi::lv_obj_t) {
    let ptr = unsafe { ffi::lv_obj_get_user_data(obj) }.cast::<State>();
    if !ptr.is_null() {
        unsafe { ffi::lv_obj_set_user_data(obj, core::ptr::null_mut()) };
        let state = unsafe { Rc::from_raw(ptr) };
        state.canvas.set(None);
    }
}

pub struct BitboxLottie {
    state: Rc<State>,
}

impl BitboxLottie {
    pub fn new(
        parent: &LvHandle<impl class::LvClass>,
        json: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Self, LottieError> {
        let animation = Animation::new(json, width, height).map_err(LottieError::Animation)?;
        let pixels = vec![0; (width * height) as usize].into_boxed_slice();
        let canvas =
            NonNull::new(unsafe { ffi::lv_obj_class_create_obj(&CLASS.0, parent.as_ptr()) })
                .ok_or(LottieError::CreateFailed)?;
        let state = Rc::new(State {
            canvas: Cell::new(Some(canvas)),
            frame: RefCell::new(Frame {
                animation,
                pixels,
                last_frame: None,
            }),
        });
        let buffer = state.frame.borrow_mut().pixels.as_mut_ptr();
        // Release the buffer in the class destructor, after all deletion callbacks.
        unsafe {
            ffi::lv_obj_set_user_data(
                canvas.as_ptr(),
                Rc::into_raw(Rc::clone(&state)).cast_mut().cast(),
            );
            ffi::lv_obj_class_init_obj(canvas.as_ptr());
            ffi::lv_canvas_set_buffer(
                canvas.as_ptr(),
                buffer.cast(),
                width as i32,
                height as i32,
                ffi::lv_color_format_t::LV_COLOR_FORMAT_ARGB8888_PREMULTIPLIED,
            );
        }
        Ok(Self { state })
    }

    pub fn object(&self) -> Result<LvObj, LottieError> {
        self.state
            .canvas
            .get()
            .map(LvHandle::from_ptr)
            .ok_or(LottieError::Deleted)
    }

    /// Call between LVGL refreshes on the UI thread, using elapsed time since playback started.
    pub fn advance(&mut self, elapsed_ms: u32) -> Result<bool, LottieError> {
        let index = self.state.frame.borrow().animation.frame_at(elapsed_ms);
        self.render_frame(index)
    }

    /// Plays once, holds the final frame, and returns true when playback has finished.
    pub fn advance_once(&mut self, elapsed_ms: u32) -> Result<bool, LottieError> {
        let (index, count) = {
            let frame = self.state.frame.borrow();
            let index =
                (f64::from(elapsed_ms) * f64::from(frame.animation.frame_rate()) / 1000.0) as u64;
            (index, u64::from(frame.animation.frame_count()))
        };
        self.render_frame(index.min(count - 1) as u32)?;
        Ok(index >= count)
    }

    fn render_frame(&mut self, index: u32) -> Result<bool, LottieError> {
        let canvas = self.state.canvas.get().ok_or(LottieError::Deleted)?;
        let mut frame = self.state.frame.borrow_mut();
        if frame.last_frame == Some(index) {
            return Ok(false);
        }
        let Frame {
            animation,
            pixels,
            last_frame,
        } = &mut *frame;
        let result = animation.render(index, pixels);
        *last_frame = result.as_ref().ok().map(|_| index);
        drop(frame);
        unsafe { ffi::lv_obj_invalidate(canvas.as_ptr()) };
        result.map_err(LottieError::Animation)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LvColorFormat, LvDisplay, ObjExt};

    #[test]
    fn test_advance_once_holds_final_frame() {
        let _lock = crate::test_util::lock_and_init();
        let display = LvDisplay::new(64, 64).unwrap();
        unsafe { ffi::lv_display_set_default(display.as_ptr()) };
        let screen = display.screen_active().unwrap();
        let mut lottie = BitboxLottie::new(
            &screen,
            include_bytes!("../../../bitbox-lottie/fixtures/translate.json"),
            64,
            64,
        )
        .unwrap();
        assert!(!lottie.advance_once(0).unwrap());
        let first = lottie.state.frame.borrow().pixels.clone();
        assert!(!lottie.advance_once(1999).unwrap());
        let last = lottie.state.frame.borrow().pixels.clone();
        assert_ne!(first, last);
        assert!(lottie.advance_once(2000).unwrap());
        assert_eq!(lottie.state.frame.borrow().pixels, last);
        assert!(lottie.advance_once(u32::MAX).unwrap());
        assert_eq!(lottie.state.frame.borrow().pixels, last);
        unsafe { ffi::lv_display_delete(display.as_ptr()) };
    }

    #[test]
    fn test_advance_composites_premultiplied_pixels() {
        let _lock = crate::test_util::lock_and_init();
        let display = LvDisplay::new(64, 64).unwrap();
        let mut pixels = vec![0u32; 64 * 64];
        unsafe extern "C" fn flush(
            display: *mut ffi::lv_display_t,
            _: *const ffi::lv_area_t,
            _: *mut u8,
        ) {
            unsafe { ffi::lv_display_flush_ready(display) };
        }
        unsafe {
            ffi::lv_display_set_default(display.as_ptr());
            ffi::lv_display_set_color_format(
                display.as_ptr(),
                LvColorFormat::LV_COLOR_FORMAT_ARGB8888,
            );
            ffi::lv_display_set_buffers(
                display.as_ptr(),
                pixels.as_mut_ptr().cast(),
                core::ptr::null_mut(),
                (pixels.len() * 4) as u32,
                ffi::lv_display_render_mode_t::LV_DISPLAY_RENDER_MODE_FULL,
            );
            ffi::lv_display_set_flush_cb(display.as_ptr(), Some(flush));
        }
        let screen = display.screen_active().unwrap();
        screen.set_style_bg_color(crate::color::white(), 0);
        screen.set_style_bg_opa(255, 0);
        let mut lottie = BitboxLottie::new(
            &screen,
            include_bytes!("../../../bitbox-lottie/fixtures/translate.json"),
            64,
            64,
        )
        .unwrap();
        lottie.object().unwrap().set_pos(0, 0);
        lottie.advance(0).unwrap();
        unsafe { ffi::lv_refr_now(display.as_ptr()) };
        let first = pixels[32 * 64 + 16];
        let background = pixels[32 * 64 + 48];
        lottie.advance(1000).unwrap();
        unsafe { ffi::lv_refr_now(display.as_ptr()) };
        let second = pixels[32 * 64 + 48];
        let cleared = pixels[32 * 64 + 16];
        unsafe { ffi::lv_display_delete(display.as_ptr()) };
        assert_eq!(first, second);
        assert_eq!(background, 0xffffffff);
        assert_eq!(cleared, background);
        assert!((254..=255).contains(&((first >> 16) & 255)));
        assert!((127..=129).contains(&((first >> 8) & 255)));
        assert!((127..=129).contains(&(first & 255)));
    }

    #[test]
    fn test_advance_and_parent_deletion() {
        let _lock = crate::test_util::lock_and_init();
        let display = LvDisplay::new(64, 64).unwrap();
        let screen = display.screen_active().unwrap();
        let parent = LvObj::with_parent(&screen).unwrap();
        let mut lottie = BitboxLottie::new(
            &parent,
            include_bytes!("../../../bitbox-lottie/fixtures/translate.json"),
            64,
            64,
        )
        .unwrap();
        assert!(lottie.advance(0).unwrap());
        assert!(!lottie.advance(0).unwrap());
        let canvas = lottie.object().unwrap();
        let image = unsafe { &*ffi::lv_canvas_get_image(canvas.as_ptr()) };
        assert_eq!(
            image.header.cf(),
            LvColorFormat::LV_COLOR_FORMAT_ARGB8888_PREMULTIPLIED as u32
        );
        assert!(lottie.advance(1000).unwrap());
        unsafe { parent.delete() };
        assert!(matches!(lottie.advance(2000), Err(LottieError::Deleted)));
    }

    #[test]
    fn test_pixels_survive_rust_handle_drop() {
        let _lock = crate::test_util::lock_and_init();
        let display = LvDisplay::new(64, 64).unwrap();
        let screen = display.screen_active().unwrap();
        let parent = LvObj::with_parent(&screen).unwrap();
        let mut lottie = BitboxLottie::new(
            &parent,
            include_bytes!("../../../bitbox-lottie/fixtures/translate.json"),
            64,
            64,
        )
        .unwrap();
        lottie.advance(0).unwrap();
        let canvas = lottie.object().unwrap();
        let state = Rc::downgrade(&lottie.state);
        let callback_state = state.clone();
        canvas
            .add_event_cb(crate::LvEventCode::LV_EVENT_DELETE, move || {
                let state = callback_state.upgrade().unwrap();
                assert_eq!(state.frame.borrow().pixels[32 * 64 + 16], 0x7f7f0000);
            })
            .unwrap();
        drop(lottie);
        let image = unsafe { &*ffi::lv_canvas_get_image(canvas.as_ptr()) };
        assert_eq!(
            unsafe { *image.data.cast::<u32>().add(32 * 64 + 16) },
            0x7f7f0000
        );
        unsafe { parent.delete() };
        assert!(state.upgrade().is_none());
    }
}
