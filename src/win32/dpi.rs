use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// Enables Per-Monitor V2 DPI awareness so all monitor work areas and window rects
/// use true physical pixels across mixed-DPI multi-monitor setups.
pub fn init_dpi_awareness() {
    unsafe {
        if let Err(err) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
            tracing::warn!("SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) failed: {err}");
        }
    }
}
