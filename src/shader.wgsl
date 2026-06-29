// ==========================================
// 1. 全局结构体定义 (必须在最外层)
// ==========================================
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) tex_coords: vec2<f32>,
};

struct BlackHole {
    pos: vec2<f32>,
    eh_radius: f32, // 白圈半径 (事件视界)
    g_radius: f32,  // 红圈半径 (引力场)
};

struct Uniforms { 
    time: f32, 
    bh_count: u32, 
    pad1: u32, 
    pad2: u32, 
    blackholes: array<BlackHole, 16>, // 接收显卡传来的黑洞数组
};

// ==========================================
// 2. 贴图与数据绑定
// ==========================================
@group(0) @binding(0) var tex_solid:  texture_2d<u32>;
@group(0) @binding(1) var tex_custom: texture_2d<u32>;
@group(0) @binding(2) var tex_water:  texture_2d<f32>;
@group(0) @binding(3) var tex_wave:   texture_2d<f32>;
@group(0) @binding(4) var tex_fire:   texture_2d<f32>;
@group(0) @binding(5) var tex_fuel:   texture_2d<f32>;
@group(0) @binding(6) var tex_ui:     texture_2d<f32>;
@group(0) @binding(7) var tex_wind:   texture_2d<f32>;
@group(0) @binding(8) var<uniform> uniforms: Uniforms;
@group(0) @binding(9) var tex_atlas:  texture_2d<f32>;

// ==========================================
// 3. 辅助函数
// ==========================================
@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var out: VertexOutput;
    let u = f32((vertex_index << 1u) & 2u);
    let v = f32(vertex_index & 2u);
    out.tex_coords = vec2<f32>(u, v);
    out.clip_position = vec4<f32>(u * 2.0 - 1.0, 1.0 - v * 2.0, 0.0, 1.0);
    return out;
}

fn hash(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// ★ 新增：平滑的 2D 价值噪声 (Value Noise)
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f); // 平滑插值
    
    let a = hash(i + vec2<f32>(0.0, 0.0));
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// ★ 神技：FBM (分形布朗运动)，叠加多个噪声产生真实的流体涡流细节
fn fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var shift = p;
    for (var i = 0; i < 3; i++) {
        v += a * noise(shift);
        shift = shift * 2.0 + vec2<f32>(100.0);
        a *= 0.5;
    }
    return v;
}

// ★ 修复白内障：正确映射 0.0 到 5.0 的火量
fn fire_palette(t: f32) -> vec4<f32> {
    let d = clamp(t / 5.0, 0.0, 1.0); // CPU最高是5.0，现在完美映射
    
    let c1 = vec3<f32>(0.05, 0.0, 0.0);   // 暗烟
    let c2 = vec3<f32>(0.8, 0.1, 0.0);    // 深红
    let c3 = vec3<f32>(1.0, 0.5, 0.0);    // 橙色
    let c4 = vec3<f32>(1.0, 0.9, 0.2);    // 明黄
    let c5 = vec3<f32>(1.0, 1.0, 1.0);    // 核心亮白
    
    var c = c1;
    if (d <= 0.2) { c = mix(c1, c2, smoothstep(0.0, 0.2, d)); } 
    else if (d <= 0.4) { c = mix(c2, c3, smoothstep(0.2, 0.4, d)); } 
    else if (d <= 0.7) { c = mix(c3, c4, smoothstep(0.4, 0.7, d)); } 
    else { c = mix(c4, c5, smoothstep(0.7, 1.0, d)); }
    
    return vec4<f32>(c, 1.0);
}

// ==========================================
// 4. 核心片元着色器
// ==========================================
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dim = vec2<i32>(textureDimensions(tex_solid));
    let base_coord = vec2<i32>(in.clip_position.xy / 2.0);
    
    // 超出边界显示黑边
    if (base_coord.x < 0 || base_coord.y < 0 || base_coord.x >= dim.x || base_coord.y >= dim.y) {
        return vec4<f32>(0.05, 0.05, 0.08, 1.0);
    }

    // ★ 真正的引力透镜 (Gravitational Lensing)
    var distort_offset = vec2<f32>(0.0, 0.0);
    var is_event_horizon = false;
    
    // 遍历所有黑洞实体
    for (var i = 0u; i < uniforms.bh_count; i++) {
        let bh = uniforms.blackholes[i];
        let diff = vec2<f32>(base_coord) - bh.pos;
        let d2 = dot(diff, diff);

        // 事件视界内吞噬光线
        if (d2 <= bh.eh_radius * bh.eh_radius) {
            is_event_horizon = true;
            break;
        }

        // 引力场内光线偏折
        if (d2 <= bh.g_radius * bh.g_radius) {
            let dist = sqrt(d2);
            let t = 1.0 - clamp((dist - bh.eh_radius) / (bh.g_radius - bh.eh_radius), 0.0, 1.0);
            let max_offset = bh.eh_radius * 1.5; 
            let lens_strength = t * t * max_offset; 
            distort_offset += (diff / dist) * lens_strength;
        }
    }
    
    if (is_event_horizon) {
        return vec4<f32>(0.02, 0.0, 0.05, 1.0); 
    }

    // 计算被引力弯曲后的视觉读取坐标
    let coord = vec2<i32>(vec2<f32>(base_coord) + distort_offset);
    var fetch_coord = coord;
    fetch_coord.x = clamp(fetch_coord.x, 0, dim.x - 1);
    fetch_coord.y = clamp(fetch_coord.y, 0, dim.y - 1);
    
    var solid_id = textureLoad(tex_solid, fetch_coord, 0).r;

    // ★ 逆向搜寻算法：还原植物随风摇摆
    var found_plant = false;
    if (solid_id != 7u) {
        for (var dx = -5; dx <= 5; dx++) {
            if (dx == 0) { continue; }
            let orig_x = fetch_coord.x - dx;
            let n_coord = vec2<i32>(orig_x, fetch_coord.y);
            let n_solid = textureLoad(tex_solid, n_coord, 0).r;
            
            if (n_solid == 7u) {
                let n_custom = textureLoad(tex_custom, n_coord, 0).r;
                let height = f32(n_custom & 0xFFu);
                let local_wind = textureLoad(tex_wind, n_coord, 0).r;
                
                let wind_sway = sin(uniforms.time + f32(orig_x) * 0.1) * 1.5 + local_wind * 0.8;
                let expected_offset = i32(round(wind_sway * (height * 0.15)));
                
                if (expected_offset == dx) {
                    solid_id = n_solid;
                    fetch_coord = n_coord;
                    found_plant = true;
                    break;
                }
            }
        }
    }
    if (!found_plant && solid_id == 7u) {
        solid_id = 0u;
    }

    // 读取所有的物理层数据
    let custom_val = textureLoad(tex_custom, fetch_coord, 0).r;
    let water_amt = textureLoad(tex_water, fetch_coord, 0).r;
    let wave_amt = textureLoad(tex_wave, fetch_coord, 0).r;
    
    // ★ 修改 1：替换原有的 fire_amt 读取，加入火焰侵蚀与扰动
    var fire_amt = textureLoad(tex_fire, fetch_coord, 0).r;
    if (fire_amt > 0.01) {
        let time_speed = uniforms.time * 3.5; // ★ 速度放慢 3 倍多，火苗变得慵懒柔和
        
        // ★ 缩小 UV 缩放，也就是放大噪声纹理，火苗会变粗变大，不再琐碎
        let uv = vec2<f32>(base_coord) * vec2<f32>(0.06, 0.02); 
        let n = fbm(uv + vec2<f32>(0.0, time_speed));
        
        let core_defense = fire_amt / 5.0; 
        let erode = smoothstep(core_defense - 0.2, core_defense + 0.5, 1.0 - n) * 3.0; // 让边缘过渡更柔和
        
        fire_amt = max(0.0, fire_amt - erode);
        
        // 坐标扭曲产生边缘摇曳
        let dx = i32((n - 0.5) * 4.0);
        let dy = i32((n - 0.5) * 6.0);
        let distort_coord = clamp(fetch_coord + vec2<i32>(dx, dy), vec2<i32>(0), dim - 1);
        fire_amt = max(fire_amt, textureLoad(tex_fire, distort_coord, 0).r * 0.8 - erode * 0.5);
    }

    let fuel_amt = textureLoad(tex_fuel, fetch_coord, 0).r;
    
    // UI 是单独覆盖在镜头最上方的，不需要透镜扭曲！
    let ui_color = textureLoad(tex_ui, base_coord, 0); 

    var base_color = vec4<f32>(0.0, 0.0, 0.0, 1.0);

    if (solid_id != 0u) {
        // ★ 从大图集 (Texture Atlas) 中精准采样 PNG
        let tex_x = fetch_coord.x % 16;
        let tex_y = i32(solid_id) * 16 + (fetch_coord.y % 16);
        let atlas_color = textureLoad(tex_atlas, vec2<i32>(tex_x, tex_y), 0);

        if (solid_id == 6u) { 
            let p_type = custom_val >> 8u;
            if (p_type == 0u) { base_color = vec4<f32>(0.60, 0.80, 0.20, 1.0); }
            else if (p_type == 1u) { base_color = vec4<f32>(0.13, 0.55, 0.13, 1.0); }
            else { base_color = vec4<f32>(0.0, 0.40, 0.0, 1.0); }
            if (fuel_amt < 100.0) {
                let burn = clamp(fuel_amt / 100.0, 0.0, 1.0);
                base_color = vec4<f32>(base_color.rgb * burn, 1.0);
            }
        } else if (solid_id == 7u) { 
            let p_type = custom_val >> 8u;
            if (p_type == 0u) { base_color = vec4<f32>(0.60, 0.80, 0.20, 1.0); }
            else if (p_type == 1u) { base_color = vec4<f32>(0.13, 0.55, 0.13, 1.0); }
            else if (p_type == 2u) { base_color = vec4<f32>(0.0, 0.40, 0.0, 1.0); }
            else if (p_type == 3u) { base_color = vec4<f32>(1.0, 0.41, 0.70, 1.0); }
            else { base_color = vec4<f32>(1.0, 0.84, 0.0, 1.0); }
            if (fuel_amt < 100.0) {
                let burn = clamp(fuel_amt / 100.0, 0.0, 1.0);
                base_color = vec4<f32>(base_color.rgb * burn, 1.0);
            }
        } else {
            base_color = atlas_color;

            if (solid_id == 3u && fuel_amt < 100.0) {
                let burn = (100.0 - fuel_amt) / 100.0;
                base_color = vec4<f32>(mix(base_color.rgb, vec3<f32>(0.82, 0.82, 0.82), burn), 1.0);
            }
            if (solid_id == 4u && fuel_amt > 0.0) {
                base_color.r += 0.3; base_color.g += 0.1;
            }
        }
        
        var max_m = 0.0;
        if (solid_id == 3u) { max_m = 0.25; }
        else if (solid_id == 5u) { max_m = 0.5; }
        else if (solid_id == 7u) { max_m = 0.15; }

        if (max_m > 0.0 && water_amt > 0.0) {
            let wetness = clamp(water_amt / max_m, 0.0, 1.0);
            if (wetness > 0.0) {
                let darken_limit = select(0.4, 0.7, max_m >= 0.5);
                let darken = 1.0 - (sqrt(wetness) * darken_limit);
                base_color = vec4<f32>(max(base_color.rgb * darken, vec3<f32>(10.0/255.0)), 1.0);
            }
        }
        
    } else if (water_amt > 0.001) {
        let t = clamp(1.0 - exp(-water_amt * 0.35) + wave_amt * 0.1, 0.0, 1.0);
        let linear_color = vec3<f32>(
            (20.0 + 20.0 * t) / 255.0, 
            (60.0 + 120.0 * t) / 255.0, 
            (160.0 + 95.0 * t) / 255.0
        );
        base_color = vec4<f32>(pow(linear_color, vec3<f32>(2.2)), 1.0);
        
    } else if (fire_amt > 0.01) {
        base_color = fire_palette(fire_amt);
    }

    // ==========================================
    // ★ 新增：2D 全局发光与光照累积
    // ==========================================
    var accumulated_light = vec3<f32>(0.0);
    var is_air = (solid_id == 0u && fire_amt <= 0.01);
    
    for (var dy_light = -3; dy_light <= 3; dy_light += 2) {
        for (var dx_light = -3; dx_light <= 3; dx_light += 2) {
            if (dx_light == 0 && dy_light == 0) { continue; }
            let sample_c = clamp(fetch_coord + vec2<i32>(dx_light, dy_light), vec2<i32>(0), dim - 1);
            let s_fire = textureLoad(tex_fire, sample_c, 0).r;
            
            if (s_fire > 0.5) {
                let dist = length(vec2<f32>(f32(dx_light), f32(dy_light)));
                let light_color = fire_palette(s_fire).rgb;
                let attenuation = 1.0 / (1.0 + dist * dist * 0.5); 
                accumulated_light += light_color * attenuation * 0.4; // 叠加周边火光
            }
        }
    }

    if (is_air) {
        base_color = vec4<f32>(base_color.rgb + accumulated_light * 0.4, 1.0); // 空气吸收微弱辉光
    } else if (solid_id != 0u) {
        let ambient = 0.6; // 环境基础暗度
        base_color = vec4<f32>(base_color.rgb * (ambient + accumulated_light * 2.0), 1.0); // 固体被光照亮
    }
    

    if (ui_color.a > 0.0) {
        base_color = vec4<f32>(ui_color.rgb * ui_color.a + base_color.rgb * (1.0 - ui_color.a), 1.0);
    }

    return base_color;
}