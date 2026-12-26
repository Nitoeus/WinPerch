//! Picture of a screen taken from the graphics card. A game that has the screen to itself comes out black or old when
//! copied the usual way.

use super::shot::Canvas;
use windows::Win32::Foundation::{E_FAIL, HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Error, Interface, Result};

/// The first frame may hold only the cursor; how many are looked at and how long each is waited for.
const TRIES: u32 = 5;
const WAIT_MS: u32 = 200;

fn failed(why: &str) -> Error {
    Error::new(E_FAIL, why)
}

/// The screen that stands exactly at `at`.
pub(super) fn grab(at: RECT) -> Result<Canvas> {
    unsafe {
        let (adapter, output) = find(at)?;
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
        let (device, context) = device.zip(context).ok_or_else(|| failed("no graphics device"))?;
        let copy = output.DuplicateOutput(&device)?;
        for _ in 0..TRIES {
            let (mut info, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match copy.AcquireNextFrame(WAIT_MS, &mut info, &mut frame) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                other => other?,
            }
            if let Some(frame) = frame.filter(|_| info.LastPresentTime != 0) {
                return read(&device, &context, &frame.cast()?, at);
            }
            copy.ReleaseFrame()?;
        }
        Err(failed("the screen gave no picture"))
    }
}

unsafe fn find(at: RECT) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for adapter in (0..).map_while(|i| factory.EnumAdapters1(i).ok()) {
            for output in (0..).map_while(|i| adapter.EnumOutputs(i).ok()) {
                let d = output.GetDesc()?;
                if d.DesktopCoordinates != at {
                    continue;
                }
                // The picture of a turned screen comes lying on its side.
                if ![DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED].contains(&d.Rotation) {
                    return Err(failed("the screen is turned"));
                }
                return Ok((adapter, output.cast()?));
            }
        }
        Err(failed("no such screen"))
    }
}

unsafe fn read(device: &ID3D11Device, context: &ID3D11DeviceContext, frame: &ID3D11Texture2D, at: RECT) -> Result<Canvas> {
    unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        frame.GetDesc(&mut d);
        let (w, h) = ((at.right - at.left) as u32, (at.bottom - at.top) as u32);
        if (d.Width, d.Height, d.Format) != (w, h, DXGI_FORMAT_B8G8R8A8_UNORM) {
            return Err(failed("the picture has another size or format"));
        }
        // Only a copy of this kind can be read by the processor.
        let d = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d };
        let mut own = None;
        device.CreateTexture2D(&d, None, Some(&mut own))?;
        let own = own.ok_or_else(|| failed("no room for the picture"))?;
        context.CopyResource(&own, frame);
        let mut canvas = Canvas::new(at)?;
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&own, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let row = w as usize * 4;
        for (y, to) in canvas.pixels_mut().chunks_exact_mut(row).enumerate() {
            // SAFETY: the mapped picture has `h` rows, each `RowPitch` bytes apart and at least `row` long.
            to.copy_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), row));
        }
        context.Unmap(&own, 0);
        Ok(canvas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks at the real main screen but keeps nothing of it.
    #[test]
    #[ignore = "needs a screen"]
    fn the_main_screen_comes_from_the_card() {
        let at = crate::sides::sorted()[0].rect;
        let c = grab(at).unwrap();
        assert!(!c.is_black());
        assert_eq!(c.cut(at).2.len(), ((at.right - at.left) * (at.bottom - at.top) * 4) as usize);
    }
}
