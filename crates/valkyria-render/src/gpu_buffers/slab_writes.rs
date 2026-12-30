//! Merge *adjacent* uploads in one render-thread terrain batch. There is
//! one run per stream (vertices, indices, and quads). A gap, overlap or
//! slab switch always ends a run, so no unowned data can be overwritten.
use crate::vk_fast::VkSharedBuffer;

const LIMIT: usize = 256 * 1024;

#[derive(Default)]
pub(crate) struct SlabWrites {
    enabled: bool,
    destination: Option<wgpu::Buffer>,
    start: u64,
    data: Vec<u8>,
}

impl SlabWrites {
    pub(crate) fn begin(&mut self) {
        debug_assert!(self.destination.is_none());
        self.enabled = true;
    }

    fn flush(&mut self, queue: &wgpu::Queue) {
        if let Some(buffer) = self.destination.take() {
            queue.write_buffer(&buffer, self.start, &self.data);
            self.data.clear();
        }
    }

    pub(crate) fn finish(&mut self, queue: &wgpu::Queue) {
        self.flush(queue);
        self.enabled = false;
    }

    #[inline]
    pub(super) fn write(
        &mut self,
        target: &VkSharedBuffer,
        queue: &wgpu::Queue,
        offset: u64,
        data: &[u8],
    ) -> bool {
        if !self.enabled {
            return target.write(queue, offset, data);
        }
        if data.is_empty() {
            return false;
        }
        if data.len() > LIMIT {
            self.flush(queue);
            return target.write(queue, offset, data);
        }
        if self.destination.as_ref() != Some(&target.wgpu_buf)
            || offset != self.start + self.data.len() as u64
            || self.data.len() + data.len() > LIMIT
        {
            self.flush(queue);
            self.start = offset;
            self.destination = Some(target.wgpu_buf.clone());
        }
        let needed = self.data.len() + data.len();
        if self.data.capacity() < needed {
            self.data
                .reserve_exact(needed.next_power_of_two() - self.data.len());
        }
        self.data.extend_from_slice(data);
        true
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "DX12 terrain upload readback"]
fn dx12_coalesced_slabs_preserve_gaps_overlaps_and_switches() {
    let use_warp = std::env::var("VALKYRIA_BACKEND").is_ok_and(|s| s == "warp");
    let (_instance, _, adapter) = crate::GpuState::try_open_instance_and_adapter(
        wgpu::Backends::DX12,
        false,
        use_warp,
        None,
        None,
    )
    .expect("DX12 adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap();
    let len = LIMIT + 64;
    let buffers = [0, 1].map(|_| {
        VkSharedBuffer::new(
            &device,
            len as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC,
            "slab test",
        )
    });
    let mut runs = SlabWrites::default();
    let mut expected = vec![0u8; len * 2];
    runs.begin();
    for (n, (target, start, size)) in [
        (0, 0, 8),
        (0, 8, 12),
        (0, 4, 4),
        (0, 40, 16),
        (0, 16, 24),
        (1, 0, 12),
        (1, 12, 4),
        (0, 8, LIMIT + 4),
        (0, 32, 12),
        (1, 8, 4),
        (1, 12, LIMIT),
        (1, LIMIT + 12, 16),
    ]
    .into_iter()
    .enumerate()
    {
        let bytes = vec![n as u8 + 1; size];
        assert!(runs.write(&buffers[target], &queue, start as u64, &bytes));
        let offset = target * len + start;
        expected[offset..offset + size].copy_from_slice(&bytes);
        assert!(runs.data.len() <= LIMIT);
        if n == 1 {
            assert_eq!(runs.data.len(), 20);
        }
    }
    runs.finish(&queue);
    assert!(runs.data.is_empty() && runs.destination.is_none());
    let mut encoder = device.create_command_encoder(&Default::default());
    let host = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: expected.len() as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    for (i, b) in buffers.iter().enumerate() {
        encoder.copy_buffer_to_buffer(&b.wgpu_buf, 0, &host, (i * len) as u64, len as u64);
    }
    queue.submit([encoder.finish()]);
    let slice = host.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
    let _ = device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let actual = slice.get_mapped_range();
    let mismatch = actual.iter().zip(&expected).position(|(a, b)| a != b);
    assert_eq!(mismatch, None, "first differing terrain byte");
    drop(actual);
    host.unmap();
}
