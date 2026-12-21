use super::*;
use windows::Win32::{Foundation::HWND as Handle, System::Com::*, UI::Accessibility::*};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub dpi: u32,
}

fn space(left: i32, right: i32, mut taken: Vec<(i32, i32)>, margin: i32) -> Option<(i32, i32)> {
    taken.retain(|&(a, b)| a < b && a < right && b > left);
    if taken.len() < 2 {
        return None;
    }
    taken.sort_unstable();
    let mut edge = left;
    let mut spans = Vec::new();
    for (a, b) in taken {
        if a - edge > margin * 2 {
            spans.push((edge + margin, a - margin))
        }
        edge = edge.max(b);
    }
    // Prefer the rightmost suitable gap, with room for a compact profile on crowded bars.
    spans
        .iter()
        .rev()
        .copied()
        .find(|(a, b)| b - a >= 130)
        .or_else(|| {
            spans
                .into_iter()
                .filter(|(a, b)| b - a >= 70)
                .max_by_key(|(a, b)| b - a)
        })
}
pub fn bar(monitor: usize) -> HWND {
    unsafe {
        let mut bar = FindWindowW(w!("Shell_TrayWnd"), null());
        if monitor > 0 {
            let mut other = null_mut();
            for _ in 0..monitor.min(32) {
                other = FindWindowExW(null_mut(), other, w!("Shell_SecondaryTrayWnd"), null());
                if other.is_null() {
                    return bar;
                }
            }
            bar = other;
        }
        bar
    }
}
pub fn bounds(bar: HWND) -> Option<Area> {
    unsafe {
        let mut r = RECT::default();
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if bar.is_null()
            || IsWindowVisible(bar) == 0
            || GetWindowRect(bar, &mut r) == 0
            || GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), &mut m) == 0
        {
            return None;
        }
        let screen = m.rcMonitor;
        let f = GetForegroundWindow();
        let mut fr = RECT::default();
        if f != bar
            && f != GetDesktopWindow()
            && f != GetShellWindow()
            && GetWindowRect(f, &mut fr) != 0
            && fr.left <= screen.left
            && fr.right >= screen.right
            && fr.top <= screen.top
            && fr.bottom >= screen.bottom
        {
            let mut class = [0u16; 64];
            let n = GetClassNameW(f, class.as_mut_ptr(), 64);
            if !matches!(
                String::from_utf16_lossy(&class[..n as usize]).as_str(),
                "WorkerW" | "Progman"
            ) {
                return None;
            }
        }
        let h = r.bottom - r.top;
        if !(18..=300).contains(&h)
            || r.top < screen.top
            || r.bottom > screen.bottom
            || r.right - r.left < 200
        {
            return None;
        }
        Some(Area {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h,
            dpi: GetDpiForWindow(bar).max(96),
        })
    }
}
pub struct Layout {
    automation: Option<IUIAutomation>,
    initialized: bool,
}
impl Layout {
    pub fn new() -> Self {
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            Self {
                initialized,
                automation: CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok(),
            }
        }
    }
    pub fn measure(&self, hwnd: HWND, area: Area) -> Option<Area> {
        let api = self.automation.as_ref()?;
        unsafe {
            let root = api.ElementFromHandle(Handle(hwnd)).ok()?;
            let request = api.CreateCacheRequest().ok()?;
            request.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
            let nodes = root
                .FindAllBuildCache(
                    TreeScope_Descendants,
                    &api.CreateTrueCondition().ok()?,
                    &request,
                )
                .ok()?;
            let mut ranges = vec![];
            for n in 0..nodes.Length().ok()? {
                let r = nodes.GetElement(n).ok()?.CachedBoundingRectangle().ok()?;
                if r.bottom <= area.y || r.top >= area.y + area.h || r.right - r.left >= area.w - 2
                {
                    continue;
                }
                ranges.push((r.left, r.right));
            }
            let (x, end) = space(area.x, area.x + area.w, ranges, (area.dpi / 16) as i32)?;
            Some(Area {
                x,
                w: end - x,
                ..area
            })
        }
    }
}
impl Drop for Layout {
    fn drop(&mut self) {
        drop(self.automation.take());
        if self.initialized {
            unsafe { CoUninitialize() }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_tray_and_external_widgets() {
        assert_eq!(
            space(0, 3440, vec![(0, 1951), (2719, 2928), (2932, 3440)], 6),
            Some((1957, 2713))
        );
        assert_eq!(
            space(-1920, 0, vec![(-1920, -750), (-340, 0)], 12),
            Some((-738, -352))
        );
        assert_eq!(space(0, 800, vec![(0, 560), (600, 800)], 5), None);
    }
}
