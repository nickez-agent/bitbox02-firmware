// SPDX-License-Identifier: Apache-2.0

use alloc::{format, rc::Rc, vec::Vec};
use core::{cell::Cell, ffi::CStr};

use bitbox_lvgl::{
    self as lvgl, BitboxLabel, LabelExt, LvDisplay, LvFont, LvGradDir, LvObj, LvObjFlag,
    LvTextAlign, ObjExt,
};

const SCENE_MS: u32 = 10_000;
const INK: u32 = 0x080c16;
const WHITE: u32 = 0xf3f6ff;
const MUTED: u32 = 0x8995ae;
const COLORS: [u32; 5] = [0x58f5cb, 0x39cfff, 0x8270ff, 0xee76c7, 0xffb875];
const TITLES: [&CStr; 3] = [
    c"Color comes\nto life.",
    c"Clarity in\nevery detail.",
    c"A world\nin motion.",
];
const CAPTIONS: [&CStr; 3] = [
    c"A flowing spectrum of light.",
    c"Fine lines. Beautiful type.",
    c"Follow the rhythm of the light.",
];
const CHAPTERS: [&CStr; 3] = [c"01 / SPECTRUM", c"02 / PRECISION", c"03 / ORBIT"];

pub struct ScreenDemo {
    display: LvDisplay,
    previous: Option<LvObj>,
    screen: Option<LvObj>,
    scene_root: Option<LvObj>,
    title: BitboxLabel,
    caption: BitboxLabel,
    chapter: BitboxLabel,
    fps: BitboxLabel,
    fps_sample: Option<(u32, u32)>,
    fps_tenths: Option<u64>,
    progress: [LvObj; 3],
    elements: Vec<LvObj>,
    advance: Rc<Cell<bool>>,
    scene: usize,
    started: u32,
}

impl ScreenDemo {
    pub fn new(display: LvDisplay, now: u32) -> Self {
        let previous = display.screen_active().unwrap();
        let screen = LvObj::new().unwrap();
        style_object(&screen, INK);
        screen.add_flag(LvObjFlag::LV_OBJ_FLAG_CLICKABLE);
        let advance = Rc::new(Cell::new(false));
        let tapped = Rc::clone(&advance);
        screen.add_click_cb(move || tapped.set(true)).unwrap();

        label(
            &screen,
            c"BitBox03",
            36,
            32,
            lvgl::fonts::INTER_BOLD_32,
            WHITE,
        );
        let fps = label(
            &screen,
            c"--.- FPS",
            281,
            42,
            lvgl::fonts::INTER_MEDIUM_20,
            MUTED,
        );
        fps.set_width(163);
        fps.set_style_text_align(LvTextAlign::LV_TEXT_ALIGN_RIGHT, 0);
        let title = label(
            &screen,
            TITLES[0],
            36,
            104,
            lvgl::fonts::INTER_BOLD_48,
            WHITE,
        );
        title.set_style_text_line_space(0, 0);
        let caption = label(
            &screen,
            CAPTIONS[0],
            36,
            226,
            lvgl::fonts::INTER_MEDIUM_20,
            MUTED,
        );

        let chapter = label(
            &screen,
            CHAPTERS[0],
            36,
            690,
            lvgl::fonts::INTER_MEDIUM_20,
            COLORS[0],
        );
        label(
            &screen,
            c"Tap anywhere to explore",
            36,
            728,
            lvgl::fonts::INTER_MEDIUM_20,
            MUTED,
        );
        let progress =
            core::array::from_fn(|i| object(&screen, 36 + i as i32 * 140, 776, 128, 3, 0x263149));
        display.screen_load(screen);
        let screen = display.screen_active().unwrap();
        let mut demo = Self {
            display,
            previous: Some(previous),
            screen: Some(screen),
            scene_root: None,
            title,
            caption,
            chapter,
            fps,
            fps_sample: None,
            fps_tenths: None,
            progress,
            elements: Vec::new(),
            advance,
            scene: 0,
            started: now,
        };
        demo.select_scene(0, now);
        demo.update(now);
        demo
    }

    /// Samples a wrapping count of completed presentations.
    pub fn update_fps(&mut self, now: u32, presented_frames: u32) {
        let Some((started, previous_frames)) = self.fps_sample else {
            self.fps_sample = Some((now, presented_frames));
            return;
        };
        let elapsed = now.wrapping_sub(started);
        if elapsed < 1000 {
            return;
        }
        let frames = presented_frames.wrapping_sub(previous_frames);
        let tenths = u64::from(frames) * 10_000 / u64::from(elapsed);
        self.fps_sample = Some((now, presented_frames));
        if self.fps_tenths != Some(tenths) {
            self.fps
                .set_text(&format!("{}.{} FPS", tenths / 10, tenths % 10))
                .unwrap();
            self.fps_tenths = Some(tenths);
        }
    }

    pub fn update(&mut self, now: u32) {
        if self.advance.replace(false) {
            self.select_scene((self.scene + 1) % TITLES.len(), now);
        } else {
            let elapsed = now.wrapping_sub(self.started);
            if elapsed >= SCENE_MS {
                self.select_scene(
                    (self.scene + (elapsed / SCENE_MS) as usize) % TITLES.len(),
                    now.wrapping_sub(elapsed % SCENE_MS),
                );
            }
        }
        let elapsed = now.wrapping_sub(self.started);
        let phase = (elapsed * 1024 / 6000) as i32;
        if !self.elements.is_empty() {
            // Contain child invalidations so LVGL's region list cannot overflow to a full redraw.
            self.scene_root.as_ref().unwrap().invalidate();
        }
        match self.scene {
            0 => {
                for (i, ribbon) in self.elements.iter().enumerate() {
                    let angle = phase + i as i32 * 12;
                    let height = 190 + wave(angle) * 70 / 1024;
                    let y = 185 - height / 2 + wave(angle + 180) * 55 / 1024;
                    ribbon.set_pos(44 + i as i32 * 7, y);
                    ribbon.set_height(height);
                }
            }
            2 => {
                for (i, dot) in self.elements.iter().enumerate() {
                    let orbit = i / 18;
                    let tail = i as i32 % 18;
                    let radius = 72 + orbit as i32 * 50;
                    let direction = if orbit == 1 { -1 } else { 1 };
                    let angle =
                        direction * (phase * (3 - orbit as i32) + tail * 9) + orbit as i32 * 341;
                    let half = (3 + tail * 12 / 17) / 2;
                    dot.set_pos(
                        240 + wave(angle) * radius / 1024 - half,
                        195 + wave(angle + 256) * radius / 1024 - half,
                    );
                }
            }
            _ => {}
        }
        self.progress[self.scene].set_width((128 * elapsed / SCENE_MS).max(1) as i32);
    }

    fn select_scene(&mut self, scene: usize, now: u32) {
        self.scene = scene;
        self.started = now;
        self.title.set_text_static(Some(TITLES[scene]));
        self.caption.set_text_static(Some(CAPTIONS[scene]));
        self.chapter.set_text_static(Some(CHAPTERS[scene]));
        self.chapter
            .set_style_text_color(lvgl::color::hex(COLORS[scene * 2]), 0);
        self.elements.clear();
        if let Some(root) = self.scene_root.take() {
            // No handles or callbacks into the old scene remain.
            unsafe { root.delete() };
        }
        let root = object(self.screen.as_ref().unwrap(), 0, 280, 480, 390, INK);
        self.elements = build_scene(&root, scene);
        self.scene_root = Some(root);
        for i in 0..3 {
            self.progress[i].set_width(128);
            self.progress[i].set_style_bg_color(
                lvgl::color::hex(if i == scene { COLORS[i * 2] } else { 0x263149 }),
                0,
            );
        }
    }
}

impl Drop for ScreenDemo {
    fn drop(&mut self) {
        self.display.screen_load(self.previous.take().unwrap());
        // All child handles are private; the only callback owns just the advance flag.
        unsafe { self.screen.take().unwrap().delete() };
    }
}

fn build_scene(root: &LvObj, scene: usize) -> Vec<LvObj> {
    match scene {
        0 => (0..56)
            .map(|i| {
                let position = i * 1024 / 55;
                let bar = object(root, 44 + i * 7, 40, 7, 250, palette(position));
                bar.set_style_radius(3, 0);
                bar.set_style_bg_grad_color(lvgl::color::hex(palette(position + 128)), 0);
                bar.set_style_bg_grad_dir(LvGradDir::LV_GRAD_DIR_VER, 0);
                bar
            })
            .collect(),
        1 => {
            for (x, bg, fg) in [(36, 0x141d2e, WHITE), (248, WHITE, INK)] {
                let card = object(root, x, 20, 196, 200, bg);
                card.set_style_radius(20, 0);
                label(&card, c"Aa", 20, 16, lvgl::fonts::INTER_BOLD_48, fg);
                label(
                    &card,
                    c"BitBox03",
                    20,
                    90,
                    lvgl::fonts::INTER_REGULAR_24,
                    fg,
                );
                label(
                    &card,
                    c"0123456789",
                    20,
                    142,
                    lvgl::fonts::INTER_MEDIUM_20,
                    fg,
                );
            }
            for i in 0..17 {
                let value = (i * 255 / 16) as u32;
                object(root, 36 + i * 24, 246, 24, 58, value * 0x010101);
            }
            let pixels = (0..408 * 28)
                .map(|i| {
                    if i % 4 == 0 {
                        [0xff, 0xf6, 0xf3, 0xff]
                    } else {
                        [0x16, 0x0c, 0x08, 0xff]
                    }
                })
                .collect();
            let lines = lvgl::LvCanvas::new(root, pixels, 408, 28).unwrap();
            lines.set_pos(36, 328);
            Vec::new()
        }
        _ => {
            for radius in [72, 122, 172] {
                let ring = object(
                    root,
                    240 - radius,
                    195 - radius,
                    radius * 2,
                    radius * 2,
                    INK,
                );
                ring.set_style_radius(radius, 0);
                ring.set_style_bg_opa(0, 0);
                ring.set_style_border_width(1, 0);
                ring.set_style_border_color(lvgl::color::hex(0x263149), 0);
            }
            let core = object(root, 215, 170, 50, 50, WHITE);
            core.set_style_radius(25, 0);
            core.set_style_bg_grad_color(lvgl::color::hex(COLORS[1]), 0);
            core.set_style_bg_grad_dir(LvGradDir::LV_GRAD_DIR_VER, 0);
            (0..3)
                .flat_map(|orbit| (0..18).map(move |tail| (orbit, tail)))
                .map(|(orbit, tail)| {
                    let diameter = 3 + tail * 12 / 17;
                    let dot = object(
                        root,
                        0,
                        0,
                        diameter,
                        diameter,
                        dim(COLORS[orbit * 2], 24 + tail as u32 * 231 / 17),
                    );
                    dot.set_style_radius(diameter, 0);
                    dot
                })
                .collect()
        }
    }
}

fn style_object(obj: &LvObj, color: u32) {
    obj.remove_flag(LvObjFlag::LV_OBJ_FLAG_SCROLLABLE);
    obj.remove_flag(LvObjFlag::LV_OBJ_FLAG_CLICKABLE);
    obj.set_style_bg_color(lvgl::color::hex(color), 0);
    obj.set_style_bg_opa(255, 0);
    obj.set_style_border_width(0, 0);
    obj.set_style_radius(0, 0);
    obj.set_style_pad_top(0, 0);
    obj.set_style_pad_bottom(0, 0);
    obj.set_style_pad_left(0, 0);
    obj.set_style_pad_right(0, 0);
}

fn object(parent: &LvObj, x: i32, y: i32, width: i32, height: i32, color: u32) -> LvObj {
    let obj = LvObj::with_parent(parent).unwrap();
    style_object(&obj, color);
    obj.set_pos(x, y);
    obj.set_size(width, height);
    obj
}

fn label(
    parent: &LvObj,
    text: &'static CStr,
    x: i32,
    y: i32,
    font: LvFont,
    color: u32,
) -> BitboxLabel {
    let label = BitboxLabel::new(parent).unwrap();
    label.set_text_static(Some(text));
    label.set_style_text_font(font, 0);
    label.set_style_text_color(lvgl::color::hex(color), 0);
    label.set_pos(x, y);
    label.remove_flag(LvObjFlag::LV_OBJ_FLAG_CLICKABLE);
    label
}

fn dim(color: u32, brightness: u32) -> u32 {
    let channel = |shift: u32| ((color >> shift) & 255) * brightness / 255;
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn palette(position: i32) -> u32 {
    const SPECTRUM: [u32; 7] = [
        0x00ff85, 0x00e5ff, 0x2060ff, 0x9b20ff, 0xff20bd, 0xff4920, 0xffd900,
    ];
    let position = (position as usize).min(1023) * (SPECTRUM.len() - 1);
    let index = position / 1024;
    let fraction = (position % 1024) as u32;
    let channel = |shift: u32| {
        let a = (SPECTRUM[index] >> shift) & 255;
        let b = (SPECTRUM[index + 1] >> shift) & 255;
        (a * (1024 - fraction) + b * fraction) / 1024
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

// Integer sine approximation: one turn is 1024, amplitude is 1024.
fn wave(phase: i32) -> i32 {
    let phase = phase.rem_euclid(1024);
    let x = phase % 512;
    let product = x * (512 - x);
    let value = 16 * product * 1024 / (5 * 512 * 512 - 4 * product);
    if phase < 512 { value } else { -value }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_util::{
        ScriptedTouch, coords, lock_and_init, pump_for, take_flushed_areas,
    };

    fn geometry(demo: &ScreenDemo) -> Vec<[i32; 4]> {
        demo.display.refresh_now();
        demo.elements
            .iter()
            .chain(&demo.progress)
            .map(|obj| {
                let area = coords(obj);
                [area.x1, area.y1, area.x2, area.y2]
            })
            .collect()
    }

    fn within_fps_header(area: &lvgl::LvArea) -> bool {
        area.x1 >= 270 && area.x2 < 456 && area.y1 >= 30 && area.y2 < 80
    }

    #[test]
    fn test_screen_demo_navigation_and_cleanup() {
        let _lock = lock_and_init();
        let display = LvDisplay::get_default().unwrap();
        let previous = display.screen_active().unwrap().as_ptr();
        let mut demo = ScreenDemo::new(display, 0);
        let mut touch = ScriptedTouch::new();
        pump_for(40);
        assert_eq!(demo.scene, 0);

        // Tap over the artwork: decorative objects must not swallow the screen's click.
        for (expected, x, y) in [(1, 180, 475), (2, 100, 400), (0, 240, 475)] {
            touch.tap(x, y);
            demo.update(100);
            pump_for(40);
            assert_eq!(demo.scene, expected);
        }

        for cycle in 1..=60 {
            demo.update(100 + cycle * SCENE_MS);
            pump_for(20);
            assert_eq!(demo.scene, cycle as usize % 3);
        }
        drop(demo);
        pump_for(40);
        assert_eq!(
            LvDisplay::get_default()
                .unwrap()
                .screen_active()
                .unwrap()
                .as_ptr(),
            previous,
        );
    }

    #[test]
    fn test_screen_demo_update_defers_refresh() {
        let _lock = lock_and_init();
        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), 0);
        demo.update(33);
        assert!(take_flushed_areas().is_empty());
        demo.display.refresh_now();
        assert!(!take_flushed_areas().is_empty());
        demo.update(66);
        assert!(take_flushed_areas().is_empty());
        demo.display.refresh_now();
        assert!(!take_flushed_areas().is_empty());
    }

    #[test]
    fn test_screen_demo_tick_wrap() {
        let _lock = lock_and_init();
        let start = u32::MAX - 1000;
        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), start);
        demo.update(start.wrapping_add(SCENE_MS - 1));
        assert_eq!(demo.scene, 0);
        demo.update(start.wrapping_add(SCENE_MS));
        assert_eq!(demo.scene, 1);
        demo.update(start.wrapping_add(SCENE_MS + 1));
        assert_eq!(demo.scene, 1);
    }

    #[test]
    fn test_screen_demo_update_every_frame() {
        let _lock = lock_and_init();
        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), 0);
        for now in (8..=1000).step_by(8) {
            let previous = geometry(&demo);
            demo.update(now);
            assert_ne!(geometry(&demo), previous);
        }
    }

    #[test]
    fn test_update_fps() {
        let _lock = lock_and_init();
        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), 0);
        demo.update_fps(0, 100);
        demo.display.refresh_now();
        take_flushed_areas();
        for now in 1..1000 {
            demo.update_fps(now, 100);
        }
        assert_eq!(demo.fps.get_text().unwrap().to_str().unwrap(), "--.- FPS");
        demo.display.refresh_now();
        assert!(take_flushed_areas().is_empty());

        demo.update_fps(1000, 125);
        assert_eq!(demo.fps.get_text().unwrap().to_str().unwrap(), "25.0 FPS");
        demo.display.refresh_now();
        let areas = take_flushed_areas();
        assert!(!areas.is_empty());
        for area in areas {
            assert!(within_fps_header(&area));
        }

        demo.update_fps(2200, 155);
        assert_eq!(demo.fps.get_text().unwrap().to_str().unwrap(), "25.0 FPS");
        demo.display.refresh_now();
        assert!(take_flushed_areas().is_empty());

        demo.update_fps(3200, 155);
        assert_eq!(demo.fps.get_text().unwrap().to_str().unwrap(), "0.0 FPS");
    }

    #[test]
    fn test_update_fps_wrap() {
        let _lock = lock_and_init();
        let start = u32::MAX - 500;
        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), start);
        demo.update_fps(start, u32::MAX - 10);
        demo.update_fps(start.wrapping_add(1250), 29);
        assert_eq!(demo.fps.get_text().unwrap().to_str().unwrap(), "32.0 FPS");
    }

    #[test]
    fn test_screen_demo_redraw_stays_within_changing_regions() {
        let _lock = lock_and_init();
        for scene in [0, 2] {
            let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), 0);
            demo.select_scene(scene, 0);
            demo.update_fps(0, 0);
            demo.update(0);
            demo.display.refresh_now();
            take_flushed_areas();
            for (frame, now) in [8, 16, 83, 166, 1000, 2500, 9999].into_iter().enumerate() {
                demo.update_fps(now, frame as u32 + 1);
                demo.update(now);
                demo.display.refresh_now();
                let areas = take_flushed_areas();
                assert!(!areas.is_empty());
                for area in areas {
                    assert!(
                        (area.y1 >= 280 && area.y2 < 670)
                            || (area.y1 >= 776 && area.y2 < 779)
                            || within_fps_header(&area),
                        "scene {scene} at {now} ms redrew outside artwork/progress/FPS: {area:?}",
                    );
                }
            }
        }
    }

    #[test]
    fn test_screen_demo_update_skips_missed_frames() {
        let _lock = lock_and_init();
        let start = u32::MAX - 1000;
        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), start);
        for elapsed in (8..=2504).step_by(8) {
            demo.update(start.wrapping_add(elapsed));
        }
        let expected = geometry(&demo);
        drop(demo);

        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), start);
        demo.update(start.wrapping_add(2504));
        assert_eq!(geometry(&demo), expected);

        demo.update(start.wrapping_add(2 * SCENE_MS + 2504));
        assert_eq!(demo.scene, 2);
        assert_eq!(demo.started, start.wrapping_add(2 * SCENE_MS));
        let expected = geometry(&demo);
        drop(demo);

        let mut demo = ScreenDemo::new(LvDisplay::get_default().unwrap(), start);
        demo.update(start.wrapping_add(SCENE_MS));
        demo.update(start.wrapping_add(2 * SCENE_MS));
        demo.update(start.wrapping_add(2 * SCENE_MS + 2504));
        assert_eq!(geometry(&demo), expected);
    }
}
