//! The GL side of the glass: one shader, one texture holding the desktop copy,
//! and a paint callback per glass shape. Everything GL is created inside the
//! first callback, from the context egui hands it.

use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::{self, Color32, Painter, Rect};
use eframe::egui_glow::{self, glow, glow::HasContext, ShaderVersion};

/// Pixels copied around the card, so edges can bend content from just outside it.
pub const MARGIN: i32 = 48;

pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Default)]
struct Geo {
    /// Window px -> texture px.
    origin: [f32; 2],
    size: [f32; 2],
}

struct Gpu {
    program: glow::Program,
    vao: glow::VertexArray,
    tex: glow::Texture,
    tex_size: (i32, i32),
    uploaded: u64,
    u: Uniforms,
}

struct Uniforms {
    tex: Option<glow::UniformLocation>,
    screen: Option<glow::UniformLocation>,
    rect: Option<glow::UniformLocation>,
    radius: Option<glow::UniformLocation>,
    origin: Option<glow::UniformLocation>,
    texsize: Option<glow::UniformLocation>,
    tint: Option<glow::UniformLocation>,
    look: Option<glow::UniformLocation>,
    misc: Option<glow::UniformLocation>,
}

#[derive(Default)]
struct Inner {
    pending: Option<Frame>,
    serial: u64,
    geo: Geo,
    gpu: Option<Gpu>,
    /// The shader didn't build, or the context is too old: use the painted look.
    broken: bool,
}

#[derive(Default)]
pub struct Shared(Mutex<Inner>);

pub fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(Shared::default)
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn publish(&self, f: Frame) {
        let mut g = self.lock();
        g.pending = Some(f);
        g.serial += 1;
    }

    /// Where the texture sits relative to the window, this frame.
    pub fn set_origin(&self, origin: [f32; 2], size: [f32; 2]) {
        self.lock().geo = Geo { origin, size };
    }

    pub fn broken(&self) -> bool {
        self.lock().broken
    }
}

/// How one shape looks.
#[derive(Clone, Copy)]
pub struct Look {
    pub bevel_pt: f32,
    pub refract_pt: f32,
    pub blur_pt: f32,
    pub rim: f32,
    pub tint_amount: f32,
    pub dispersion: f32,
    pub dark: bool,
}

const FRAG: &str = include_str!("glass.frag");
const VERT: &str = include_str!("glass.vert");

fn build(gl: &glow::Context) -> Option<Gpu> {
    let header = match ShaderVersion::get(gl) {
        ShaderVersion::Gl140 => "#version 140\n",
        ShaderVersion::Es300 => "#version 300 es\nprecision highp float;\nprecision highp sampler2D;\n",
        // Old GLSL has no gl_VertexID or textureLod.
        ShaderVersion::Gl120 | ShaderVersion::Es100 => return None,
    };
    unsafe {
        let program = gl.create_program().ok()?;
        let mut shaders = Vec::new();
        for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
            let s = gl.create_shader(kind).ok()?;
            gl.shader_source(s, &format!("{header}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                eprintln!("glass shader: {}", gl.get_shader_info_log(s));
                return None;
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.link_program(program);
        let linked = gl.get_program_link_status(program);
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        if !linked {
            eprintln!("glass program: {}", gl.get_program_info_log(program));
            return None;
        }
        let loc = |n: &str| gl.get_uniform_location(program, n);
        let u = Uniforms { tex: loc("u_tex"), screen: loc("u_screen"), rect: loc("u_rect"), radius: loc("u_radius"), origin: loc("u_origin"), texsize: loc("u_texsize"), tint: loc("u_tint"), look: loc("u_look"), misc: loc("u_misc") };
        let vao = gl.create_vertex_array().ok()?;
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        for (p, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, p, v as i32);
        }
        Some(Gpu { program, vao, tex, tex_size: (0, 0), uploaded: 0, u })
    }
}

fn upload(gl: &glow::Context, gpu: &mut Gpu, f: &Frame) {
    unsafe {
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, Some(gpu.tex));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        if gpu.tex_size == (f.w, f.h) {
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, f.w, f.h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&f.bgra)));
        } else {
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, f.w, f.h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&f.bgra)));
            gpu.tex_size = (f.w, f.h);
        }
        gl.generate_mipmap(glow::TEXTURE_2D);
    }
}

/// Adds one glass shape: `rect` in points, in paint order, so what is painted
/// after it (text, icons) lands crisp on top.
pub fn shape(p: &Painter, rect: Rect, radius_pt: f32, tint: Color32, look: Look) {
    let opacity = p.opacity();
    let cb = egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        let mut g = shared().lock();
        if g.broken {
            return;
        }
        if g.gpu.is_none() {
            match build(gl) {
                Some(gpu) => g.gpu = Some(gpu),
                None => {
                    g.broken = true;
                    return;
                }
            }
        }
        let inner = &mut *g;
        let (Some(gpu), geo) = (inner.gpu.as_mut(), inner.geo) else { return };
        if let Some(f) = inner.pending.take() {
            upload(gl, gpu, &f);
            gpu.uploaded = inner.serial;
        }
        if gpu.uploaded == 0 {
            return;
        }
        let ppp = info.pixels_per_point;
        let [sw, sh] = info.screen_size_px;
        unsafe {
            gl.use_program(Some(gpu.program));
            gl.bind_vertex_array(Some(gpu.vao));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(gpu.tex));
            let u = &gpu.u;
            gl.uniform_1_i32(u.tex.as_ref(), 1);
            gl.uniform_2_f32(u.screen.as_ref(), sw as f32, sh as f32);
            gl.uniform_4_f32(u.rect.as_ref(), rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp);
            gl.uniform_1_f32(u.radius.as_ref(), radius_pt * ppp);
            gl.uniform_2_f32(u.origin.as_ref(), geo.origin[0], geo.origin[1]);
            gl.uniform_2_f32(u.texsize.as_ref(), gpu.tex_size.0 as f32, gpu.tex_size.1 as f32);
            let [r, gr, b, _] = tint.to_srgba_unmultiplied().map(|v| v as f32 / 255.0);
            gl.uniform_4_f32(u.tint.as_ref(), r, gr, b, look.tint_amount);
            gl.uniform_4_f32(u.look.as_ref(), look.bevel_pt * ppp, look.refract_pt * ppp, look.blur_pt * ppp, look.rim);
            gl.uniform_4_f32(u.misc.as_ref(), opacity, look.dispersion, if look.dark { 1.0 } else { 0.0 }, ppp);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.active_texture(glow::TEXTURE0);
        }
        let _ = geo.size;
    });
    p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
}
