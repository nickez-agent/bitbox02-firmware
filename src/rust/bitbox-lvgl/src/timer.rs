// SPDX-License-Identifier: Apache-2.0

use crate::ffi;
use alloc::boxed::Box;
use core::ptr::NonNull;
use core::time::Duration;
use util::futures::completion;

struct Delay {
    timer: NonNull<ffi::lv_timer_t>,
    _responder: Box<completion::Responder<()>>,
}

impl Drop for Delay {
    fn drop(&mut self) {
        unsafe { ffi::lv_timer_delete(self.timer.as_ptr()) };
    }
}

pub async fn delay(duration: Duration) {
    if duration.is_zero() {
        return;
    }
    let period = u32::try_from(duration.as_millis().max(1)).unwrap();
    let (responder, result) = completion::completion();
    let mut responder = Box::new(responder);
    unsafe extern "C" fn wake(timer: *mut ffi::lv_timer_t) {
        let ptr = unsafe { ffi::lv_timer_get_user_data(timer) }.cast::<completion::Responder<()>>();
        let responder = unsafe { &*ptr }.clone();
        responder.resolve(());
    }
    let timer = NonNull::new(unsafe {
        ffi::lv_timer_create(Some(wake), period, (&raw mut *responder).cast())
    })
    .unwrap();
    let _delay = Delay {
        timer,
        _responder: responder,
    };
    result.await;
}

pub fn handler() {
    unsafe {
        ffi::lv_timer_handler();
    }
}

#[cfg(test)]
#[allow(
    clippy::await_holding_lock,
    reason = "LVGL must stay serialized across future polls"
)]
mod tests {
    use super::*;
    use core::future::Future;
    use core::sync::atomic::{AtomicU32, Ordering};
    use core::task::{Context, Waker};

    static NOW: AtomicU32 = AtomicU32::new(0);

    extern "C" fn now() -> u32 {
        NOW.load(Ordering::Relaxed)
    }

    struct Clock;

    impl Clock {
        fn new() -> Self {
            NOW.store(0, Ordering::Relaxed);
            crate::tick::set_cb(Some(now));
            Self
        }
    }

    impl Drop for Clock {
        fn drop(&mut self) {
            crate::tick::set_cb(None);
        }
    }

    fn timer_count() -> usize {
        let mut count = 0;
        let mut timer = unsafe { ffi::lv_timer_get_next(core::ptr::null_mut()) };
        while !timer.is_null() {
            count += 1;
            timer = unsafe { ffi::lv_timer_get_next(timer) };
        }
        count
    }

    #[async_test::test]
    async fn test_delay() {
        let _lock = crate::test_util::lock_and_init();
        let _clock = Clock::new();
        let count = timer_count();
        let mut future = Box::pin(delay(Duration::from_millis(50)));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut cx).is_pending());
        assert_eq!(timer_count(), count + 1);
        NOW.store(49, Ordering::Relaxed);
        handler();
        assert!(future.as_mut().poll(&mut cx).is_pending());
        NOW.store(50, Ordering::Relaxed);
        handler();
        future.await;
        assert_eq!(timer_count(), count);
    }

    #[async_test::test]
    async fn test_delay_cancellation() {
        let _lock = crate::test_util::lock_and_init();
        let _clock = Clock::new();
        let count = timer_count();
        let mut future = Box::pin(delay(Duration::from_millis(50)));
        assert!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        drop(future);
        assert_eq!(timer_count(), count);
        NOW.store(50, Ordering::Relaxed);
        handler();
        delay(Duration::ZERO).await;
        assert_eq!(timer_count(), count);
    }
}
