// The compositor supplies the backdrop. This mesh lights only our own surface;
// it never captures, reads or refracts other windows or the desktop.
use crate::config::Config;
use eframe::egui::{
    epaint::Mesh, pos2, Color32, Painter, Rect, Shape, Stroke, StrokeKind, Ui, Visuals,
};
use eframe::{
    egui_glow::{CallbackFn, ShaderVersion},
    glow::{self, HasContext},
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub enum Surface {
    Dock,
    Bar,
    Popup,
}

fn luminance([r, g, b]: [u8; 3]) -> f32 {
    fn linear(v: u8) -> f32 {
        let v = f32::from(v) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

pub fn foreground(rgb: [u8; 3]) -> Color32 {
    let l = luminance(rgb);
    if (l + 0.05).powi(2) >= 0.05 * 1.05 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn accent(c: &Config) -> Color32 {
    Color32::from_rgb(c.accent[0], c.accent[1], c.accent[2])
}

pub fn on_accent(c: &Config) -> Color32 {
    foreground(c.accent)
}

pub fn readable_accent(c: &Config) -> Color32 {
    let (a, b) = (luminance(c.accent), luminance(c.tint));
    if (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5 {
        accent(c)
    } else {
        foreground(c.tint)
    }
}

pub fn tint(c: &Config, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.tint[0], c.tint[1], c.tint[2], alpha)
}

pub fn visuals(ui: &mut Ui, c: &Config) {
    let fg = foreground(c.tint);
    let mut visuals = if fg == Color32::BLACK {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.override_text_color = Some(fg);
    visuals.selection.bg_fill = accent(c);
    visuals.selection.stroke.color = on_accent(c);
    ui.style_mut().visuals = visuals;
}

pub fn paint(
    p: &Painter,
    rect: Rect,
    c: &Config,
    radius: f32,
    surface: Surface,
    native_blur: bool,
    shader: Option<&Arc<GlReflection>>,
) {
    if !rect.is_positive() {
        return;
    }
    let radius = radius.clamp(0., rect.width().min(rect.height()) / 2.);
    let opacity = match surface {
        // Native blur is best effort; use a readable, opaque palette on failure.
        Surface::Dock | Surface::Bar if native_blur => c.opacity.max(185),
        // Popovers display small text and data. They keep an opaque backing.
        _ => 255,
    };
    p.rect_filled(rect, radius, tint(c, opacity));
    if !c.glass {
        return;
    }

    let light = foreground(c.tint) == Color32::BLACK;
    let strength = f32::from(c.shine.min(90)) / 90.;
    if let Some(shader) = shader {
        let shader = Arc::clone(shader);
        p.add(eframe::egui::PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(move |info, painter| {
                let viewport = info.viewport_in_pixels();
                // egui has bound a framebuffer, clipped it to this viewport
                // and selected premultiplied blending before invoking us.
                unsafe {
                    shader.draw(
                        painter.gl(),
                        [viewport.width_px as f32, viewport.height_px as f32],
                        radius * info.pixels_per_point,
                        strength,
                        light,
                    );
                }
            })),
        });
    } else {
        p.add(Shape::mesh(reflection_mesh(rect, radius, strength, light)));
    }
    let stroke = if light {
        Color32::from_black_alpha(14 + (strength * 25.) as u8)
    } else {
        Color32::from_white_alpha(12 + (strength * 42.) as u8)
    };
    p.rect_stroke(
        rect.shrink(0.5),
        (radius - 0.5).max(0.),
        Stroke::new(1_f32, stroke),
        StrokeKind::Inside,
    );
}

pub struct GlReflection {
    program: glow::Program,
    vao: glow::VertexArray,
    size: Option<glow::UniformLocation>,
    radius: Option<glow::UniformLocation>,
    shine: Option<glow::UniformLocation>,
    light: Option<glow::UniformLocation>,
}

impl GlReflection {
    pub fn new(gl: &glow::Context) -> Option<Arc<Self>> {
        let version = ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            return None;
        }
        let prefix = format!(
            "{}{}",
            version.version_declaration(),
            if version.is_embedded() {
                "precision highp float;\n"
            } else {
                ""
            },
        );
        // The eframe CreationContext owns a current OpenGL context here.
        unsafe {
            let program = gl.create_program().ok()?;
            for (kind, body) in [
                (glow::VERTEX_SHADER, include_str!("shaders/glass.vert")),
                (glow::FRAGMENT_SHADER, include_str!("shaders/glass.frag")),
            ] {
                let Ok(shader) = gl.create_shader(kind) else {
                    gl.delete_program(program);
                    return None;
                };
                gl.shader_source(shader, &format!("{prefix}{body}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    gl.delete_shader(shader);
                    gl.delete_program(program);
                    return None;
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader); // attachment keeps it alive until the program is deleted
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                gl.delete_program(program);
                return None;
            }
            let Ok(vao) = gl.create_vertex_array() else {
                gl.delete_program(program);
                return None;
            };
            Some(Arc::new(Self {
                program,
                vao,
                size: gl.get_uniform_location(program, "surface_size"),
                radius: gl.get_uniform_location(program, "radius_px"),
                shine: gl.get_uniform_location(program, "shine"),
                light: gl.get_uniform_location(program, "light_palette"),
            }))
        }
    }

    unsafe fn draw(
        &self,
        gl: &glow::Context,
        size: [f32; 2],
        radius: f32,
        shine: f32,
        light: bool,
    ) {
        if size[0] <= 0. || size[1] <= 0. {
            return;
        }
        gl.use_program(Some(self.program));
        gl.uniform_2_f32(self.size.as_ref(), size[0], size[1]);
        gl.uniform_1_f32(self.radius.as_ref(), radius);
        gl.uniform_1_f32(self.shine.as_ref(), shine);
        gl.uniform_1_f32(self.light.as_ref(), if light { 1. } else { 0. });
        gl.bind_vertex_array(Some(self.vao));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        // egui_glow restores its viewport, program and VAO after the callback.
    }

    pub fn destroy(&self, gl: &glow::Context) {
        // eframe supplies its current context in App::on_exit.
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_program(self.program);
        }
    }
}

fn reflection_mesh(rect: Rect, radius: f32, strength: f32, light: bool) -> Mesh {
    let mut mesh = Mesh::default();
    // A denser grid near the top/bottom gives the rim a smooth, narrow highlight
    // without spending pixels on an animation or a full-screen intermediate.
    const ROWS: [f32; 17] = [
        0., 0.01, 0.03, 0.06, 0.10, 0.16, 0.24, 0.35, 0.50, 0.65, 0.76, 0.84, 0.90, 0.94, 0.97,
        0.99, 1.,
    ];
    const COLS: u32 = 20;
    let height = rect.height();
    for (row, v) in ROWS.into_iter().enumerate() {
        let vertical = v * height;
        let from_edge = vertical.min(height - vertical);
        let round = (radius - from_edge).max(0.);
        let inset = radius - (radius * radius - round * round).max(0.).sqrt();
        for col in 0..=COLS {
            let u = col as f32 / COLS as f32;
            let x = rect.left() + inset + u * (rect.width() - 2. * inset);
            let y = rect.top() + vertical;
            let rim = ((1. - v / 0.15).max(0.)).powi(2) * (0.27 + 0.73 * (1. - u).powi(2));
            let sweep = (1. - ((u + 0.58 * v - 0.56) / 0.42).abs()).max(0.).powi(2) * (1. - v);
            let lower = ((v - 0.58) / 0.42).max(0.).powi(2);
            let balance = if light {
                18. * lower - 37. * rim - 14. * sweep
            } else {
                21. * lower - 58. * rim - 14. * sweep
            };
            let alpha = (balance.abs() * (0.35 + 0.65 * strength)) as u8;
            let color = if balance <= 0. {
                Color32::from_white_alpha(alpha)
            } else {
                Color32::from_black_alpha(alpha)
            };
            mesh.colored_vertex(pos2(x, y), color);
            if row > 0 && col > 0 {
                let i = row as u32 * (COLS + 1) + col;
                let j = i - (COLS + 1);
                mesh.add_triangle(j - 1, j, i);
                mesh.add_triangle(j - 1, i, i - 1);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_contrast_from_luminance_not_green_channel() {
        for rgb in [
            [0, 161, 0],
            [255, 150, 255],
            [0, 0, 0],
            [255, 255, 255],
            [18, 28, 54],
            [231, 241, 255],
        ] {
            let l = luminance(rgb);
            let contrast = if foreground(rgb) == Color32::BLACK {
                (l + 0.05) / 0.05
            } else {
                1.05 / (l + 0.05)
            };
            assert!(contrast >= 4.5);
        }
        assert_eq!(foreground([231, 241, 255]), Color32::BLACK);
        assert_eq!(foreground([18, 28, 54]), Color32::WHITE);
    }

    #[test]
    fn reflection_mesh_stays_inside_rounded_surface() {
        for (width, height, radius) in [
            (240., 48., 18.),
            (332., 360., 14.),
            (32., 32., 16.),
            (120., 32., 0.),
        ] {
            let rect = Rect::from_min_max(pos2(0., 0.), pos2(width, height));
            let mesh = reflection_mesh(rect, radius, 1., false);
            assert!(mesh.is_valid());
            assert!(!mesh.indices.is_empty());
            for v in mesh.vertices {
                assert!(rect.expand(0.001).contains(v.pos));
                let x = (radius - v.pos.x.min(width - v.pos.x)).max(0.);
                let y = (radius - v.pos.y.min(height - v.pos.y)).max(0.);
                assert!(x * x + y * y <= radius * radius + 0.001);
            }
        }
    }
}
