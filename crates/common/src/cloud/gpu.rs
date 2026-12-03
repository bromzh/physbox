//! Direct GPU rendering of transparent clouds within the egui pass.
//! The shader creates six sprite vertices; CPU sends 40 bytes per point or face.
//! One sorted stream preserves shell/point blending.

use bevy::{
    mesh::VertexBufferLayout,
    prelude::*,
    render::{
        RenderApp,
        render_phase::TrackedRenderPass,
        render_resource::*,
        renderer::{RenderDevice, RenderQueue},
        sync_world::RenderEntity,
    },
};
use bevy_egui::{
    EguiContexts, EguiPrimaryContextPass,
    render::{EguiBevyPaintCallback, EguiBevyPaintCallbackImpl, EguiPipelineKey},
};
use egui::{Color32, Painter, Pos2, Rect};
use std::collections::HashMap;

/// One GPU instance: positive radius denotes a point, −1 a shell face.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Primitive {
    positions: [[f32; 2]; 3],
    colors: [[u8; 4]; 3],
    radius: f32,
}
impl Primitive {
    pub(super) fn point(point: Pos2, radius: f32, color: Color32) -> Self {
        Self {
            positions: [[point.x, point.y], [0.0; 2], [0.0; 2]],
            colors: [color.to_array(); 3],
            radius,
        }
    }
    pub(super) fn triangle(vertices: [egui::epaint::Vertex; 3]) -> Self {
        // All CloudLayer surfaces use the center of a shared white texture.
        debug_assert!(vertices.iter().all(|v| v.uv == Pos2::new(0.5, 0.5)));
        Self {
            positions: vertices.map(|v| [v.pos.x, v.pos.y]),
            colors: vertices.map(|v| v.color.to_array()),
            radius: -1.0,
        }
    }
}

fn enabled_id() -> egui::Id {
    egui::Id::new("physbox-gpu-clouds-enabled")
}
pub(super) fn enabled(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(enabled_id()).unwrap_or(false))
}

/// Enable GPU only in the real app; headless egui tests retain the CPU path.
pub struct CloudGpuPlugin;
impl Plugin for CloudGpuPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("PHYSBOX_CPU_CLOUDS").is_some() {
            return;
        }
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        let shader = app
            .world_mut()
            .resource_mut::<Assets<Shader>>()
            .add(Shader::from_wgsl(
                include_str!("gpu.wgsl"),
                "physbox-clouds.wgsl",
            ));
        app.sub_app_mut(RenderApp)
            .insert_resource(CloudPipeline {
                shader,
                layout: layout(),
            })
            .init_resource::<SpecializedRenderPipelines<CloudPipeline>>()
            .init_resource::<DrawBuffers>();
        app.add_systems(
            EguiPrimaryContextPass,
            enable.before(crate::ui::ContentSet::Content),
        );
    }
}
fn enable(mut contexts: EguiContexts) {
    if let Ok(ctx) = contexts.ctx_mut() {
        enable_context(ctx);
    }
}

/// Enable the custom pass for a context connected to the actual renderer.
pub(super) fn enable_context(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(enabled_id(), true));
}

/// Insert one callback at the exact UI-layer position; subsequent labels draw above it.
pub(super) fn paint(painter: &Painter, rect: Rect, primitives: Vec<Primitive>, salt: &'static str) {
    if primitives.is_empty() {
        return;
    }
    let id = egui::Id::new((painter.ctx().viewport_id(), painter.layer_id(), salt)).value();
    painter.add(EguiBevyPaintCallback::new_paint_callback(
        rect,
        CloudCallback { id, primitives },
    ));
}

/// Frame payload: egui forwards an Arc callback without copying large meshes/indices.
struct CloudCallback {
    id: u64,
    primitives: Vec<Primitive>,
}
/// Persistent buffers for two scene types; window resizing does not create new keys.
#[derive(Default, Resource)]
struct DrawBuffers(HashMap<u64, DrawBuffer>);
struct DrawBuffer {
    instances: Buffer,
    capacity: usize,
    transform: Buffer,
    bind_group: BindGroup,
    pipeline: CachedRenderPipelineId,
    count: u32,
}

impl EguiBevyPaintCallbackImpl for CloudCallback {
    fn update(
        &self,
        _info: egui::PaintCallbackInfo,
        _: RenderEntity,
        key: EguiPipelineKey,
        world: &mut World,
    ) {
        let _profile = crate::profile::scope("cloud GPU upload");
        let pipeline = world.resource_scope(
            |world, mut pipelines: Mut<SpecializedRenderPipelines<CloudPipeline>>| {
                pipelines.specialize(
                    world.resource::<PipelineCache>(),
                    world.resource::<CloudPipeline>(),
                    key,
                )
            },
        );
        if world
            .resource::<PipelineCache>()
            .get_render_pipeline(pipeline)
            .is_none()
        {
            world
                .resource_mut::<PipelineCache>()
                .block_on_render_pipeline(pipeline);
        }
        world.init_resource::<Sprite>();
        world.resource_scope(|world, mut buffers: Mut<DrawBuffers>| {
            let device = world.resource::<RenderDevice>();
            let queue = world.resource::<RenderQueue>();
            let bytes = bytemuck::cast_slice(&self.primitives);
            let buffer = buffers.0.entry(self.id).or_insert_with(|| {
                let transform = device.create_buffer(&BufferDescriptor {
                    label: Some("cloud transform"),
                    size: 16,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let sprite = world.resource::<Sprite>();
                let layout = world
                    .resource::<PipelineCache>()
                    .get_bind_group_layout(&world.resource::<CloudPipeline>().layout);
                let bind_group = device.create_bind_group(
                    "cloud draw",
                    &layout,
                    &[
                        BindGroupEntry {
                            binding: 0,
                            resource: transform.as_entire_binding(),
                        },
                        BindGroupEntry {
                            binding: 1,
                            resource: BindingResource::TextureView(&sprite.view),
                        },
                        BindGroupEntry {
                            binding: 2,
                            resource: BindingResource::Sampler(&sprite.sampler),
                        },
                    ],
                );
                let capacity = bytes.len().max(4096).next_power_of_two();
                DrawBuffer {
                    instances: instance_buffer(device, capacity),
                    capacity,
                    transform,
                    bind_group,
                    pipeline,
                    count: 0,
                }
            });
            if bytes.len() > buffer.capacity {
                buffer.capacity = bytes.len().next_power_of_two();
                buffer.instances = instance_buffer(device, buffer.capacity);
            }
            buffer.count = self.primitives.len() as u32;
            buffer.pipeline = pipeline;
            queue.write_buffer(&buffer.instances, 0, bytes);
        });
    }
    fn render<'pass>(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut TrackedRenderPass<'pass>,
        _: RenderEntity,
        _: EguiPipelineKey,
        world: &'pass World,
    ) {
        let Some(buffer) = world.resource::<DrawBuffers>().0.get(&self.id) else {
            return;
        };
        let Some(pipeline) = world
            .resource::<PipelineCache>()
            .get_render_pipeline(buffer.pipeline)
        else {
            return;
        };
        // In bevy_egui 0.42, update receives screen_size_px=0; actual size
        // is available only in render and matches the configured GPU viewport.
        world.resource::<RenderQueue>().write_buffer(
            &buffer.transform,
            0,
            bytemuck::cast_slice(&viewport_transform(&info)),
        );
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &buffer.bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.instances.slice(..));
        pass.draw(0..6, 0..buffer.count);
    }
}

/// Convert logical coordinates to NDC of the actual rounded viewport.
fn viewport_transform(info: &egui::PaintCallbackInfo) -> [f32; 4] {
    let viewport = info.viewport_in_pixels();
    let ppp = info.pixels_per_point;
    let sx = 2.0 * ppp / viewport.width_px.max(1) as f32;
    let sy = -2.0 * ppp / viewport.height_px.max(1) as f32;
    [
        sx,
        sy,
        -1.0 - viewport.left_px as f32 / ppp * sx,
        1.0 - viewport.top_px as f32 / ppp * sy,
    ]
}

fn instance_buffer(device: &RenderDevice, capacity: usize) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("cloud instances"),
        size: capacity as u64,
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
fn layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "cloud layout",
        &[
            BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: BufferSize::new(16),
                },
                count: None,
            },
            BindGroupLayoutEntry {
                binding: 1,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            BindGroupLayoutEntry {
                binding: 2,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Sampler(SamplerBindingType::Filtering),
                count: None,
            },
        ],
    )
}

/// One shader/layout per app; UI target format determines the pipeline variant.
#[derive(Resource)]
struct CloudPipeline {
    shader: Handle<Shader>,
    layout: BindGroupLayoutDescriptor,
}
impl SpecializedRenderPipeline for CloudPipeline {
    type Key = EguiPipelineKey;
    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("physbox instanced clouds".into()),
            layout: vec![self.layout.clone()],
            vertex: VertexState {
                shader: self.shader.clone(),
                shader_defs: vec![],
                entry_point: Some("vertex".into()),
                buffers: vec![vertex_layout()],
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: vec![],
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState {
                    format: key.target_format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            immediate_size: 0,
            zero_initialize_workgroup_memory: false,
        }
    }
}

/// Instance ABI; all formats support WebGL2 without storage buffers.
fn vertex_layout() -> VertexBufferLayout {
    VertexBufferLayout::from_vertex_formats(
        VertexStepMode::Instance,
        [
            VertexFormat::Float32x2,
            VertexFormat::Float32x2,
            VertexFormat::Float32x2,
            VertexFormat::Unorm8x4,
            VertexFormat::Unorm8x4,
            VertexFormat::Unorm8x4,
            VertexFormat::Float32,
        ],
    )
}

/// The same 16×16 sRGB sprite as CPU egui rendering, with linear filtering.
#[derive(Resource)]
struct Sprite {
    _texture: Texture,
    view: TextureView,
    sampler: Sampler,
}
impl FromWorld for Sprite {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        let pixels: Vec<_> = crate::viewport::dot_pixels(16)
            .into_iter()
            .flat_map(|c| c.to_array())
            .collect();
        let texture = device.create_texture_with_data(
            world.resource::<RenderQueue>(),
            &TextureDescriptor {
                label: Some("cloud soft sprite"),
                size: Extent3d {
                    width: 16,
                    height: 16,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8UnormSrgb,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            &pixels,
        );
        let view = texture.create_view(&TextureViewDescriptor::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        Self {
            _texture: texture,
            view,
            sampler,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instance_abi_preserves_geometry_and_premultiplied_color_bytes() {
        let layout = vertex_layout();
        assert_eq!(layout.array_stride, std::mem::size_of::<Primitive>() as u64);
        assert_eq!(layout.array_stride, 40);
        assert_eq!(
            layout
                .attributes
                .iter()
                .map(|a| a.offset)
                .collect::<Vec<_>>(),
            [0, 8, 16, 24, 28, 32, 36]
        );
        assert_eq!(std::mem::offset_of!(Primitive, positions), 0);
        assert_eq!(std::mem::offset_of!(Primitive, colors), 24);
        assert_eq!(std::mem::offset_of!(Primitive, radius), 36);
        let point = Primitive::point(
            Pos2::new(120.5, 33.25),
            0.8,
            Color32::from_rgba_unmultiplied(220, 100, 50, 77),
        );
        let bytes = bytemuck::bytes_of(&point);
        assert_eq!(
            &bytes[24..28],
            &Color32::from_rgba_unmultiplied(220, 100, 50, 77).to_array()
        );
        assert_eq!(f32::from_ne_bytes(bytes[36..40].try_into().unwrap()), 0.8);
        let vertices = [
            Pos2::new(1.0, 2.0),
            Pos2::new(3.0, 5.0),
            Pos2::new(7.0, 11.0),
        ]
        .map(|pos| egui::epaint::Vertex {
            pos,
            uv: Pos2::new(0.5, 0.5),
            color: Color32::WHITE,
        });
        let face = Primitive::triangle(vertices);
        assert_eq!(face.positions, vertices.map(|v| [v.pos.x, v.pos.y]));
        assert_eq!(face.radius, -1.0);
    }

    #[test]
    fn render_viewport_transform_matches_physical_pixel_bounds_at_fractional_dpi() {
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            for rect in [
                Rect::from_min_max(Pos2::new(310.2, 51.4), Pos2::new(1152.6, 837.8)),
                Rect::from_min_max(Pos2::new(-20.3, -17.2), Pos2::new(1234.5, 987.6)),
            ] {
                let info = egui::PaintCallbackInfo {
                    viewport: rect,
                    clip_rect: rect,
                    pixels_per_point: ppp,
                    screen_size_px: [1800, 1175],
                };
                let viewport = info.viewport_in_pixels();
                let t = viewport_transform(&info);
                let project =
                    |x: i32, y: i32| [x as f32 / ppp * t[0] + t[2], y as f32 / ppp * t[1] + t[3]];
                let min = project(viewport.left_px, viewport.top_px);
                let max = project(
                    viewport.left_px + viewport.width_px,
                    viewport.top_px + viewport.height_px,
                );
                assert!((min[0] + 1.0).abs() < 1e-5 && (min[1] - 1.0).abs() < 1e-5);
                assert!((max[0] - 1.0).abs() < 1e-5 && (max[1] + 1.0).abs() < 1e-5);
            }
        }
    }
}
