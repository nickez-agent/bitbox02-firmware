// SPDX-License-Identifier: Apache-2.0

use bitbox_lvgl::{self as lvgl, BitboxLottie, LvAlign, LvObj, ObjExt};
use core::time::Duration;

use super::ScreenGuard;

pub(super) fn build_widget(parent: &LvObj) -> BitboxLottie {
    let mut widget = BitboxLottie::new(
        parent,
        include_bytes!("../../animations/unlock.json"),
        200,
        200,
    )
    .unwrap();
    widget
        .object()
        .unwrap()
        .align(LvAlign::LV_ALIGN_CENTER, 0, 0);
    widget.advance_once(0).unwrap();
    widget
}

pub struct UnlockAnimation {
    widget: BitboxLottie,
    _screen: ScreenGuard,
}

impl UnlockAnimation {
    pub(super) fn new(widget: BitboxLottie, screen: ScreenGuard) -> Self {
        Self {
            widget,
            _screen: screen,
        }
    }

    pub(super) async fn play<Timer: bitbox_hal::timer::Timer>(mut self) {
        let start = lvgl::tick::now();
        while !self
            .widget
            .advance_once(lvgl::tick::now().wrapping_sub(start))
            .unwrap()
        {
            Timer::delay_for(Duration::from_millis(16)).await;
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::await_holding_lock,
    reason = "LVGL must stay serialized across future polls"
)]
mod tests {
    use super::super::{BitBox03Ui, ScreenStack, test_util};
    use super::*;
    use alloc::{boxed::Box, rc::Rc, vec::Vec};
    use bitbox_hal::ui::Ui;
    use bitbox_lvgl::{LvDisplay, ffi};
    use core::cell::RefCell;
    use core::future::{Future, poll_fn};
    use core::marker::PhantomData;
    use core::sync::atomic::{AtomicU32, Ordering};
    use core::task::{Context, Poll, Waker};

    static NOW: AtomicU32 = AtomicU32::new(0);

    extern "C" fn now() -> u32 {
        NOW.load(Ordering::Relaxed)
    }

    struct Timer;

    impl bitbox_hal::timer::Timer for Timer {
        async fn delay_for(duration: Duration) {
            let mut yielded = false;
            poll_fn(|cx| {
                if yielded {
                    NOW.fetch_add(duration.as_millis() as u32, Ordering::Relaxed);
                    Poll::Ready(())
                } else {
                    yielded = true;
                    cx.waker().wake_by_ref();
                    Poll::Pending
                }
            })
            .await;
        }
    }

    struct Harness {
        ui: BitBox03Ui<Timer>,
        base: usize,
    }

    impl Harness {
        fn new() -> Self {
            NOW.store(0, Ordering::Relaxed);
            lvgl::tick::set_cb(Some(now));
            let display = LvDisplay::new(480, 800).unwrap();
            unsafe { ffi::lv_display_set_default(display.as_ptr()) };
            let base = display.screen_active().unwrap().as_ptr() as usize;
            Self {
                ui: BitBox03Ui {
                    screens: Some(Rc::new(RefCell::new(ScreenStack {
                        display,
                        previous: Vec::new(),
                        next_id: 0,
                    }))),
                    _timer: PhantomData,
                },
                base,
            }
        }

        fn active(&self) -> usize {
            self.ui
                .screens
                .as_ref()
                .unwrap()
                .borrow()
                .display
                .screen_active()
                .unwrap()
                .as_ptr() as usize
        }

        fn depth(&self) -> usize {
            self.ui.screens.as_ref().unwrap().borrow().previous.len()
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            self.ui.reset();
            let display = self.ui.screens.as_ref().unwrap().borrow().display.as_ptr();
            unsafe { ffi::lv_display_delete(display) };
            lvgl::tick::set_cb(Some(test_util::now_ms));
        }
    }

    fn pixels(animation: &UnlockAnimation) -> Vec<u32> {
        let canvas = animation.widget.object().unwrap();
        let image = unsafe { &*ffi::lv_canvas_get_image(canvas.as_ptr()) };
        unsafe { core::slice::from_raw_parts(image.data.cast::<u32>(), 200 * 200) }.to_vec()
    }

    #[test]
    fn test_unlock_animation_create_paused_white_on_black() {
        let _lock = test_util::lock_and_init();
        let mut harness = Harness::new();
        let animation = harness.ui.unlock_animation_create();
        assert_eq!(harness.depth(), 1);
        let screen = harness
            .ui
            .screens
            .as_ref()
            .unwrap()
            .borrow()
            .display
            .screen_active()
            .unwrap();
        let background =
            unsafe { ffi::lv_obj_get_style_bg_color(screen.as_ptr(), lvgl::LvPart::LV_PART_MAIN) };
        assert_eq!(
            (background.red, background.green, background.blue),
            (0, 0, 0)
        );
        let first = pixels(&animation);
        assert!(first.contains(&0xffffffff));
        assert!(first.contains(&0));
        assert!(first.iter().all(|&pixel| {
            let alpha = pixel >> 24;
            pixel == alpha * 0x01010101
        }));
        NOW.store(5000, Ordering::Relaxed);
        assert_eq!(pixels(&animation), first);
        drop(animation);
        assert_eq!(harness.active(), harness.base);
        assert_eq!(harness.depth(), 0);
    }

    #[async_test::test]
    async fn test_unlock_animation_play() {
        let _lock = test_util::lock_and_init();
        let mut harness = Harness::new();
        let animation = harness.ui.unlock_animation_create();
        NOW.store(u32::MAX - 1000, Ordering::Relaxed);
        let start = now();
        harness.ui.unlock_animation_play(animation).await;
        assert!((3017..3033).contains(&now().wrapping_sub(start)));
        assert_eq!(harness.active(), harness.base);
        assert_eq!(harness.depth(), 0);
    }

    #[async_test::test]
    async fn test_unlock_animation_play_cancellation() {
        let _lock = test_util::lock_and_init();
        let mut harness = Harness::new();
        let animation = harness.ui.unlock_animation_create();
        let mut future = Box::pin(harness.ui.unlock_animation_play(animation));
        assert!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        drop(future);
        assert_eq!(harness.active(), harness.base);
        assert_eq!(harness.depth(), 0);
    }

    #[test]
    fn test_unlock_animation_drop_while_covered() {
        let _lock = test_util::lock_and_init();
        let mut harness = Harness::new();
        let animation = harness.ui.unlock_animation_create();
        let cover = harness.ui.push_guard(LvObj::new().unwrap());
        let active = harness.active();
        drop(animation);
        assert_eq!(harness.active(), active);
        assert_eq!(harness.depth(), 1);
        drop(cover);
        assert_eq!(harness.active(), harness.base);
        assert_eq!(harness.depth(), 0);
    }

    #[test]
    fn test_unlock_animation_drop_after_reset() {
        let _lock = test_util::lock_and_init();
        let mut harness = Harness::new();
        let animation = harness.ui.unlock_animation_create();
        harness.ui.reset();
        let cover = harness.ui.push_guard(LvObj::new().unwrap());
        let active = harness.active();
        drop(animation);
        assert_eq!(harness.active(), active);
        drop(cover);
        assert_eq!(harness.active(), harness.base);
    }
}
