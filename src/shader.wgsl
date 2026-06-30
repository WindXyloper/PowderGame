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
    mouse_x: f32, 
    mouse_y: f32, 
    active_tool: u32, 
    show_wind: u32,
    show_heatmap: u32, // ★ 接收热力图显示状态
    pad3: u32,
    blackholes: array<BlackHole, 16>, 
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
@group(0) @binding(8) var tex_temp:   texture_2d<f32>; // ★ 新增温度贴图
@group(0) @binding(9) var<uniform> uniforms: Uniforms; // ★ 偏移
@group(0) @binding(10) var tex_atlas: texture_2d<f32>; // ★ 偏移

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

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    
    let a = hash(i + vec2<f32>(0.0, 0.0));
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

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

// ★ 修复：调整火焰渐变，强制凸显外红内黄的层次感
fn fire_palette(t: f32) -> vec4<f32> {
    let d = clamp(t / 5.0, 0.0, 1.0); 
    
    let c1 = vec3<f32>(0.15, 0.0, 0.0);   // 外缘：暗红烟雾
    let c2 = vec3<f32>(0.9, 0.15, 0.0);   // 中层：深红色
    let c3 = vec3<f32>(1.0, 0.6, 0.0);    // 内层：亮橙色
    let c4 = vec3<f32>(1.0, 0.9, 0.2);    // 焰心：明黄色
    let c5 = vec3<f32>(1.0, 1.0, 0.8);    // 最热：白黄高光
    
    var c = c1;
    if (d <= 0.15) { c = mix(c1, c2, smoothstep(0.0, 0.15, d)); } 
    else if (d <= 0.4) { c = mix(c2, c3, smoothstep(0.15, 0.4, d)); } 
    else if (d <= 0.7) { c = mix(c3, c4, smoothstep(0.4, 0.7, d)); } 
    else { c = mix(c4, c5, smoothstep(0.7, 1.0, d)); }
    
    return vec4<f32>(c, 1.0);
}

// ==========================================
// 4. 核心片元着色器 (加入 2D 光追与高级水体渲染)
// ==========================================
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dim = vec2<i32>(textureDimensions(tex_solid));
    let base_coord = vec2<i32>(in.clip_position.xy / 2.0);
    
    if (base_coord.x < 0 || base_coord.y < 0 || base_coord.x >= dim.x || base_coord.y >= dim.y) {
        return vec4<f32>(0.05, 0.05, 0.08, 1.0);
    }

    // 1. 引力透镜
    var distort_offset = vec2<f32>(0.0, 0.0);
    var is_event_horizon = false;
    for (var i = 0u; i < uniforms.bh_count; i++) {
        let bh = uniforms.blackholes[i];
        let diff = vec2<f32>(base_coord) - bh.pos;
        let d2 = dot(diff, diff);

        if (d2 <= bh.eh_radius * bh.eh_radius) {
            is_event_horizon = true; break;
        }
        if (d2 <= bh.g_radius * bh.g_radius) {
            let dist = sqrt(d2);
            let t = 1.0 - clamp((dist - bh.eh_radius) / (bh.g_radius - bh.eh_radius), 0.0, 1.0);
            let lens_strength = t * t * (bh.eh_radius * 1.5); 
            distort_offset += (diff / dist) * lens_strength;
        }
    }
    
    if (is_event_horizon) { return vec4<f32>(0.02, 0.0, 0.05, 1.0); }

    let coord = vec2<i32>(vec2<f32>(base_coord) + distort_offset);
    var fetch_coord = clamp(coord, vec2<i32>(0), dim - 1);
    
    var solid_id = textureLoad(tex_solid, fetch_coord, 0).r;

    // 植物随风摇摆
    var found_plant = false;
    if (solid_id != 7u) {
        for (var dx = -5; dx <= 5; dx++) {
            if (dx == 0) { continue; }
            let n_coord = vec2<i32>(fetch_coord.x - dx, fetch_coord.y);
            if (n_coord.x < 0 || n_coord.x >= dim.x) { continue; }
            let n_solid = textureLoad(tex_solid, n_coord, 0).r;
            
            if (n_solid == 7u) {
                let n_custom = textureLoad(tex_custom, n_coord, 0).r;
                let height = f32(n_custom & 0xFFu);
                let local_wind = textureLoad(tex_wind, n_coord, 0).r;
                let wind_sway = sin(uniforms.time + f32(n_coord.x) * 0.1) * 1.5 + local_wind * 0.8;
                if (i32(round(wind_sway * (height * 0.15))) == dx) {
                    solid_id = n_solid;
                    fetch_coord = n_coord;
                    found_plant = true; break;
                }
            }
        }
    }
    if (!found_plant && solid_id == 7u) { solid_id = 0u; }

    let custom_val = textureLoad(tex_custom, fetch_coord, 0).r;
    let water_amt = textureLoad(tex_water, fetch_coord, 0).r;
    let wave_amt = textureLoad(tex_wave, fetch_coord, 0).r;
    let fuel_amt = textureLoad(tex_fuel, fetch_coord, 0).r;
    
    // 火焰扰动
    var fire_amt = textureLoad(tex_fire, fetch_coord, 0).r;
    if (fire_amt > 0.01) {
        let time_speed = uniforms.time * 3.5; 
        let uv = vec2<f32>(base_coord) * vec2<f32>(0.06, 0.02); 
        let n = fbm(uv + vec2<f32>(0.0, time_speed));
        let core_defense = fire_amt / 5.0; 
        // 降低侵蚀强度，让火焰更加饱满
        let erode = smoothstep(core_defense - 0.2, core_defense + 0.5, 1.0 - n) * 1.5; 
        fire_amt = max(0.0, fire_amt - erode);
        
        let dx = i32((n - 0.5) * 4.0);
        let dy = i32((n - 0.5) * 6.0);
        let distort_c = clamp(fetch_coord + vec2<i32>(dx, dy), vec2<i32>(0), dim - 1);
        fire_amt = max(fire_amt, textureLoad(tex_fire, distort_c, 0).r * 0.9 - erode * 0.5);
    }

    var base_color = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    
    // ★ 核心修复：严谨的类别分离
    var is_air = false;
    var is_fire = false;
    var is_solid_or_water = false;
    var is_water_surface = false;

    // ==========================================
    // 2. 材质渲染判定
    // ==========================================
    if (solid_id == 9u) {
        is_solid_or_water = true;
        // ★ 水珠形态学边缘检测
        let n_up = textureLoad(tex_solid, clamp(fetch_coord + vec2<i32>(0, -1), vec2<i32>(0), dim - 1), 0).r;
        let n_dn = textureLoad(tex_solid, clamp(fetch_coord + vec2<i32>(0, 1), vec2<i32>(0), dim - 1), 0).r;
        let n_l  = textureLoad(tex_solid, clamp(fetch_coord + vec2<i32>(-1, 0), vec2<i32>(0), dim - 1), 0).r;
        let n_r  = textureLoad(tex_solid, clamp(fetch_coord + vec2<i32>(1, 0), vec2<i32>(0), dim - 1), 0).r;
        
        if (n_up == 0u && n_dn == 0u && n_l == 0u && n_r == 0u) {
            // 完全悬空的飞舞水珠：边缘深蓝，整体泛亮光
            base_color = vec4<f32>(0.4, 0.75, 1.0, 1.0); 
        } else if (n_up == 0u) {
            // 水滴顶部/水面泡沫高光
            base_color = vec4<f32>(0.9, 0.95, 1.0, 1.0); 
        } else {
            // 挤在一起的水块
            base_color = vec4<f32>(0.2, 0.6, 0.9, 1.0);
        }

    } else if (solid_id != 0u) {
        is_solid_or_water = true;
        let tex_x = fetch_coord.x % 16;
        let tex_y = i32(solid_id) * 16 + (fetch_coord.y % 16);
        base_color = textureLoad(tex_atlas, vec2<i32>(tex_x, tex_y), 0);

        if (solid_id == 6u || solid_id == 7u) { 
            let p_type = custom_val >> 8u;
            if (p_type == 0u) { base_color = vec4<f32>(0.6, 0.8, 0.2, 1.0); }
            else if (p_type == 1u) { base_color = vec4<f32>(0.13, 0.55, 0.13, 1.0); }
            else if (p_type == 3u) { base_color = vec4<f32>(1.0, 0.41, 0.7, 1.0); }
            else { base_color = vec4<f32>(0.0, 0.4, 0.0, 1.0); }
        }
        
        if (fuel_amt < 100.0 && (solid_id == 3u || solid_id == 6u || solid_id == 7u)) {
            let burn = clamp(fuel_amt / 100.0, 0.0, 1.0);
            base_color = vec4<f32>(base_color.rgb * burn, 1.0);
        }

        var max_m = 0.0;
        if (solid_id == 3u) { max_m = 0.25; } else if (solid_id == 5u) { max_m = 0.5; }
        if (max_m > 0.0 && water_amt > 0.0) {
            let wetness = clamp(water_amt / max_m, 0.0, 1.0);
            let darken = 1.0 - (sqrt(wetness) * select(0.4, 0.7, max_m >= 0.5));
            base_color = vec4<f32>(max(base_color.rgb * darken, vec3<f32>(0.04)), 1.0);
        }
        
    } else if (water_amt > 0.001) {
        is_solid_or_water = true;
        let depth = clamp(water_amt / 2.0, 0.0, 1.0);
        let water_color = mix(vec3<f32>(0.2, 0.65, 0.9), vec3<f32>(0.02, 0.15, 0.45), depth);
        
        let w_up = textureLoad(tex_water, clamp(fetch_coord + vec2<i32>(0, -1), vec2<i32>(0), dim - 1), 0).r;
        let s_up = textureLoad(tex_solid, clamp(fetch_coord + vec2<i32>(0, -1), vec2<i32>(0), dim - 1), 0).r;
        
        if (w_up < 0.05 && s_up == 0u) {
            is_water_surface = true;
            let highlight = clamp(wave_amt * 0.5, 0.0, 0.5);
            base_color = vec4<f32>(water_color + vec3<f32>(0.2 + highlight), 0.9);
        } else {
            base_color = vec4<f32>(water_color, 0.85); 
        }

    } else if (fire_amt > 0.01) {
        is_fire = true; // ★ 火焰标记确立
        base_color = fire_palette(fire_amt);
    } else {
        is_air = true;
    }

    // ==========================================
    // 3. 2D 光线追踪 (屏幕空间阴影 & 全局光照)
    // ==========================================
    // ★ 修复：将手电筒和火焰的光分离，以便赋予不同的空气能见度！
    var flashlight_light = vec3<f32>(0.0);
    var fire_light = vec3<f32>(0.0);
    var shadow_ray_blocked = false;
    let sun_color = vec3<f32>(1.0, 0.95, 0.9); 
    
    // 3.1 环境遮挡 (AO) 只针对固体和液体
    if (is_solid_or_water) {
        for (var step = 1; step <= 15; step++) {
            let ray_c = fetch_coord + vec2<i32>(step / 2, -step);
            if (ray_c.y < 0 || ray_c.x >= dim.x) { break; }
            
            let rs = textureLoad(tex_solid, ray_c, 0).r;
            let rw = textureLoad(tex_water, ray_c, 0).r;
            if (rs != 0u && rs != 9u) { shadow_ray_blocked = true; break; }
            if (rw > 0.5) { shadow_ray_blocked = true; break; }
        }
    }

    // ==========================================
    // 3.2 真正的 2D 像素阴影光线追踪 (全局受光)
    // ==========================================

    // ★ 上帝视角的动态手电筒 (引入体积透射率的半透明光追)
    if (uniforms.active_tool == 5u) {
        let m_pos = vec2<f32>(uniforms.mouse_x, uniforms.mouse_y);
        let m_diff = m_pos - vec2<f32>(fetch_coord);
        let m_dist = length(m_diff);
        
        if (m_dist < 400.0) { 
            let dir = m_diff / m_dist;
            let steps = i32(m_dist);
            var transmittance = 1.0; // ★ 透射率，初始为 100% 畅通无阻
            var r_pos = vec2<f32>(fetch_coord);
            
            for (var s = 1; s < steps; s++) { 
                r_pos += dir;
                let check_c = vec2<i32>(round(r_pos));
                let sid = textureLoad(tex_solid, check_c, 0).r;
                let swater = textureLoad(tex_water, check_c, 0).r;
                
                // 1. 硬遮挡：遇到砖墙、木头、沙子等不透明实体，透射率瞬间归零
                // ★ 修复：将网格水(swater)从绝对遮挡中移除！
                if (sid != 0u && sid != 9u && sid != 11u) { 
                    transmittance = 0.0; 
                    break; 
                }
                
                // 2. 软遮挡 (透射衰减)：光线穿过水体或蒸汽时，由于吸收和散射而平滑衰减
                if (sid == 11u) {
                    transmittance *= 0.92; // 蒸汽阻力小，衰减慢
                    if (transmittance < 0.01) { break; } 
                } else if (sid == 9u || swater > 0.1) { 
                    // ★ 修复：粒子水滴(9u) 和 网格死水(swater > 0.1) 统一享受水体透射率！
                    transmittance *= 0.85; // 水体更致密，光在水下迅速衰减
                    if (transmittance < 0.01) { break; } 
                }
            }
            
            // 只有透射率大于 0 时，光才能到达当前像素
            if (transmittance > 0.0) {
                let flashlight_color = vec3<f32>(1.0, 0.75, 0.3);
                let atten = 1.0 / (1.0 + m_dist * 0.008); 
                let edge_fade = 1.0 - smoothstep(200.0, 400.0, m_dist); 
                
                // ★ 最终光照乘上透射率 transmittance！
                flashlight_light += flashlight_color * atten * edge_fade * transmittance * 2.5; 
            }
        }
    }

    // ★ 火焰的光追
    let search_radius = 16; // 缩小火焰光晕范围 (24 -> 16)
    let step_size = 4;      // 增大采样步长，减少计算次数 (3 -> 4)

    for (var dy_l = -search_radius; dy_l <= search_radius; dy_l += step_size) {
        for (var dx_l = -search_radius; dx_l <= search_radius; dx_l += step_size) {
            if (dx_l == 0 && dy_l == 0) { continue; }
            
            let diff = vec2<f32>(f32(dx_l), f32(dy_l));
            let dist = length(diff);
            if (dist > f32(search_radius)) { continue; } 
            
            let sample_c = fetch_coord + vec2<i32>(dx_l, dy_l);
            if (sample_c.x < 0 || sample_c.y < 0 || sample_c.x >= dim.x || sample_c.y >= dim.y) { continue; }
            
            let s_fire = textureLoad(tex_fire, sample_c, 0).r;
            
            if (s_fire > 0.05) { 
                let dir = diff / dist; 
                let steps = i32(dist);
                var ray_pos = vec2<f32>(fetch_coord);
                
                var penetration = 0; 
                
                for (var s = 1; s < steps; s++) {
                    ray_pos += dir;
                    let check_c = vec2<i32>(round(ray_pos));
                    let sid = textureLoad(tex_solid, check_c, 0).r;
                    let swater = textureLoad(tex_water, check_c, 0).r;
                    
                    if ((sid != 0u && sid != 9u) || swater > 0.5) {
                        penetration += 1;
                    }
                    if (penetration > 1) { break; }
                }

                if (penetration <= 1) {
                    let light_color = fire_palette(s_fire).rgb;
                    let pen_atten = select(1.0, 0.5, penetration == 1);
                    let atten = 1.0 / (1.0 + dist * 0.25); 
                    let pulse = 1.0 + sin(uniforms.time * 10.0 + f32(sample_c.x) * 0.5) * 0.1;
                    let boost_factor = 1.8;
                    // 存入专属的 fire_light 变量
                    fire_light += light_color * atten * pulse * pen_atten * boost_factor;
                }
            }
        }
    }

    // 综合光照用于实体照亮
    let accumulated_light = flashlight_light + fire_light;

    // 获取当前温度
    let temp_val = textureLoad(tex_temp, fetch_coord, 0).r;

    // ==========================================
    // 4. 光照合成 (纯正像素美学)
    // ==========================================
    if (is_air) {
        var air_color = vec3<f32>(0.0, 0.0, 0.0);
        
        // 风场与引力场可视化
        if (uniforms.show_wind == 1u) {
            let wind_vx = textureLoad(tex_wind, fetch_coord, 0).r;
            if (abs(wind_vx) > 0.05) {
                let intensity = clamp(abs(wind_vx) * 0.1, 0.0, 0.5);
                air_color += vec3<f32>(0.2, 0.25, 0.3) * intensity;
            }
        }
        
        // ★ 分离透明度：手电筒高亮 (0.25)，火焰微晕 (0.05)
        if (length(flashlight_light) > 0.01) {
            air_color += flashlight_light * 0.25; 
        }
        if (length(fire_light) > 0.01) {
            air_color += fire_light * 0.05; // 保持背景干净，仅留极淡的光晕
        }
        
        base_color = vec4<f32>(air_color, 1.0);
    } else if (is_fire) {
        // 火焰保持自身颜色
    } else {
        let ambient = vec3<f32>(0.55, 0.58, 0.65); 
        var direct_light = vec3<f32>(0.0);
        if (!shadow_ray_blocked) { direct_light = sun_color * select(0.5, 0.8, is_water_surface); }
        
        let total_illumination = ambient + direct_light + accumulated_light;
        let color_glow = max(vec3<f32>(0.0), accumulated_light - vec3<f32>(1.2));
        
        // 蒸汽的强丁达尔散射
        if (solid_id == 11u) {
            base_color = vec4<f32>(base_color.rgb * total_illumination + accumulated_light * 0.6 + color_glow, 0.85);
        } else {
            base_color = vec4<f32>(base_color.rgb * total_illumination + color_glow, base_color.a);
        }
        base_color = vec4<f32>(clamp(base_color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), base_color.a);
    }

    // ★ 核心修复：把热源和冷源的光晕提取出来，无视材质，强行叠加在最上层！
    if (temp_val > 300.0) {
        let glow = clamp((temp_val - 300.0) / 200.0, 0.0, 1.0);
        base_color = vec4<f32>(base_color.rgb + vec3<f32>(1.0, 0.2, 0.1) * glow * 0.25, base_color.a);
    } else if (temp_val < -20.0) {
        let glow = clamp(( -20.0 - temp_val ) / 80.0, 0.0, 1.0);
        base_color = vec4<f32>(base_color.rgb + vec3<f32>(0.1, 0.6, 1.0) * glow * 0.25, base_color.a);
    }

    // ==========================================
    // 5. 红外热成像模式 (Heatmap Overlay)
    // ==========================================
    if (uniforms.show_heatmap == 1u) {
        var heat_color = vec3<f32>(0.0, 0.0, 0.0);
        
        if (temp_val < 25.0) {
            let cold_t = clamp((25.0 - temp_val) / 100.0, 0.0, 1.0);
            heat_color = mix(vec3<f32>(0.0), vec3<f32>(0.0, 0.5, 1.0), cold_t); // 黑->蓝
        } else if (temp_val > 25.0) {
            let hot_t = clamp((temp_val - 25.0) / 400.0, 0.0, 1.0);
            if (hot_t < 0.5) {
                heat_color = mix(vec3<f32>(0.0), vec3<f32>(1.0, 0.0, 0.0), hot_t * 2.0); // 黑->红
            } else {
                heat_color = mix(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 0.8), (hot_t - 0.5) * 2.0); // 红->白黄
            }
        }
        
        // ★ 修改：将强制覆盖改为“保留原图 80% 亮度 + 加法叠加 40% 的热力色”
        // 这样既能清晰看到原本的颗粒和光影，又能看到像红外护目镜一样淡淡的冷暖滤镜！
        let mixed_color = base_color.rgb * 0.8 + heat_color * 0.4;
        base_color = vec4<f32>(clamp(mixed_color, vec3<f32>(0.0), vec3<f32>(1.0)), base_color.a);
    }

    // 绘制 UI 层叠加
    let ui_color = textureLoad(tex_ui, base_coord, 0); 
    if (ui_color.a > 0.0) {
        base_color = vec4<f32>(ui_color.rgb * ui_color.a + base_color.rgb * (1.0 - ui_color.a), 1.0);
    }

    return base_color;
}