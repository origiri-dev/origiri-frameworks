//! Hands an offscreen texture an app renders into to Slint as an `Image`.
//!
//! Each frame goes through a [`ViewportFrame`]: [`ViewportBridge::begin_frame`]
//! makes sure the texture exists at the current size, the app renders into
//! [`ViewportFrame::texture`], and [`ViewportFrame::submit`] (wgpu) or
//! [`ViewportFrame::finish`] (rendered and submitted by the app itself) ends
//! the frame.
//!
//! Two things are easy to get wrong when feeding Slint the same texture every
//! frame, so the frame API owns them:
//!
//! - **Layout.** Slint moves a wgpu texture to a sampling layout only when it
//!   first imports it; for an image wrapping the same texture again it reuses
//!   that import. A texture just rendered to is still a color target, so
//!   [`ViewportFrame::submit`] transitions it for sampling before submitting.
//! - **The `Image` itself.** It wraps the texture, not a snapshot, so it only
//!   changes when the texture is (re)created: the frame returns it only then,
//!   and the UI property is set once per texture rather than every frame.
//!
//! What the bridge cannot know is whether Slint will repaint. Rendering inside
//! Slint's rendering notifier (`BeforeRendering`) lands in the frame being
//! drawn. Rendering at any other time (a timer, an input event) changes pixels
//! Slint has no way to notice, so the caller must `request_redraw()` the window.

use anyhow::{Context, Result};
use slint::wgpu_30::wgpu;

/// An offscreen texture an app renders into and Slint displays as an `Image`.
pub struct ViewportBridge {
    width: u32,
    height: u32,
    texture: Option<wgpu::Texture>,
    needs_recreate: bool,
}

/// One frame of rendering into a [`ViewportBridge`]'s texture; see the module docs.
#[must_use = "end the frame with `submit` or `finish`"]
pub struct ViewportFrame<'a> {
    texture: &'a wgpu::Texture,
    recreated: bool,
}

impl ViewportBridge {
    /// Creates a new `ViewportBridge` with the specified pixel dimensions.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width: width.max(1),
            height: height.max(1),
            texture: None,
            needs_recreate: true,
        }
    }

    /// Returns recommended `WGPUSettings` enabling full vertex storage buffers and standard limits.
    pub fn recommended_wgpu_settings() -> slint::wgpu_30::WGPUSettings {
        let mut settings = slint::wgpu_30::WGPUSettings::default();
        settings.device_required_limits = wgpu::Limits::default();
        settings
    }

    /// Current target width.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Current target height.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Requests resizing the viewport; the next [`begin_frame`](Self::begin_frame) recreates the texture.
    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            self.needs_recreate = true;
        }
    }

    /// Starts a frame, (re)creating the texture first when it is missing or the size changed.
    pub fn begin_frame(&mut self, device: &wgpu::Device) -> ViewportFrame<'_> {
        let recreated = self.needs_recreate || self.texture.is_none();
        if recreated {
            self.texture = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("origiri_viewport_target"),
                size: wgpu::Extent3d {
                    width: self.width,
                    height: self.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
            self.needs_recreate = false;
        }
        ViewportFrame {
            texture: self.texture.as_ref().expect("texture was just ensured"),
            recreated,
        }
    }

    /// Reads back the rendered texture into a CPU-backed Slint `Image`.
    /// This is compatible with Slint's `software_renderer` and headless/Wayland SHM buffers.
    pub fn read_to_image(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<slint::Image> {
        let texture = self
            .texture
            .as_ref()
            .context("texture has not been initialized yet")?;

        let bytes_per_pixel = 4u32;
        let unpadded_bytes_per_row = self.width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = ((unpadded_bytes_per_row + align - 1) / align) * align;
        let buffer_size = (padded_bytes_per_row * self.height) as u64;

        let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("origiri_viewport_staging_buffer"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("origiri_viewport_readback_encoder"),
        });

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );

        queue.submit(std::iter::once(encoder.finish()));

        let buffer_slice = staging_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer_slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });

        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| anyhow::anyhow!("device poll failed: {e:?}"))?;

        rx.recv()
            .map_err(|e| anyhow::anyhow!("failed to wait for staging buffer mapping: {e}"))?
            .map_err(|e| anyhow::anyhow!("staging buffer mapping error: {e}"))?;

        let data = buffer_slice
            .get_mapped_range()
            .map_err(|e| anyhow::anyhow!("failed to get mapped range: {e:?}"))?;
        let mut pixels = Vec::with_capacity((self.width * self.height * bytes_per_pixel) as usize);

        for row in 0..self.height {
            let start = (row * padded_bytes_per_row) as usize;
            let end = start + unpadded_bytes_per_row as usize;
            pixels.extend_from_slice(&data[start..end]);
        }

        drop(data);
        staging_buffer.unmap();

        let mut pixel_buffer =
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(self.width, self.height);
        pixel_buffer.make_mut_bytes().copy_from_slice(&pixels);

        Ok(slint::Image::from_rgba8_premultiplied(pixel_buffer))
    }
}

impl ViewportFrame<'_> {
    /// The texture to render into (`Rgba8Unorm`, the bridge's current size).
    pub fn texture(&self) -> &wgpu::Texture {
        self.texture
    }

    /// A default view of [`texture`](Self::texture), for use as a render pass attachment.
    pub fn view(&self) -> wgpu::TextureView {
        self.texture
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Ends a frame recorded into `encoder`: transitions the texture for sampling, then submits.
    ///
    /// Returns the `Image` to give the UI when the texture was (re)created, `None` otherwise.
    pub fn submit(
        self,
        mut encoder: wgpu::CommandEncoder,
        queue: &wgpu::Queue,
    ) -> Result<Option<slint::Image>> {
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::TextureTransition {
                texture: self.texture,
                selector: None,
                state: wgpu::TextureUses::RESOURCE,
            }),
        );
        queue.submit(std::iter::once(encoder.finish()));
        self.finish()
    }

    /// Ends a frame the caller rendered and submitted itself, leaving the texture
    /// in a sampling layout (as [`OffscreenPass`](crate::OffscreenPass) does with
    /// `SHADER_READ_ONLY_OPTIMAL`).
    ///
    /// Returns the `Image` to give the UI when the texture was (re)created, `None` otherwise.
    pub fn finish(self) -> Result<Option<slint::Image>> {
        if !self.recreated {
            return Ok(None);
        }
        slint::Image::try_from(self.texture.clone())
            .map(Some)
            .map_err(|e| anyhow::anyhow!("failed to import texture into Slint Image: {e:?}"))
    }
}
