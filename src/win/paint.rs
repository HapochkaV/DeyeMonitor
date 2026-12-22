use super::*;
use area::Area;
use style::{Cell, Profile, Rgb};
fn font(name: &str, height: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            0,
            0,
            ANTIALIASED_QUALITY as _,
            0,
            wide(name).as_ptr(),
        )
    }
}
pub fn read_font(name: &str) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let f = font(name, 15, 400);
        let prev = SelectObject(dc, f);
        let n = GetFontData(dc, 0, 0, null_mut(), 0);
        let mut out = None;
        if n > 0 && n < 15_000_000 {
            let mut bytes = vec![0; n as usize];
            if GetFontData(dc, 0, 0, bytes.as_mut_ptr().cast(), n) == n
                && (bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"OTTO"))
            {
                out = Some(bytes)
            }
        }
        SelectObject(dc, prev);
        DeleteObject(f);
        DeleteDC(dc);
        out
    }
}
struct Part {
    font: HFONT,
    text: Vec<u16>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: Rgb,
}
impl Drop for Part {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.font);
        }
    }
}
struct Image {
    parts: Vec<Part>,
    dividers: Vec<i32>,
    w: i32,
    h: i32,
}
fn layout(dc: HDC, cells: &[Cell], p: &Profile, k: f32) -> Image {
    let px = |n: f32| (n * k).round() as i32;
    let gap = px(p.gap);
    let pad = px(p.padding);
    let mut x = pad;
    let mut h = 0;
    let mut parts = vec![];
    let mut dividers = vec![];
    for (index, cell) in cells.iter().enumerate() {
        if index != 0 {
            dividers.push(x + gap / 2);
            x += gap
        }
        let mut row: [Part; 3] = std::array::from_fn(|j| {
            let font = font(
                &p.font,
                px(cell.sizes[j]).max(5),
                if j == 1 {
                    p.weight
                } else {
                    (p.weight - 100).max(100)
                },
            );
            let text: Vec<u16> = cell.parts[j].encode_utf16().collect();
            let mut size = SIZE::default();
            if !text.is_empty() {
                unsafe {
                    let prev = SelectObject(dc, font);
                    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as _, &mut size);
                    SelectObject(dc, prev);
                }
            }
            Part {
                font,
                text,
                x: 0,
                y: 0,
                w: size.cx,
                h: size.cy,
                color: cell.colors[j],
            }
        });
        let two = cell.layout == 0 && row[0].w > 0;
        let space = if row[2].w > 0 && row[1].w > 0 && cell.parts[2] != "%" {
            px(3.)
        } else {
            0
        };
        let lg = if !two && row[0].w > 0 { px(4.) } else { 0 };
        let val = row[1].w + space + row[2].w;
        let width = px(cell.min_width).max(if two {
            row[0].w.max(val)
        } else {
            row[0].w + lg + val
        });
        let top = if two { row[0].h + px(p.row_gap) } else { 0 };
        let height = (top + row[1].h.max(row[2].h)).max(row[0].h);
        let inset = px(cell.padding);
        let align = |n| x + inset + (width - n) * i32::from(p.align) / 2;
        row[0].x = align(if two { row[0].w } else { row[0].w + lg + val });
        row[1].x = if two {
            align(val)
        } else {
            row[0].x + row[0].w + lg
        };
        row[2].x = row[1].x + row[1].w + space;
        for (j, mut part) in row.into_iter().enumerate() {
            if part.w == 0 {
                continue;
            }
            part.y = if two && j == 0 {
                -height / 2
            } else {
                (top - part.h) / 2
            };
            parts.push(part)
        }
        x += width + 2 * inset;
        h = h.max(height);
    }
    Image {
        parts,
        dividers,
        w: x + pad,
        h: h + 2 * pad,
    }
}
// BGRA pixels supplied to UpdateLayeredWindow must be premultiplied.
fn mix([r, g, b]: Rgb, a: u32, base: u32) -> u32 {
    let channel =
        |n: u8, shift: u32| (u32::from(n) * a + ((base >> shift) & 255) * (255 - a) + 127) / 255;
    (channel(255, 24) << 24) | (channel(r, 16) << 16) | (channel(g, 8) << 8) | channel(b, 0)
}
pub fn show(hwnd: HWND, c: &Config, cells: &[Cell], free: Area) -> bool {
    unsafe {
        let p = c.profile();
        let dpi = free.dpi as f32 / 96.;
        let k = dpi * p.scale / 100.;
        let px = |v: f32| (v * k).round() as i32;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let mut image = layout(dc, cells, p, k);
        let w = (if p.width > 0. { px(p.width) } else { image.w })
            .clamp(px(p.min_width), px(p.max_width))
            .min(free.w);
        let h = (if p.height > 0. { px(p.height) } else { image.h }).min(free.h);
        if w < 10 || h < 8 {
            DeleteDC(dc);
            return false;
        }
        if image.w > w || image.h > h {
            let scale = (w as f32 / image.w as f32).min(h as f32 / image.h as f32);
            if k * scale < 0.46 {
                DeleteDC(dc);
                return false;
            }
            image = layout(dc, cells, p, k * scale * 0.98);
            if image.w > w + 2 || image.h > h + 2 {
                DeleteDC(dc);
                return false;
            }
        }
        let dx = (w - image.w) * i32::from(p.align) / 2;
        let origin = POINT {
            x: ((if c.left { free.x } else { free.x + free.w - w }) + c.x)
                .clamp(free.x, free.x + free.w - w),
            y: (free.y + (free.h - h) / 2 + c.y).clamp(free.y, free.y + free.h - h),
        };
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return false;
        }
        let old = SelectObject(dc, bitmap);
        let count = (w * h) as usize;
        std::ptr::write_bytes(bits, 0, count * 4);
        SetTextColor(dc, 0xffffff);
        SetBkMode(dc, TRANSPARENT as i32);
        for a in &image.parts {
            let prev = SelectObject(dc, a.font);
            TextOutW(
                dc,
                a.x + dx,
                a.y + h / 2,
                a.text.as_ptr(),
                a.text.len() as _,
            );
            SelectObject(dc, prev);
        }
        GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), count);
        let coverage: Vec<u8> = pixels.iter().map(|v| *v as u8).collect();
        let rad = px(p.radius).min(w.min(h) / 2);
        let edge = px(p.border);
        let div = px(p.divider);
        for y in 0..h {
            for x in 0..w {
                let u = x.min(w - 1 - x);
                let v = y.min(h - 1 - y);
                let distance = |(n, r): (i32, i32)| (r - n).max(0).pow(2);
                let r2 = distance((u, rad)) + distance((v, rad));
                let color = if r2 > rad * rad {
                    0
                } else if edge > 0 && (u < edge || v < edge || r2 > (rad - edge).max(0).pow(2)) {
                    mix(p.border_color, 255, 0)
                } else if div > 0
                    && v >= h / 5
                    && image
                        .dividers
                        .iter()
                        .any(|d| (0..div).contains(&(x - d - dx + div / 2)))
                {
                    mix(p.divider_color, 255, 0)
                } else if p.transparent {
                    1 << 24
                } else {
                    mix(p.background, 255, 0)
                };
                pixels[(y * w + x) as usize] = color;
            }
        }
        for a in &image.parts {
            let x = a.x + dx;
            let y = a.y + h / 2;
            for j in y.max(0)..(y + a.h).min(h) {
                for i in x.max(0)..(x + a.w).min(w) {
                    let idx = (j * w + i) as usize;
                    pixels[idx] = mix(a.color, u32::from(coverage[idx]), pixels[idx]);
                }
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: p.opacity,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        // Child positions use the parent client area, while the layout uses screen pixels.
        let mut position = origin;
        if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD != 0 {
            ScreenToClient(GetParent(hwnd), &mut position);
        }
        let result = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &position,
            &SIZE { cx: w, cy: h },
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) != 0;
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_dpi_fonts_and_bounds() {
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Test"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            let mut c = Config::default();
            let snapshot = engine::Snapshot {
                reading: engine::demo(10).unwrap(),
                online: true,
                ..Default::default()
            };
            for (dpi, h) in [(96, 40), (96, 48), (120, 60), (144, 72), (192, 96)] {
                for font in ["Segoe UI", "Arial", "Consolas"] {
                    c.profile_mut().font = font.to_owned();
                    for scale in [50., 100., 150., 200.] {
                        c.profile_mut().scale = scale;
                        c.x = 320;
                        c.y = -40;
                        let cells = style::render(&c, &snapshot, dpi == 96);
                        let free = Area {
                            x: 500,
                            y: 1200,
                            w: 650,
                            h,
                            dpi,
                        };
                        assert!(show(hwnd, &c, &cells, free), "{dpi} {h} {font} {scale}");
                        let mut rect = RECT::default();
                        assert_ne!(GetWindowRect(hwnd, &mut rect), 0);
                        assert!(
                            rect.left >= 500
                                && rect.right <= 1150
                                && rect.top >= 1200
                                && rect.bottom <= 1200 + h
                        );
                    }
                }
            }
            DestroyWindow(hwnd);
        }
    }
    #[test]
    fn transparent_pixels() {
        assert_eq!(mix([255, 0, 0], 128, 0), 0x80800000);
        assert_eq!(mix([0, 0, 0], 0, 0x12345678), 0x12345678)
    }
}
