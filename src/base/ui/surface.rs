//! The window's drawing surface. What is drawn on it reaches the screen together with the changes made to the
//! compositor's layers, so the blur and the body drawn over it never stand in different frames.

use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::{CompositionDrawingSurface, Compositor};
use windows::Win32::Foundation::{POINT, SIZE};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::core::{Interface, Result};

pub struct Surface {
    pub shown: CompositionDrawingSurface,
    draw: ICompositionDrawingSurfaceInterop,
    pub size: (u32, u32),
}

impl Surface {
    pub fn new(compositor: &Compositor, d3d: &ID3D11Device, w: u32, h: u32) -> Result<Self> {
        let device = unsafe { compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(d3d)? };
        let size = windows::Foundation::Size { Width: w as f32, Height: h as f32 };
        let shown = device.CreateDrawingSurface(size, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
        Ok(Self { draw: shown.cast()?, shown, size: (w, h) })
    }

    /// What was drawn is lost.
    pub fn resize(&mut self, w: u32, h: u32) -> Result<()> {
        unsafe { self.draw.Resize(SIZE { cx: w as i32, cy: h as i32 })? };
        self.size = (w, h);
        Ok(())
    }

    /// Gives the pixels to draw on and where in them this surface starts; the rest belongs to other surfaces.
    pub fn begin(&self) -> Result<(IDXGISurface, POINT)> {
        let mut at = POINT::default();
        let pixels = unsafe { self.draw.BeginDraw(None, &mut at)? };
        Ok((pixels, at))
    }

    pub fn end(&self) -> Result<()> {
        unsafe { self.draw.EndDraw() }
    }
}
