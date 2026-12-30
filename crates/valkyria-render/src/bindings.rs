//! Bind group layouts used both at startup and when resources are replaced.
//! Each helper follows the binding order declared by its shader.

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindingResource, Buffer, Device,
    Sampler, TextureView,
};

pub(crate) fn texture(
    device: &Device,
    label: &str,
    layout: &BindGroupLayout,
    view: &TextureView,
    sampler: &Sampler,
) -> BindGroup {
    device.create_bind_group(&BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            BindGroupEntry { binding: 0, resource: BindingResource::TextureView(view) },
            BindGroupEntry { binding: 1, resource: BindingResource::Sampler(sampler) },
        ],
    })
}

pub(crate) fn buffers(
    device: &Device,
    label: &str,
    layout: &BindGroupLayout,
    first: &Buffer,
    second: &Buffer,
) -> BindGroup {
    device.create_bind_group(&BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            BindGroupEntry { binding: 0, resource: first.as_entire_binding() },
            BindGroupEntry { binding: 1, resource: second.as_entire_binding() },
        ],
    })
}

pub(crate) fn ui(
    device: &Device,
    label: &str,
    layout: &BindGroupLayout,
    uniforms: &Buffer,
    (sprite, sampler): (&TextureView, &Sampler),
    (glint, glint_sampler): (&TextureView, &Sampler),
) -> BindGroup {
    device.create_bind_group(&BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
            BindGroupEntry { binding: 1, resource: BindingResource::TextureView(sprite) },
            BindGroupEntry { binding: 2, resource: BindingResource::Sampler(sampler) },
            BindGroupEntry { binding: 3, resource: BindingResource::TextureView(glint) },
            BindGroupEntry { binding: 4, resource: BindingResource::Sampler(glint_sampler) },
        ],
    })
}
