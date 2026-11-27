//! OpenGL-3D-Vorschau (glow) mit Geometrie- und Licht-Modus.

use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3};
use lightup::geometry::{Part, PartKind};

pub const KIND_COUNT: usize = 7;

pub fn kind_index(k: PartKind) -> usize {
    match k {
        PartKind::Cylinder => 0,
        PartKind::Plate => 1,
        PartKind::TopRing => 2,
        PartKind::Lid => 3,
        PartKind::Adapter => 4,
        PartKind::SocketDummy => 5,
        PartKind::BulbDummy => 6,
    }
}

pub const ALL_KINDS: [PartKind; KIND_COUNT] = [
    PartKind::Cylinder,
    PartKind::Plate,
    PartKind::TopRing,
    PartKind::Lid,
    PartKind::Adapter,
    PartKind::SocketDummy,
    PartKind::BulbDummy,
];

pub fn part_color(k: PartKind) -> [f32; 3] {
    match k {
        PartKind::Cylinder => [0.93, 0.91, 0.86],
        PartKind::Plate => [0.52, 0.58, 0.68],
        PartKind::TopRing => [0.42, 0.60, 0.80],
        PartKind::Lid => [0.96, 0.93, 0.86],
        PartKind::Adapter => [0.92, 0.62, 0.30],
        PartKind::SocketDummy => [0.22, 0.22, 0.24],
        PartKind::BulbDummy => [0.98, 0.96, 0.88],
    }
}

/// Orbit-Kamera (z zeigt nach oben).
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: Vec3,
}

impl Default for Camera {
    fn default() -> Self {
        Self { yaw: -1.25, pitch: 0.32, dist: 450.0, target: Vec3::new(0.0, 0.0, 80.0) }
    }
}

impl Camera {
    pub fn eye(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        self.target + self.dist * Vec3::new(cp * cy, cp * sy, sp)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_at_rh(self.eye(), self.target, Vec3::Z);
        let near = (self.dist * 0.05).max(1.0);
        let far = self.dist * 6.0 + 1000.0;
        let proj = Mat4::perspective_rh_gl(32f32.to_radians(), aspect.max(0.1), near, far);
        proj * view
    }

    /// Verschiebt das Ziel in der Bildebene.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let eye = self.eye();
        let fwd = (self.target - eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        let s = self.dist * 0.0015;
        self.target += (-right * dx + up * dy) * s;
    }
}

/// Einstellungen für einen Zeichenvorgang.
#[derive(Clone, Copy)]
pub struct DrawParams {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub lit: bool,
    pub section: bool,
    pub visible: [bool; KIND_COUNT],
    pub explode: [f32; KIND_COUNT],
    pub attenuation: f32,
    pub gain: f32,
}

struct GpuPart {
    kind: PartKind,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    count: i32,
    tex: Option<glow::Texture>,
    tex_scale: f32,
    circular: bool,
    rim: f32,
    assembly_z: f32,
    flip: bool,
}

pub struct Viewer {
    program: Option<glow::Program>,
    parts: Vec<GpuPart>,
    pending: Option<Vec<Part>>,
    pub error: Option<String>,
}

const VERT: &str = r#"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
uniform mat4 u_mvp;
uniform mat4 u_model;
out vec3 v_world;
out vec2 v_uv;
void main() {
    vec4 w = u_model * vec4(a_pos, 1.0);
    v_world = w.xyz;
    v_uv = a_uv;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const FRAG: &str = r#"
in vec3 v_world;
in vec2 v_uv;
out vec4 out_color;
uniform vec3 u_eye;
uniform vec3 u_color;
uniform int u_mode;
uniform int u_has_tex;
uniform int u_circular;
uniform int u_emissive;
uniform int u_section;
uniform sampler2D u_tex;
uniform float u_tex_scale;
uniform float u_rim;
uniform float u_k;
uniform float u_gain;
void main() {
    if (u_section == 1 && dot(v_world.xy, u_eye.xy) > 0.0) discard;
    vec3 n = normalize(cross(dFdx(v_world), dFdy(v_world)));
    vec3 vdir = normalize(u_eye - v_world);
    if (dot(n, vdir) < 0.0) n = -n;
    vec3 base = pow(u_color, vec3(2.2));
    vec3 col;
    if (u_emissive == 1) {
        if (u_mode == 1) {
            col = vec3(1.0, 0.86, 0.62) * 1.4;
        } else {
            col = base * (0.55 + 0.45 * max(dot(n, vdir), 0.0));
        }
    } else if (u_mode == 0) {
        vec3 l1 = normalize(vdir + vec3(0.0, 0.0, 0.5));
        vec3 l2 = normalize(vec3(-0.4, 0.5, 0.8));
        float d = max(dot(n, l1), 0.0) * 0.75 + max(dot(n, l2), 0.0) * 0.3;
        vec3 h = normalize(l1 + vdir);
        float spec = pow(max(dot(n, h), 0.0), 48.0) * 0.12;
        col = base * (0.12 + 0.88 * d) + vec3(spec);
    } else {
        float t = u_rim;
        if (u_has_tex == 1) {
            bool inside;
            if (u_circular == 1) {
                inside = length(v_uv - vec2(0.5)) < 0.5;
            } else {
                inside = v_uv.y >= 0.0 && v_uv.y <= 1.0;
            }
            if (inside) {
                t = texture(u_tex, v_uv).r * u_tex_scale;
            }
        }
        float tr = exp(-u_k * t) * u_gain;
        vec3 warm = vec3(1.0, 0.80, 0.55);
        col = warm * tr + base * 0.015 * max(dot(n, vdir), 0.0);
    }
    out_color = vec4(pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
}
"#;

impl Viewer {
    pub fn new(gl: &glow::Context) -> Self {
        match unsafe { compile_program(gl) } {
            Ok(p) => Self { program: Some(p), parts: Vec::new(), pending: None, error: None },
            Err(e) => Self { program: None, parts: Vec::new(), pending: None, error: Some(e) },
        }
    }

    pub fn set_parts(&mut self, parts: Vec<Part>) {
        self.pending = Some(parts);
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        unsafe {
            self.clear_parts(gl);
            if let Some(p) = self.program.take() {
                gl.delete_program(p);
            }
        }
    }

    unsafe fn clear_parts(&mut self, gl: &glow::Context) {
        for p in self.parts.drain(..) {
            gl.delete_vertex_array(p.vao);
            gl.delete_buffer(p.vbo);
            gl.delete_buffer(p.ebo);
            if let Some(t) = p.tex {
                gl.delete_texture(t);
            }
        }
    }

    unsafe fn upload(&mut self, gl: &glow::Context, parts: Vec<Part>) {
        self.clear_parts(gl);
        for part in parts {
            let mesh = &part.mesh;
            let has_uv = mesh.uvs.len() == mesh.positions.len();
            let mut data: Vec<f32> = Vec::with_capacity(mesh.positions.len() * 5);
            for (i, p) in mesh.positions.iter().enumerate() {
                data.extend_from_slice(p);
                if has_uv {
                    data.extend_from_slice(&mesh.uvs[i]);
                } else {
                    data.extend_from_slice(&[0.0, 0.0]);
                }
            }
            let indices: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
            let Ok(vao) = gl.create_vertex_array() else { continue };
            let Ok(vbo) = gl.create_buffer() else { continue };
            let Ok(ebo) = gl.create_buffer() else { continue };
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes_of(&data), glow::STATIC_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes_of(&indices), glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 20, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 20, 12);
            gl.bind_vertex_array(None);

            let mut tex = None;
            let (mut tex_scale, mut circular) = (1.0, false);
            if let Some(t) = &part.texture {
                if let Ok(handle) = gl.create_texture() {
                    gl.bind_texture(glow::TEXTURE_2D, Some(handle));
                    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        glow::R8 as i32,
                        t.width as i32,
                        t.height as i32,
                        0,
                        glow::RED,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(&t.data)),
                    );
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                    let wrap_s = if t.circular { glow::CLAMP_TO_EDGE } else { glow::REPEAT };
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, wrap_s as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                    gl.bind_texture(glow::TEXTURE_2D, None);
                    tex = Some(handle);
                    tex_scale = t.scale_mm;
                    circular = t.circular;
                }
            }
            self.parts.push(GpuPart {
                kind: part.kind,
                vao,
                vbo,
                ebo,
                count: indices.len() as i32,
                tex,
                tex_scale,
                circular,
                rim: part.rim_thickness,
                assembly_z: part.assembly_z,
                flip: part.assembly_flip,
            });
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, dp: &DrawParams) {
        unsafe {
            if let Some(parts) = self.pending.take() {
                self.upload(gl, parts);
            }
            let Some(program) = self.program else { return };
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.use_program(Some(program));
            let loc = |name: &str| gl.get_uniform_location(program, name);
            gl.uniform_3_f32(loc("u_eye").as_ref(), dp.eye.x, dp.eye.y, dp.eye.z);
            gl.uniform_1_i32(loc("u_mode").as_ref(), dp.lit as i32);
            gl.uniform_1_i32(loc("u_section").as_ref(), dp.section as i32);
            gl.uniform_1_f32(loc("u_k").as_ref(), dp.attenuation);
            gl.uniform_1_f32(loc("u_gain").as_ref(), dp.gain);
            gl.uniform_1_i32(loc("u_tex").as_ref(), 0);
            gl.active_texture(glow::TEXTURE0);

            for p in &self.parts {
                let ki = kind_index(p.kind);
                if !dp.visible[ki] {
                    continue;
                }
                let mut model = Mat4::from_translation(Vec3::new(0.0, 0.0, p.assembly_z + dp.explode[ki]));
                if p.flip {
                    model *= Mat4::from_rotation_x(std::f32::consts::PI);
                }
                let mvp = dp.view_proj * model;
                gl.uniform_matrix_4_f32_slice(loc("u_mvp").as_ref(), false, &mvp.to_cols_array());
                gl.uniform_matrix_4_f32_slice(loc("u_model").as_ref(), false, &model.to_cols_array());
                let c = part_color(p.kind);
                gl.uniform_3_f32(loc("u_color").as_ref(), c[0], c[1], c[2]);
                gl.uniform_1_i32(loc("u_emissive").as_ref(), (p.kind == PartKind::BulbDummy) as i32);
                gl.uniform_1_i32(loc("u_has_tex").as_ref(), p.tex.is_some() as i32);
                gl.uniform_1_i32(loc("u_circular").as_ref(), p.circular as i32);
                gl.uniform_1_f32(loc("u_tex_scale").as_ref(), p.tex_scale);
                gl.uniform_1_f32(loc("u_rim").as_ref(), p.rim);
                gl.bind_texture(glow::TEXTURE_2D, p.tex);
                gl.bind_vertex_array(Some(p.vao));
                gl.draw_elements(glow::TRIANGLES, p.count, glow::UNSIGNED_INT, 0);
            }
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            gl.disable(glow::DEPTH_TEST);
        }
    }
}

fn bytes_of<T: Copy>(v: &[T]) -> &[u8] {
    // Sicher für f32/u32 (keine Padding-Bytes).
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

unsafe fn compile_program(gl: &glow::Context) -> Result<glow::Program, String> {
    let header = if gl.version().is_embedded {
        "#version 300 es\nprecision highp float;\n"
    } else {
        "#version 330\n"
    };
    let program = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &format!("{header}{src}"));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(format!("Shader-Fehler: {}", gl.get_shader_info_log(s)));
        }
        gl.attach_shader(program, s);
        shaders.push(s);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) {
        return Err(format!("Shader-Link-Fehler: {}", gl.get_program_info_log(program)));
    }
    for s in shaders {
        gl.detach_shader(program, s);
        gl.delete_shader(s);
    }
    Ok(program)
}
