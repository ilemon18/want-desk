// A duplication object belongs to a session. Only one thread at a time
// touches its immediate D3D context.
use crate::{platform::*, *};
use windows::{
    core::Interface,
    Win32::{
        Foundation::HMODULE,
        Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*, Dxgi::*},
        UI::WindowsAndMessaging::GetCursorPos,
    },
};
struct Desktop {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
}
impl Desktop {
    fn open(id: u32) -> Result<Self> {
        let (mut d, mut ctx) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d),
                None,
                Some(&mut ctx),
            )?;
            let device = d.context("D3D11")?;
            let context = ctx.context("D3D11 context")?;
            let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
            for i in 0..32 {
                let output = adapter.EnumOutputs(i)?;
                if output.GetDesc()?.Monitor.0 as u32 == id {
                    let dup = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                    return Ok(Self {
                        device,
                        context,
                        dup,
                        staging: None,
                    });
                }
            }
        }
        bail!("DXGI display")
    }
    fn next(&mut self, w: u32, h: u32) -> Result<Option<image::RgbaImage>> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        unsafe {
            match self.dup.AcquireNextFrame(16, &mut info, &mut resource) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                Err(e) => return Err(e.into()),
                Ok(()) => {}
            }
            let result = (|| -> Result<_> {
                let source = resource
                    .context("DXGI resource")?
                    .cast::<ID3D11Texture2D>()?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                source.GetDesc(&mut desc);
                ensure!(desc.Width == w && desc.Height == h && w <= 16384 && h <= 16384);
                if self.staging.is_none() {
                    desc.Usage = D3D11_USAGE_STAGING;
                    desc.BindFlags = 0;
                    desc.MiscFlags = 0;
                    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                    self.device
                        .CreateTexture2D(&desc, None, Some(&mut self.staging))?;
                }
                let dst = self.staging.as_ref().context("staging")?;
                self.context.CopyResource(dst, &source);
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                self.context
                    .Map(dst, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                let mut rgba = image::RgbaImage::new(w, h);
                // DXGI desktop duplication supplies BGRA8. RowPitch can include padding.
                for (y, row) in rgba.as_mut().chunks_exact_mut(w as usize * 4).enumerate() {
                    std::ptr::copy_nonoverlapping(
                        map.pData.cast::<u8>().add(y * map.RowPitch as usize),
                        row.as_mut_ptr(),
                        row.len(),
                    );
                }
                self.context.Unmap(dst, 0);
                for pixel in rgba.pixels_mut() {
                    pixel.0.swap(0, 2);
                    pixel.0[3] = 255
                }
                Ok(Some(rgba))
            })();
            self.dup.ReleaseFrame()?;
            result
        }
    }
}
#[derive(Default)]
pub struct Capture {
    desktop: Option<Desktop>,
    key: [u32; 5],
    last: Option<(V, Vec<u8>)>,
}
impl Capture {
    pub fn frame(&mut self, index: u32, q: &V) -> Result<(V, Vec<u8>)> {
        let meta = geometry(index)?;
        let key = [
            num(&meta, "id")?,
            num(&meta, "width")?,
            num(&meta, "height")?,
            num(q, "size")?,
            q["quality"].as_u64().unwrap_or(76).clamp(35, 95) as u32,
        ];
        if key != self.key {
            self.last = None;
            self.desktop = None;
            self.desktop = Desktop::open(key[0]).ok();
            self.key = key;
        }
        if let Some(d) = &mut self.desktop {
            match d.next(key[1], key[2]) {
                Ok(Some(img)) => {
                    self.last = Some(encode(meta, q, image::DynamicImage::ImageRgba8(img))?)
                }
                Ok(None) if q["cached"] == true && self.last.is_some() => {
                    let mut info = self.last.as_ref().unwrap().0.clone();
                    info["unchanged"] = json!(true);
                    return Ok((info, vec![]));
                }
                Ok(None) => {}
                Err(_) => {
                    self.desktop = None;
                    self.key = Default::default();
                    self.last = None
                }
            }
        }
        let (mut info, bytes) = if let Some(last) = &self.last {
            last.clone()
        } else {
            shot(index, q)?
        };
        let mut pos = Default::default();
        if unsafe { GetCursorPos(&mut pos) }.is_ok() {
            info["cursor"] = json!([
                pos.x as i64 - info["x"].as_i64().unwrap_or_default(),
                pos.y as i64 - info["y"].as_i64().unwrap_or_default()
            ]);
        }
        Ok((info, bytes))
    }
}
