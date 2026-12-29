use crate::{platform::*, *};
use std::ffi::c_void;
extern "C" {
    fn np_start(
        screen: u32,
        width: u32,
        height: u32,
        fps: i32,
        quality: i32,
        avc: i32,
    ) -> *mut c_void;
    fn np_frame(
        p: *mut c_void,
        cached: i32,
        buf: *mut c_void,
        copy: extern "C" fn(*mut c_void, *const u8, usize),
    ) -> i32;
    fn np_stop(p: *mut c_void);
    fn np_permissions() -> i32;
    fn np_request();
}
pub fn permissions() -> i32 {
    unsafe { np_permissions() }
}
pub fn open_permission(kind: &str) -> Result<()> {
    let pane = match kind {
        "screen" => {
            unsafe { np_request() };
            "Privacy_ScreenCapture"
        }
        "access" => "Privacy_Accessibility",
        _ => bail!("未知权限"),
    };
    std::process::Command::new("/usr/bin/open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ))
        .spawn()?;
    Ok(())
}
struct Stream(*mut c_void);
// All access is serialized by the session mutex, and the native callback
// publishes immutable NSData through an atomic Objective-C property.
unsafe impl Send for Stream {}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe { np_stop(self.0) }
    }
}
#[derive(Default)]
pub struct Capture {
    key: [u32; 6],
    stream: Option<Stream>,
    retry: Option<Instant>,
    failures: u32,
    last: Option<Instant>,
}
impl Capture {
    pub fn frame(&mut self, index: u32, q: &V) -> Result<(V, Vec<u8>)> {
        let mut meta = geometry(index)?;
        let scale = meta["scale"].as_f64().unwrap_or(1.);
        let w = (num(&meta, "width")? as f64 * scale) as u32;
        let h = (num(&meta, "height")? as f64 * scale) as u32;
        ensure!(w > 0 && h > 0);
        let max = num(q, "size")?.clamp(360, 2160);
        let ratio = (max as f64 / h as f64).min(1.).min(8192. / w as f64);
        let width = (w as f64 * ratio) as u32;
        let height = (h as f64 * ratio) as u32;
        let avc = q["avc"] == true && width % 2 == 0 && height % 2 == 0;
        let key = [
            num(&meta, "id")?,
            width,
            height,
            q["fps"].as_u64().unwrap_or(30).clamp(1, 60) as u32,
            q["quality"].as_u64().unwrap_or(78).clamp(35, 95) as u32,
            avc as u32,
        ];
        let now = Instant::now();
        if self.key != key
            || self
                .last
                .is_some_and(|t| now.duration_since(t) > Duration::from_secs(10))
        {
            *self = Self::default();
        }
        self.last = Some(now);
        if self.stream.is_none() && self.retry.is_none_or(|t| now >= t) {
            self.stream = None;
            let p = unsafe {
                np_start(
                    key[0],
                    width,
                    height,
                    key[3] as i32,
                    key[4] as i32,
                    key[5] as i32,
                )
            };
            if !p.is_null() {
                self.stream = Some(Stream(p))
            }
            self.key = key;
        }
        if let Some(stream) = &self.stream {
            extern "C" fn copy(dst: *mut c_void, data: *const u8, len: usize) {
                // np_frame retains the NSData throughout this synchronous copy.
                if len > 0 && len <= 32 << 20 {
                    unsafe {
                        (*dst.cast::<Vec<u8>>())
                            .extend_from_slice(std::slice::from_raw_parts(data, len))
                    }
                }
            }
            let mut bytes = vec![];
            let changed = unsafe {
                np_frame(
                    stream.0,
                    (q["cached"] == true) as i32,
                    (&mut bytes as *mut Vec<u8>).cast(),
                    copy,
                )
            };
            if changed == 0 || !bytes.is_empty() {
                self.failures = 0;
                self.retry = None;
                if changed == 0 {
                    meta["unchanged"] = json!(true);
                }
                meta["avc"] = json!(avc);
                meta["pixels"] = json!([w, h]);
                meta["frame_size"] = json!([width, height]);
                return Ok((meta, bytes));
            }
            self.stream = None;
        }
        if self.retry.is_none_or(|t| now >= t) {
            self.retry = Some(Instant::now() + Duration::from_secs(1 << self.failures.min(3)));
            self.failures = self.failures.saturating_add(1);
        }
        let (mut m, b) = shot(index, q)?;
        m["fallback"] = json!(if permissions() & 1 == 0 {
            "请检查录屏权限"
        } else {
            "原生采集不可用，正在重试"
        });
        Ok((m, b))
    }
}
