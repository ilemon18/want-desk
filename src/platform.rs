use crate::*;
use enigo::{Axis, Button, Direction::*, Enigo, Key, Keyboard, Mouse};
use image::{codecs::jpeg::JpegEncoder, DynamicImage};
use xcap::Monitor;
pub fn num(v: &V, k: &str) -> Result<u32> {
    Ok(v[k]
        .as_u64()
        .with_context(|| format!("missing {k}"))?
        .try_into()?)
}
pub fn s<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn monitor(index: u32) -> Result<Monitor> {
    Monitor::all()?
        .get(index as usize)
        .cloned()
        .context("显示器不可用")
}
fn info(m: &Monitor) -> Result<V> {
    Ok(
        json!({"id":m.id()?,"name":m.name()?,"width":m.width()?,"height":m.height()?,"scale":m.scale_factor()?,"x":m.x()?,"y":m.y()?}),
    )
}
pub fn geometry(index: u32) -> Result<V> {
    info(&monitor(index)?)
}
pub fn displays() -> Result<V> {
    Ok(V::Array(
        Monitor::all()?.iter().map(info).collect::<Result<_>>()?,
    ))
}
pub fn shot(i: u32, q: &V) -> Result<(V, Vec<u8>)> {
    let m = monitor(i)?;
    encode(info(&m)?, q, DynamicImage::ImageRgba8(m.capture_image()?))
}
pub fn encode(mut meta: V, q: &V, mut img: DynamicImage) -> Result<(V, Vec<u8>)> {
    let (w, h) = (img.width(), img.height());
    if q["op"] == "screenshot_region" {
        let (x, y, a, b) = (
            num(q, "x")?,
            num(q, "y")?,
            num(q, "width")?,
            num(q, "height")?,
        );
        ensure!(x < w && y < h && a > 0 && b > 0 && a <= w - x && b <= h - y);
        img = img.crop_imm(x, y, a, b);
    }
    let mut bytes = vec![];
    if q["op"] == "frame" {
        let n = num(q, "size")?.clamp(360, 2160);
        if img.height() > n {
            img = img.thumbnail(n * 3, n)
        }
        JpegEncoder::new_with_quality(
            &mut bytes,
            q["quality"].as_u64().unwrap_or(76).clamp(35, 95) as u8,
        )
        .encode_image(&img.to_rgb8())?;
    } else {
        img.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )?;
    }
    ensure!(bytes.len() <= 32 << 20);
    meta["pixels"] = json!([w, h]);
    meta["frame_size"] = json!([img.width(), img.height()]);
    Ok((meta, bytes))
}
fn key(k: &str) -> Result<Key> {
    Ok(match k.to_lowercase().as_str() {
        "cmd" | "meta" | "win" => Key::Meta,
        "primary" => {
            if cfg!(windows) {
                Key::Control
            } else {
                Key::Meta
            }
        }
        "ctrl" | "control" => Key::Control,
        "alt" | "option" => Key::Alt,
        "shift" => Key::Shift,
        "tab" => Key::Tab,
        "return" | "enter" => Key::Return,
        "backspace" => Key::Backspace,
        "escape" | "esc" => Key::Escape,
        "space" => Key::Space,
        "arrowleft" | "left" => Key::LeftArrow,
        "arrowright" | "right" => Key::RightArrow,
        "up" | "arrowup" => Key::UpArrow,
        "down" | "arrowdown" => Key::DownArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "delete" => Key::Delete,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        c if c.len() == 1 => Key::Unicode(c.chars().next().unwrap()),
        _ => bail!("未知按键 {k}"),
    })
}
pub fn point(meta: &V, q: &V, x: &str, y: &str) -> Result<(i32, i32)> {
    let axis = |field: &str, origin: &str, size: &str, index: usize| -> Result<i32> {
        let p = num(q, field)?;
        let n = meta["pixels"][index].as_u64().context("pixels")?;
        ensure!((p as u64) < n);
        Ok((meta[origin].as_i64().context("origin")?
            + (p as u64 * num(meta, size)? as u64 / n) as i64)
            .try_into()?)
    };
    Ok((axis(x, "x", "width", 0)?, axis(y, "y", "height", 1)?))
}
pub fn input(e: &mut Enigo, q: &V, meta: &V) -> Result<()> {
    let b = match s(q, "button") {
        "right" => Button::Right,
        "middle" => Button::Middle,
        _ => Button::Left,
    };
    let op = s(q, "op");
    if matches!(
        op,
        "mouse_move" | "click" | "double_click" | "down" | "up" | "drag"
    ) {
        let (x, y) = point(meta, q, "x", "y")?;
        position(e, x, y)?;
    }
    match op {
        "mouse_move" => {}
        "down" => e.button(b, Press)?,
        "up" => e.button(b, Release)?,
        "click" => e.button(b, Click)?,
        "double_click" => {
            e.button(b, Click)?;
            e.button(b, Click)?
        }
        "drag" => {
            let (x, y) = point(meta, q, "to_x", "to_y")?;
            e.button(b, Press)?;
            let r = position(e, x, y);
            e.button(b, Release)?;
            r?
        }
        "scroll" => e.scroll(
            q["delta"].as_i64().context("delta")?.clamp(-120, 120) as i32,
            Axis::Vertical,
        )?,
        "type_text" => {
            let t = s(q, "text");
            ensure!(t.len() <= 4096);
            e.text(t)?
        }
        "press_key" => e.key(key(s(q, "key"))?, Click)?,
        "hotkey" => {
            let keys = q["keys"].as_array().context("keys")?;
            ensure!((1..=6).contains(&keys.len()));
            let keys = keys
                .iter()
                .map(|k| key(k.as_str().unwrap_or("")))
                .collect::<Result<Vec<_>>>()?;
            for &k in &keys {
                e.key(k, Press)?
            }
            for &k in keys.iter().rev() {
                e.key(k, Release)?
            }
        }
        _ => bail!("unsupported action"),
    };
    Ok(())
}
pub(crate) const UI_UNAVAILABLE: &str = "无法读取系统控件，请检查前台应用是否支持辅助功能";
pub(crate) const UI_TIMEOUT: &str = "系统控件请求超时";
pub(crate) const UI_NO_WINDOW: &str = "没有可读取的前台窗口";
#[cfg(target_os = "macos")]
pub(crate) const UI_DENIED: &str =
    "系统拒绝访问控件，请在被控端检查辅助功能和自动化中的系统事件权限";
#[cfg(not(target_os = "macos"))]
pub(crate) const UI_DENIED: &str = "系统拒绝访问控件，请检查被控端窗口权限";

// Never send raw script errors (which can contain field values) over the wire.
fn ui_error(stderr: &[u8], op: &str) -> &'static str {
    let message = String::from_utf8_lossy(stderr).to_lowercase();
    if [
        "-1743",
        "-25211",
        "permission denied",
        "not allowed",
        "not authorized",
        "access is denied",
        "access denied",
        "unauthorizedaccessexception",
        "0x80070005",
        "不允许",
        "无权",
        "拒绝访问",
        "未获授权",
    ]
    .iter()
    .any(|s| message.contains(s))
    {
        UI_DENIED
    } else if message.contains("protected field") {
        "禁止操作受保护的输入框"
    } else if message.contains("no foreground window") {
        UI_NO_WINDOW
    } else if message.contains("window not found") {
        "未找到指定窗口，请重新列出窗口"
    } else if message.contains("stale element") || message.contains("element not found") {
        "控件已变化或未找到，请重新读取界面"
    } else if message.contains("not editable") {
        "目标控件不可编辑"
    } else if matches!(op, "act_ui" | "click_element" | "focus_window") {
        "控件操作结果未知，请先检查画面，勿重复操作"
    } else {
        UI_UNAVAILABLE
    }
}

pub async fn accessibility(q: &V, c: &quinn::Connection) -> Result<V> {
    let op = s(q, "op");
    let name = s(q, "name");
    ensure!(name.len() < 512);
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut cmd = tokio::process::Command::new("/usr/bin/osascript");
        cmd.args(["-l", "JavaScript", "-e", include_str!("ax.js")]);
        cmd
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = tokio::process::Command::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        );
        cmd.creation_flags(0x08000000).args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("uia.ps1"),
        ]);
        cmd
    };
    cmd.kill_on_drop(true).env("NP_OP", op).env("NP_NAME", name);
    if matches!(op, "act_ui" | "manage_window") {
        cmd.env("NP_ACTION", q.to_string());
    }
    let result = tokio::select! {_=c.closed()=>bail!("closed"),r=tokio::time::timeout(Duration::from_secs(10),cmd.output())=>r.context(UI_TIMEOUT)?.context(UI_UNAVAILABLE)?};
    if !result.status.success() {
        // Localized System Events errors may omit a recognizable permission code.
        #[cfg(target_os = "macos")]
        ensure!(stream::permissions() & 2 != 0, "{UI_DENIED}");
        bail!("{}", ui_error(&result.stderr, op));
    }
    serde_json::from_slice(&result.stdout).context(UI_UNAVAILABLE)
}

#[cfg(windows)]
fn position(_: &mut Enigo, x: i32, y: i32) -> Result<()> {
    #[link(name = "user32")]
    extern "system" {
        fn SetCursorPos(x: i32, y: i32) -> i32;
    }
    ensure!(unsafe { SetCursorPos(x, y) } != 0, "SetCursorPos failed");
    Ok(())
}
#[cfg(target_os = "macos")]
fn position(e: &mut Enigo, x: i32, y: i32) -> Result<()> {
    e.move_mouse(x, y, enigo::Coordinate::Abs)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ui_failures_are_classified_without_disclosing_script_output() {
        assert_eq!(ui_error(b"System Events (-1743)", "inspect_ui"), UI_DENIED);
        assert_eq!(
            ui_error(b"UnauthorizedAccessException", "windows"),
            UI_DENIED
        );
        assert_eq!(
            ui_error(b"No foreground window", "inspect_ui"),
            UI_NO_WINDOW
        );
        assert_eq!(ui_error(b"private user data", "inspect_ui"), UI_UNAVAILABLE);
        assert!(ui_error(b"Protected field", "act_ui").contains("禁止"));
        assert!(ui_error(b"Stale element", "act_ui").contains("重新读取"));
        assert!(ui_error(b"private user data", "click_element").contains("勿重复"));
    }
    #[test]
    fn screenshot_crop_and_frame_scale() -> Result<()> {
        let mut img = image::RgbaImage::new(800, 480);
        img.put_pixel(42, 20, image::Rgba([21, 40, 99, 255]));
        let img = DynamicImage::ImageRgba8(img);
        let q = json!({"op":"screenshot_region","x":42,"y":20,"width":100,"height":75});
        let (m, b) = encode(json!({}), &q, img.clone())?;
        assert_eq!(m["pixels"], json!([800, 480]));
        let crop = image::load_from_memory(&b)?.to_rgba8();
        assert_eq!(crop.dimensions(), (100, 75));
        assert_eq!(crop.get_pixel(0, 0).0, [21, 40, 99, 255]);
        let mut bad = q;
        bad["x"] = json!(u32::MAX);
        assert!(encode(json!({}), &bad, img.clone()).is_err());
        let (m, b) = encode(json!({}), &json!({"op":"frame","size":360}), img)?;
        assert_eq!(m["frame_size"], json!([600, 360]));
        assert_eq!(image::guess_format(&b)?, image::ImageFormat::Jpeg);
        Ok(())
    }
    #[test]
    #[ignore = "manual software JPEG timing, no screen access"]
    fn jpeg_baseline() -> Result<()> {
        for h in [720, 1080] {
            let w = h * 16 / 9;
            let image = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(w, h, |x, y| {
                image::Rgba([
                    (x / 16) as u8,
                    (y / 8) as u8,
                    if (x + y) % 32 < 2 { 0 } else { 210 },
                    255,
                ])
            }));
            let mut times = Vec::new();
            let query = json!({"op":"frame","size":h,"quality":78});
            for i in 0..6 {
                let source = image.clone();
                let start = Instant::now();
                let (_, bytes) = encode(json!({}), &query, source)?;
                let encoded = start.elapsed();
                let start = Instant::now();
                let decoded = image::load_from_memory(&bytes)?.into_rgba8();
                let elapsed = start.elapsed();
                assert_eq!(decoded.dimensions(), (w, h));
                if i > 0 {
                    times.push((encoded.as_micros(), elapsed.as_micros(), bytes.len()))
                }
            }
            times.sort_by_key(|v| v.0);
            let (enc, _, bytes) = times[2];
            times.sort_by_key(|v| v.1);
            eprintln!(
                "{w}x{h} JPEG Q78 {bytes} bytes, median encode {enc} us, decode {} us",
                times[2].1
            );
        }
        Ok(())
    }
    #[test]
    fn mapping() {
        assert_eq!(
            key("primary").unwrap(),
            if cfg!(windows) {
                Key::Control
            } else {
                Key::Meta
            }
        );
        assert!(key("unsupported").is_err());
    }
}
