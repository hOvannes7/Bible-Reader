//! Иконки приложения, которые пользователь может выбирать в настройках.
//!
//! Это настоящие `.ico` (9 размеров, от 16 до 256 px), лежащие в `assets/`.
//! Декодируются крейтом `image` (feature `ico`) и встраиваются в бинарь через
//! `include_bytes!`. Чтобы добавить вариант — положите файл в `assets/` и
//! добавьте строку в `VARIANTS`.

use egui::{Color32, ColorImage, IconData};
use std::sync::Arc;

/// Размер превью в настройках и шапке окна.
pub const SIZE: usize = 64;
/// Размер, который отдаём окну (панель задач, Alt+Tab).
pub const WINDOW_ICON_SIZE: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct IconVariant {
    pub id: &'static str,
    pub title: &'static str,
    bytes: &'static [u8],
}

pub const VARIANTS: &[IconVariant] = &[
    IconVariant {
        id: "book-1",
        title: "Книга с крестом",
        bytes: include_bytes!("../assets/icon-book-1.ico"),
    },
    IconVariant {
        id: "bible",
        title: "Библия",
        bytes: include_bytes!("../assets/icon-bible.ico"),
    },
    IconVariant {
        id: "cross",
        title: "Крест",
        bytes: include_bytes!("../assets/icon-cross.ico"),
    },
    IconVariant {
        id: "book-2",
        title: "Синяя книга",
        bytes: include_bytes!("../assets/icon-book-2.ico"),
    },
    IconVariant {
        id: "book-3",
        title: "Красная книга",
        bytes: include_bytes!("../assets/icon-book-3.ico"),
    },
];

/// Вариант по id; неизвестный/старый id (например, `gold-book`) → первый.
pub fn variant(variant: &str) -> IconVariant {
    VARIANTS
        .iter()
        .copied()
        .find(|v| v.id == variant)
        .unwrap_or(VARIANTS[0])
}

/// Декодирует `.ico` в RGBA нужного размера. `None` — если файл не разобрался.
fn decode(bytes: &[u8], size: usize) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let resized = if rgba.width() as usize == size && rgba.height() as usize == size {
        rgba
    } else {
        image::imageops::resize(&rgba, size as u32, size as u32, image::imageops::FilterType::Lanczos3)
    };
    let (w, h) = (resized.width() as usize, resized.height() as usize);
    Some(ColorImage::from_rgba_unmultiplied([w, h], resized.as_raw()))
}

/// Заглушка, если иконка почему-то не декодировалась.
fn fallback(size: usize) -> ColorImage {
    let mut px = vec![0u8; size * size * 4];
    let c = [91u8, 147, 247, 255];
    for y in 0..size {
        for x in 0..size {
            let i = (y * size + x) * 4;
            px[i..i + 4].copy_from_slice(&c);
        }
    }
    ColorImage::from_rgba_unmultiplied([size, size], &px)
}

/// Превью иконки (`SIZE`×`SIZE`) для настроек и шапки окна.
pub fn paint(variant_id: &str) -> ColorImage {
    let v = variant(variant_id);
    decode(v.bytes, SIZE).unwrap_or_else(|| fallback(SIZE))
}

/// Иконка для окна (`WINDOW_ICON_SIZE`×`WINDOW_ICON_SIZE`).
pub fn icon_data(variant_id: &str) -> Arc<IconData> {
    let v = variant(variant_id);
    let img = decode(v.bytes, WINDOW_ICON_SIZE)
        .unwrap_or_else(|| fallback(WINDOW_ICON_SIZE));
    Arc::new(IconData {
        rgba: img.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b(), p.a()]).collect(),
        width: img.size[0] as u32,
        height: img.size[1] as u32,
    })
}

/// Обновляет большой значок окна (панель задач, Alt+Tab): winit через
/// `ViewportCommand::Icon` меняет только маленький, поэтому HICON большого
/// размера делаем сами и шлём `WM_SETICON`/`ICON_BIG` активному окну.
#[cfg(windows)]
pub fn set_big_window_icon(variant_id: &str, size: usize) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIcon, SendMessageW, ICON_BIG, WM_SETICON};
    let v = variant(variant_id);
    let Some(img) = decode(v.bytes, size) else {
        return;
    };
    let n = size * size;
    let mut and_mask = Vec::with_capacity(n);
    let mut bgra = Vec::with_capacity(n * 4);
    for p in &img.pixels {
        and_mask.push(p.a().wrapping_sub(u8::MAX));
        bgra.extend_from_slice(&[p.b(), p.g(), p.r(), p.a()]);
    }
    unsafe {
        let hwnd = GetActiveWindow();
        if hwnd == 0 {
            return;
        }
        let hicon = CreateIcon(
            0,
            size as i32,
            size as i32,
            1,
            32,
            and_mask.as_ptr(),
            bgra.as_ptr(),
        );
        if hicon == 0 {
            return;
        }
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, hicon);
    }
}

/// Неиспользуемый в рантайме хелпер: гарантирует, что типы `Color32`/`ColorImage`
/// не «уедут» при рефакторинге.
#[allow(dead_code)]
pub fn _color(_: Color32) {}
