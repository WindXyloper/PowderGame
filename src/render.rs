use winit::window::Window;
use winit::dpi::PhysicalSize;
use crate::world::World;
use std::path::Path;
use std::collections::HashMap;
use crate::cells::Solid;
use strum::IntoEnumIterator;

#[repr(C)]
#[derive(Copy, Clone)]
struct ShaderUniforms {
    time: f32,
    bh_count: u32,
    mouse_x: f32, 
    mouse_y: f32, 
    active_tool: u32,
    show_wind: u32, // ★ 替换 pad1，用于控制风场网格渲染
    show_heatmap: u32, // ★ 替换 pad2，对接 WGSL 接收热力图显示状态
    pad3: u32,
    bh_data: [f32; 64], 
}

pub struct Renderer {
    surface: wgpu::Surface, device: wgpu::Device, queue: wgpu::Queue, config: wgpu::SurfaceConfiguration, pub size: PhysicalSize<u32>,
    render_pipeline: wgpu::RenderPipeline, bind_group_layout: wgpu::BindGroupLayout,
    
    tex_solid: wgpu::Texture, tex_custom: wgpu::Texture, tex_water: wgpu::Texture,
    tex_wave: wgpu::Texture, tex_fire: wgpu::Texture, tex_fuel: wgpu::Texture, 
    tex_ui: wgpu::Texture, tex_wind: wgpu::Texture, tex_temp: wgpu::Texture, // ★ 新增 tex_temp
    
    tex_atlas: wgpu::Texture,
    uniform_buffer: wgpu::Buffer,
    
    bind_group: wgpu::BindGroup, pub buffer_w: u32, pub buffer_h: u32, world_size: (u32, u32),

    buf_solid: Vec<u8>, buf_custom: Vec<u8>, buf_water: Vec<u8>, buf_wave: Vec<u8>, 
    buf_fire: Vec<u8>, buf_fuel: Vec<u8>, buf_wind: Vec<u8>, buf_temp: Vec<u8>, // ★ 新增 buf_temp
    pub ui_frame: Vec<u8>, buf_ui: Vec<u8>,
}

impl Renderer {
    pub async fn new(window: &Window, size: PhysicalSize<u32>, world_w: u32, world_h: u32) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::PRIMARY, ..Default::default() });
        let surface = unsafe { instance.create_surface(window) }.expect("Failed to create surface");
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: Some(&surface), force_fallback_adapter: false }).await.unwrap();
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { label: Some("Main Device"), features: wgpu::Features::empty(), limits: wgpu::Limits::default() }, None).await.unwrap();
        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(surface_caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: surface_format, width: size.width, height: size.height,
            present_mode: wgpu::PresentMode::AutoVsync, alpha_mode: surface_caps.alpha_modes[0], view_formats: vec![],
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("Shader"), source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Uniforms"), 
            size: std::mem::size_of::<ShaderUniforms>() as u64, // ★ 扩容
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, 
            mapped_at_creation: false,
        });

        // ==========================================
        // ★ 生成 Texture Atlas (将散碎PNG拼成大长条发给GPU)
        // ==========================================
        let textures = TextureSystem::new();
        let atlas_w = 16;
        let atlas_h = 256; // 最多支持16个物质，每个高16像素
        let mut atlas_data = vec![0u8; (atlas_w * atlas_h * 4) as usize];
        
        for solid in Solid::iter() {
            let id = solid as u8 as u32;
            for y in 0..16 {
                for x in 0..16 {
                    let pixel = textures.get_pixel_for(solid, x, y);
                    let idx = ((id * 16 + y) * atlas_w + x) as usize * 4;
                    atlas_data[idx..idx+4].copy_from_slice(&pixel);
                }
            }
        }

        let tex_atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Texture Atlas"), size: wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[]
        });
        queue.write_texture(
            wgpu::ImageCopyTexture { texture: &tex_atlas, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &atlas_data, wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(atlas_w * 4), rows_per_image: Some(atlas_h) },
            wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 }
        );
        // ==========================================

        let mut entries = Vec::new();
        // ★ 循环扩大到 0..9，涵盖 binding 0~8 (0~7 是原有的，8 是新增的 tex_temp)
        for i in 0..9 {
            let sample_type = if i == 0 || i == 1 { wgpu::TextureSampleType::Uint } else { wgpu::TextureSampleType::Float { filterable: false } };
            entries.push(wgpu::BindGroupLayoutEntry { binding: i, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { multisampled: false, view_dimension: wgpu::TextureViewDimension::D2, sample_type }, count: None });
        }
        // ★ binding 9: Uniforms (向后移了一位)
        entries.push(wgpu::BindGroupLayoutEntry { binding: 9, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None });
        // ★ binding 10: Texture Atlas (向后移了一位)
        entries.push(wgpu::BindGroupLayoutEntry { binding: 10, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { multisampled: false, view_dimension: wgpu::TextureViewDimension::D2, sample_type: wgpu::TextureSampleType::Float { filterable: false } }, count: None });
        
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("Layout"), entries: &entries });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("Pipeline Layout"), bind_group_layouts: &[&bind_group_layout], push_constant_ranges: &[] });
        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Pipeline"), layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: "vs_main", buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState { format: config.format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() }, depth_stencil: None, multisample: wgpu::MultisampleState::default(), multiview: None,
        });

        let (t1, t2, t3, t4, t5, t6, t7, t8, t9, bind_group) = Self::create_bind_group(&device, &bind_group_layout, world_w, world_h, &uniform_buffer, &tex_atlas);

        Self {
            surface, device, queue, config, size, render_pipeline, bind_group_layout, uniform_buffer, tex_atlas,
            // ★ 加上 tex_temp: t9
            tex_solid: t1, tex_custom: t2, tex_water: t3, tex_wave: t4, tex_fire: t5, tex_fuel: t6, tex_ui: t7, tex_wind: t8, tex_temp: t9, bind_group,
            buffer_w: world_w, buffer_h: world_h, world_size: (world_w, world_h),
            // ★ 加上 buf_temp: vec![]
            buf_solid: vec![], buf_custom: vec![], buf_water: vec![], buf_wave: vec![], buf_fire: vec![], buf_fuel: vec![], buf_wind: vec![], buf_temp: vec![],
            ui_frame: vec![0; (world_w * world_h * 4) as usize], buf_ui: vec![],
        }
    }

        // ★ 增加 t_temp 返回值
    fn create_bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, w: u32, h: u32, u_buf: &wgpu::Buffer, atlas: &wgpu::Texture) -> (wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::Texture, wgpu::BindGroup) {
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let create_tex = |lbl: &str, fmt: wgpu::TextureFormat| device.create_texture(&wgpu::TextureDescriptor { label: Some(lbl), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: fmt, usage, view_formats: &[] });

        let t_solid = create_tex("Solid", wgpu::TextureFormat::R8Uint);
        let t_custom = create_tex("Custom", wgpu::TextureFormat::R16Uint);
        let t_water = create_tex("Water", wgpu::TextureFormat::R32Float);
        let t_wave = create_tex("Wave", wgpu::TextureFormat::R32Float);
        let t_fire = create_tex("Fire", wgpu::TextureFormat::R32Float);
        let t_fuel = create_tex("Fuel", wgpu::TextureFormat::R32Float);
        let t_ui = create_tex("UI", wgpu::TextureFormat::Rgba8UnormSrgb);
        let t_wind = create_tex("Wind", wgpu::TextureFormat::R32Float);
        let t_temp = create_tex("Temp", wgpu::TextureFormat::R32Float); // ★

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Bind Group"), layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&t_solid.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&t_custom.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&t_water.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&t_wave.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&t_fire.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&t_fuel.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&t_ui.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&t_wind.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&t_temp.create_view(&wgpu::TextureViewDescriptor::default())) }, // ★ 挂载 temp
                wgpu::BindGroupEntry { binding: 9, resource: u_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&atlas.create_view(&wgpu::TextureViewDescriptor::default())) },
            ],
        });
        (t_solid, t_custom, t_water, t_wave, t_fire, t_fuel, t_ui, t_wind, t_temp, bind_group)
    }

    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 { self.size = new_size; self.config.width = new_size.width; self.config.height = new_size.height; self.surface.configure(&self.device, &self.config); }
    }

    fn pad_and_copy(src_u8: &[u8], width: u32, height: u32, bytes_per_pixel: u32, buffer: &mut Vec<u8>) -> u32 {
        let unpadded_bytes_per_row = width * bytes_per_pixel;
        let padded_bytes_per_row = (unpadded_bytes_per_row + 255) & !255;
        let req_len = (padded_bytes_per_row * height) as usize;
        if buffer.len() != req_len { buffer.resize(req_len, 0); }
        for y in 0..height {
            let src_s = (y * unpadded_bytes_per_row) as usize;
            let dst_s = (y * padded_bytes_per_row) as usize;
            buffer[dst_s..dst_s + unpadded_bytes_per_row as usize].copy_from_slice(&src_u8[src_s..src_s + unpadded_bytes_per_row as usize]);
        }
        padded_bytes_per_row
    }

    fn write_tex(&self, texture: &wgpu::Texture, data: &[u8], bpr: u32, w: u32, h: u32) {
        self.queue.write_texture(wgpu::ImageCopyTexture { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, data, wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    }

    pub fn update_world(&mut self, world: &World, mouse_pos: (f32, f32), tool_id: u32, show_wind: bool, show_heatmap: bool) {
        if self.world_size != (world.width, world.height) {
            self.world_size = (world.width, world.height); self.buffer_w = world.width; self.buffer_h = world.height; self.ui_frame.resize((world.width * world.height * 4) as usize, 0); 
            // ★ 加上 t9
            let (t1, t2, t3, t4, t5, t6, t7, t8, t9, bg) = Self::create_bind_group(&self.device, &self.bind_group_layout, world.width, world.height, &self.uniform_buffer, &self.tex_atlas);
            // ★ 加上 self.tex_temp = t9
            self.tex_solid = t1; self.tex_custom = t2; self.tex_water = t3; self.tex_wave = t4; self.tex_fire = t5; self.tex_fuel = t6; self.tex_ui = t7; self.tex_wind = t8; self.tex_temp = t9; self.bind_group = bg;
        }

        let mut uniforms = ShaderUniforms {
            time: world.frame_count as f32 * 0.05,
            bh_count: world.active_blackholes.len().min(16) as u32,
            mouse_x: mouse_pos.0,
            mouse_y: mouse_pos.1,
            active_tool: tool_id,
            show_wind: if show_wind { 1 } else { 0 }, // ★ 获取UI状态
            show_heatmap: if show_heatmap { 1 } else { 0 }, // ★ 获取热力图状态
            pad3: 0,
            bh_data: [0.0; 64],
        };
        for (i, bh) in world.active_blackholes.iter().take(16).enumerate() {
            uniforms.bh_data[i * 4 + 0] = bh.0;
            uniforms.bh_data[i * 4 + 1] = bh.1;
            uniforms.bh_data[i * 4 + 2] = bh.2; // 白圈事件视界
            uniforms.bh_data[i * 4 + 3] = bh.3; // 红圈引力场
        }
        let uniforms_bytes: &[u8] = unsafe {
            std::slice::from_raw_parts(&uniforms as *const _ as *const u8, std::mem::size_of::<ShaderUniforms>())
        };
        self.queue.write_buffer(&self.uniform_buffer, 0, uniforms_bytes);

        let rb_s = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.solid.as_ptr() as *const u8, world.solid.len()) }, world.width, world.height, 1, &mut self.buf_solid);
        self.write_tex(&self.tex_solid, &self.buf_solid, rb_s, world.width, world.height);
        let rb_c = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.custom.as_ptr() as *const u8, world.custom.len() * 2) }, world.width, world.height, 2, &mut self.buf_custom);
        self.write_tex(&self.tex_custom, &self.buf_custom, rb_c, world.width, world.height);
        let rb_w = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.water.as_ptr() as *const u8, world.water.len() * 4) }, world.width, world.height, 4, &mut self.buf_water);
        self.write_tex(&self.tex_water, &self.buf_water, rb_w, world.width, world.height);
        let rb_wv = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.wave.as_ptr() as *const u8, world.wave.len() * 4) }, world.width, world.height, 4, &mut self.buf_wave);
        self.write_tex(&self.tex_wave, &self.buf_wave, rb_wv, world.width, world.height);
        let rb_f = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.fire.as_ptr() as *const u8, world.fire.len() * 4) }, world.width, world.height, 4, &mut self.buf_fire);
        self.write_tex(&self.tex_fire, &self.buf_fire, rb_f, world.width, world.height);
        let rb_fl = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.fuel.as_ptr() as *const u8, world.fuel.len() * 4) }, world.width, world.height, 4, &mut self.buf_fuel);
        self.write_tex(&self.tex_fuel, &self.buf_fuel, rb_fl, world.width, world.height);
        let rb_wind = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.wind_vx.as_ptr() as *const u8, world.wind_vx.len() * 4) }, world.width, world.height, 4, &mut self.buf_wind);
        self.write_tex(&self.tex_wind, &self.buf_wind, rb_wind, world.width, world.height);
        
        // ★ 核心修复：把温度数据上传到 GPU！
        let rb_temp = Self::pad_and_copy(unsafe { std::slice::from_raw_parts(world.temp.as_ptr() as *const u8, world.temp.len() * 4) }, world.width, world.height, 4, &mut self.buf_temp);
        self.write_tex(&self.tex_temp, &self.buf_temp, rb_temp, world.width, world.height);
    }
    
    pub fn update_ui(&mut self) {
        let rb_ui = Self::pad_and_copy(&self.ui_frame, self.buffer_w, self.buffer_h, 4, &mut self.buf_ui);
        self.write_tex(&self.tex_ui, &self.buf_ui, rb_ui, self.buffer_w, self.buffer_h);
        self.ui_frame.fill(0);
    }

    pub fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        let output = self.surface.get_current_texture()?;
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Render Encoder") });
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Main Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.05, g: 0.05, b: 0.08, a: 1.0 }), store: true } })], depth_stencil_attachment: None,
            });
            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        Ok(())
    }
}

pub struct Texture { pub data: Vec<u8>, pub width: u32, pub height: u32 }
impl Texture {
    pub fn load(path: &str, fallback_color: [u8; 4]) -> Self {
        if Path::new(path).exists() { if let Ok(img) = image::open(path) { let rgba = img.to_rgba8(); return Texture { data: rgba.into_raw(), width: img.width(), height: img.height() }; } }
        let mut data = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) { data.extend_from_slice(&fallback_color); }
        Texture { data, width: 16, height: 16 }
    }
    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] { let px = x % self.width; let py = y % self.height; let i = ((py * self.width + px) as usize) * 4; [self.data[i], self.data[i+1], self.data[i+2], self.data[i+3]] }
}
pub struct TextureSystem { pub map: HashMap<Solid, Texture> }
impl TextureSystem {
    pub fn new() -> Self { let mut map = HashMap::new(); for solid in Solid::iter() { if let Some(path) = solid.texture_path() { map.insert(solid, Texture::load(path, solid.color())); } } Self { map } }
    pub fn get_pixel_for(&self, solid: Solid, x: u32, y: u32) -> [u8; 4] { if let Some(tex) = self.map.get(&solid) { tex.get_pixel(x, y) } else { solid.color() } }
}