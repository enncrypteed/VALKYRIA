//! Small, ordered wgpu buffer updates. Reuse up to four CPU-visible upload
//! buffers, writing each once before the pass. Never wait for a busy buffer.
//! Direct queue writes remain available on growth, surface loss and Vulkan.
use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const BYTES: usize = 256 * 1024;
const SLOTS: usize = 4;

struct Slot {
    src: wgpu::Buffer,
    mapped: Arc<AtomicBool>,
}

impl Slot {
    fn new(device: &wgpu::Device) -> Self {
        Self {
            src: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("frame-copy-source"),
                size: BYTES as u64,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::MAP_WRITE,
                mapped_at_creation: true,
            }),
            mapped: Arc::new(AtomicBool::new(true)),
        }
    }

    fn recycle(&self) {
        let ready = Arc::clone(&self.mapped);
        self.src
            .slice(..)
            .map_async(wgpu::MapMode::Write, move |status| {
                // A mapping failure disables this slot. A device loss must
                // never result in an attempted access to an unmapped range.
                if status.is_ok() {
                    ready.store(true, Ordering::Release);
                }
            });
    }
}

struct Copy {
    dst: wgpu::Buffer,
    offset: u64,
    data: Range<usize>,
}

struct ImageCopy {
    texture: wgpu::Texture,
    origin: wgpu::Origin3d,
    level: u32,
    layout: wgpu::TexelCopyBufferLayout,
    size: wgpu::Extent3d,
}

impl ImageCopy {
    fn dest(&self) -> wgpu::TexelCopyTextureInfo<'_> {
        wgpu::TexelCopyTextureInfo {
            texture: &self.texture,
            origin: self.origin,
            mip_level: self.level,
            aspect: wgpu::TextureAspect::All,
        }
    }
}

#[derive(Default)]
struct Pending {
    images: Vec<ImageCopy>,
    active: bool,
    bytes: Vec<u8>,
    copies: Vec<Copy>,
}

impl Pending {
    fn drain_to_queue(&mut self, queue: &wgpu::Queue) {
        for copy in self.copies.drain(..) {
            queue.write_buffer(&copy.dst, copy.offset, &self.bytes[copy.data]);
        }
        for op in self.images.drain(..) {
            queue.write_texture(op.dest(), &self.bytes, op.layout, op.size);
        }
        self.bytes.clear();
    }
}

pub(crate) struct FrameWrites {
    queue: wgpu::Queue,
    slots: Vec<Slot>,
    submitted: Option<usize>,
    pending: RefCell<Pending>,
}

impl FrameWrites {
    pub(crate) fn new(queue: &wgpu::Queue) -> Self {
        Self {
            queue: queue.clone(),
            slots: Vec::new(),
            submitted: None,
            pending: RefCell::default(),
        }
    }

    /// Begin collecting only on frames that use the wgpu renderer.
    pub(super) fn start(&mut self) {
        debug_assert!(self.submitted.is_none());
        debug_assert!(!self.pending.get_mut().active);
        self.pending.get_mut().active = true;
    }

    #[inline]
    pub(crate) fn write_buffer(&self, dst: &wgpu::Buffer, offset: u64, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut pending = self.pending.borrow_mut();
        if pending.active {
            let start = pending.bytes.len();
            if bytes.len() <= BYTES - start {
                pending.bytes.extend_from_slice(bytes);
                pending.copies.push(Copy {
                    dst: dst.clone(),
                    offset,
                    data: start..start + bytes.len(),
                });
                return;
            }
            // A large menu mesh can go straight to the queue without
            // forcing dozens of unrelated texture writes out of the batch.
            // Preserve ordering if we already staged this destination.
            if pending.copies.iter().any(|op| &op.dst == dst) {
                pending.drain_to_queue(&self.queue);
            }
        }
        self.queue.write_buffer(dst, offset, bytes);
    }

    /// One staging allocation can serve many animation tiles. A mip may
    /// update both the ordinary atlas and an array layer from the same
    /// bytes. No persistent cache of texture identities is needed.
    pub(super) fn write_rgba<'a>(
        &self,
        targets: impl IntoIterator<Item = wgpu::TexelCopyTextureInfo<'a>>,
        pixels: &[u8],
        size: wgpu::Extent3d,
    ) {
        let mut pending = self.pending.borrow_mut();
        let width = size.width as usize * 4;
        if pending.active && width != 0 && size.height != 0 && size.depth_or_array_layers != 0 {
            // Encode the copy layout once. Row padding is required for
            // command-encoder copies. Keep DX12 image starts aligned too.
            let pitch = width.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
            let rows = size.height as usize * size.depth_or_array_layers as usize;
            let off = pending.bytes.len().next_multiple_of(512);
            // A skipped frame or busy ring can replay the very same layout
            // through Queue::write_texture. An adapter with a different
            // pitch may repack full rows there, including the final one.
            let len = rows * pitch;
            if len <= BYTES - off && pixels.len() >= width * rows {
                pending.bytes.resize(off + len, 0);
                for (line, src) in pending.bytes[off..]
                    .chunks_mut(pitch)
                    .zip(pixels.chunks_exact(width))
                {
                    line[..width].copy_from_slice(src);
                }
                let layout = wgpu::TexelCopyBufferLayout {
                    offset: off as u64,
                    bytes_per_row: Some(pitch as u32),
                    rows_per_image: Some(size.height),
                };
                for dst in targets {
                    pending.images.push(ImageCopy {
                        texture: dst.texture.clone(),
                        origin: dst.origin,
                        level: dst.mip_level,
                        size,
                        layout,
                    });
                }
                return;
            }
            // A large custom texture can exceed the remaining space.
            // Issue earlier patches first, including overlapping subrects.
            pending.drain_to_queue(&self.queue);
        }
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width as u32),
            rows_per_image: Some(size.height),
        };
        for dst in targets {
            self.queue.write_texture(dst, pixels, layout, size);
        }
    }

    pub(super) fn record(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        let pending = self.pending.get_mut();
        pending.active = false;
        if pending.bytes.is_empty() {
            return;
        }
        let index = match self
            .slots
            .iter()
            .position(|s| s.mapped.load(Ordering::Acquire))
        {
            Some(i) => i,
            None if self.slots.len() < SLOTS => {
                self.slots.push(Slot::new(device));
                self.slots.len() - 1
            }
            None => {
                pending.drain_to_queue(&self.queue);
                return;
            }
        };
        let slot = &self.slots[index];
        slot.mapped.store(false, Ordering::Relaxed);
        slot.src
            .slice(..pending.bytes.len() as u64)
            .get_mapped_range_mut()
            .copy_from_slice(&pending.bytes);
        slot.src.unmap();
        pending.bytes.clear();
        for copy in pending.copies.drain(..) {
            encoder.copy_buffer_to_buffer(
                &slot.src,
                copy.data.start as u64,
                &copy.dst,
                copy.offset,
                copy.data.len() as u64,
            );
        }
        for op in pending.images.drain(..) {
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &slot.src,
                    layout: op.layout,
                },
                op.dest(),
                op.size,
            );
        }
        self.submitted = Some(index);
    }

    pub(super) fn finish_frame(&mut self, device: &wgpu::Device) {
        if let Some(index) = self.submitted.take() {
            self.slots[index].recycle();
        }
        let pending = self.pending.get_mut();
        if pending.active {
            // Acquiring the surface failed. The CPU has already recorded
            // new versions for retained meshes, so preserve those uploads.
            // A queued translucent resort may target a mapped terrain slab.
            // A world reset can reuse that range immediately after an idle
            // wait, which cannot see unsubmitted queue writes. Finish even
            // the direct/oversize writes before returning the skipped frame.
            pending.drain_to_queue(&self.queue);
            pending.active = false;
            let submission = self.queue.submit([]);
            let _ = device.poll(wgpu::Maintain::WaitForSubmissionIndex(submission));
        }
    }
}

#[test]
#[ignore = "uses the selected wgpu backend"]
fn frame_writes_handle_busy_slots_growth_and_surface_loss() {
    use super::{GpuState, GpuTargetInit};
    let setup = GpuState::open_device(GpuTargetInit::Offscreen {
        width: 64,
        height: 64,
    });
    eprintln!("FRAME_WRITES {} {}", setup.backend_name, setup.adapter_name);
    let device = &setup.device;
    let queue = &setup.queue;
    let mut uploader = FrameWrites::new(queue);
    let len = (BYTES + 64) as u64;
    let make = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: len,
            usage,
            mapped_at_creation: false,
        })
    };
    let target = make(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC);
    let readback = make(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let mut expected = vec![0u8; len as usize];
    let mut write = |uploader: &FrameWrites, offset: usize, data: &[u8]| {
        uploader.write_buffer(&target, offset as u64, data);
        expected[offset..offset + data.len()].copy_from_slice(data);
    };
    // Mark every slot busy for one draw to force the queue fallback.
    for _ in 0..SLOTS {
        let slot = Slot::new(device);
        slot.mapped.store(false, Ordering::Relaxed);
        uploader.slots.push(slot);
    }
    for i in 0..120usize {
        uploader.start();
        write(&uploader, (i + 8) * 4, &[i as u8; 12]);
        write(&uploader, (i + 9) * 4, &[i as u8 + 1; 4]);
        if i == 10 {
            write(&uploader, 0, &vec![0xb2; BYTES + 4]);
            write(&uploader, 4, &[0x1f; 4]);
        }
        if i % 11 != 3 {
            let mut encoder = device.create_command_encoder(&Default::default());
            uploader.record(device, &mut encoder);
            queue.submit([encoder.finish()]);
        }
        uploader.finish_frame(device);
        if i == 0 {
            for slot in &uploader.slots {
                slot.mapped.store(true, Ordering::Release);
            }
        }
    }
    // A final skipped surface must carry the new retained data forward.
    uploader.start();
    write(&uploader, BYTES + 32, &[0x12; 12]);
    uploader.finish_frame(device);
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&target, 0, &readback, 0, len);
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
    let _ = device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let bytes = slice.get_mapped_range();
    let first = bytes.iter().zip(&expected).position(|(a, b)| a != b);
    assert_eq!(first, None, "first mismatched byte");
    drop(bytes);
    readback.unmap();
    assert_eq!(uploader.slots.len(), SLOTS);
    assert!(uploader.pending.get_mut().bytes.is_empty());

    // Ordering across surface loss must not rely on the *next* frame's
    // submit. Read directly after a skipped frame with no intervening work.
    // Exercise both the staged and oversized direct-to-queue paths.
    for n in [12usize, BYTES + 4] {
        let expected = vec![0x6a; n];
        uploader.start();
        uploader.write_buffer(&readback, 8, &expected);
        uploader.finish_frame(device);
        let slice = readback.slice(8..8 + n as u64);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        let _ = device.poll(wgpu::Maintain::Wait);
        rx.try_recv().expect("upload still pending after skipped frame").unwrap();
        assert!(slice.get_mapped_range()[..] == expected);
        readback.unmap();
    }
}

#[test]
#[ignore = "uses the selected wgpu backend"]
fn frame_writes_texture_layers_and_overlays_match_queue() {
    use super::{GpuState, GpuTargetInit};
    let setup = GpuState::open_device(GpuTargetInit::Offscreen {
        width: 64,
        height: 64,
    });
    let device = &setup.device;
    let queue = &setup.queue;
    let mut uploader = FrameWrites::new(queue);
    let extent = wgpu::Extent3d {
        width: 256,
        height: 256,
        depth_or_array_layers: 4,
    };
    let make = || {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 2,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    };
    let reference = make();
    let first = make();
    let second = make();
    let dst = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: BYTES as u64 + 64,
        usage: wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    for pass in 0..6u8 {
        uploader.start();
        // Nonzero prefix, repeated destinations, odd row pitches, multiple
        // layers in one upload, a huge unrelated mesh, and a skipped surface.
        uploader.write_buffer(&dst, 0, &[17; 12]);
        for (i, (x, y, z, level, w, h, d)) in [
            (3, 1, 1, 0, 9, 17, 1),
            (250, 255, 0, 0, 6, 1, 4),
            (0, 0, 0, 0, 256, 256, 4),
            (1, 1, 0, 0, 16, 16, 4),
            (8, 8, 1, 0, 23, 11, 2),
            (7, 2, 1, 1, 3, 7, 3),
            (31, 16, 3, 0, 1, 1, 1),
            (36, 92, 0, 1, 81, 1, 4),
            (3, 1, 1, 0, 9, 17, 1),
            (15, 9, 3, 1, 1, 1, 1),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 4 {
                uploader.write_buffer(&dst, 0, &vec![25; BYTES + 4]);
            }
            let size = wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: d,
            };
            let origin = wgpu::Origin3d { x, y, z };
            let pixels = (0..4 * w * h * d)
                .map(|p| ((p * 113 + i as u32 * 7 + u32::from(pass) * 17) >> 2) as u8)
                .collect::<Vec<_>>();
            let [a, b, c] =
                [&reference, &first, &second].map(|texture| wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: level,
                    origin,
                    aspect: wgpu::TextureAspect::All,
                });
            queue.write_texture(
                a,
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                size,
            );
            uploader.write_rgba([b, c], &pixels, size);
            // Inspect the exact staging extent before a possible queue
            // fallback. The last 1x1 mip must include its entire row.
            let pending = uploader.pending.borrow();
            if let Some(op) = pending.images.last() {
                let pitch = op.layout.bytes_per_row.unwrap() as usize;
                let height = op.size.height as usize * op.size.depth_or_array_layers as usize;
                let end = op.layout.offset as usize + pitch * height;
                assert_eq!(end, pending.bytes.len());
                let first_pad = end - pitch + op.size.width as usize * 4;
                assert!(pending.bytes[first_pad..end].iter().all(|&b| b == 0));
            } else {
                assert!(pixels.len() > BYTES);
            }
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        if pass % 2 == 0 {
            uploader.record(device, &mut encoder);
            queue.submit([encoder.finish()]);
            uploader.finish_frame(device);
            encoder = device.create_command_encoder(&Default::default());
        } else {
            uploader.finish_frame(device);
        }
        // Each readback holds both mip levels of all four layers.
        let bytes = (256 * 256 + 128 * 128) * 4 * 4u64;
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 3 * bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for (i, tex) in [&reference, &first, &second].into_iter().enumerate() {
            let mut offset = i as u64 * bytes;
            for level in 0..2 {
                let w = 256u32 >> level;
                let size = wgpu::Extent3d {
                    width: w,
                    height: w,
                    depth_or_array_layers: 4,
                };
                let mut src = tex.as_image_copy();
                src.mip_level = level;
                encoder.copy_texture_to_buffer(
                    src,
                    wgpu::TexelCopyBufferInfo {
                        buffer: &output,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset,
                            bytes_per_row: Some(w * 4),
                            rows_per_image: Some(w),
                        },
                    },
                    size,
                );
                offset += u64::from(w * w * 4 * 4);
            }
        }
        queue.submit([encoder.finish()]);
        let slice = output.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        let _ = device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range();
        let mut images = data.chunks_exact(bytes as usize);
        let expected = images.next().unwrap();
        assert_eq!(images.len(), 2);
        for copy in images {
            let mismatch = copy.iter().zip(expected).position(|(a, b)| a != b);
            assert_eq!(mismatch, None, "upload order at pass {pass}");
        }
        drop(data);
        output.unmap();
    }
}
